//! Minecraft page commands. Profiles live in `%APPDATA%\Doki Launcher\minecraft`; the game is
//! started through the official launcher (`launcher_profiles.json`), watched like a library game.
//!
//! Art: `art_src` is the picture the user chose; without one the page draws our own art.
//!
//! Install state (`installing` / `error`) is in memory only. A profile whose install never finished
//! (no `launcher_version_id`) shows an error after a restart too; `mc_retry` re-runs it from the
//! request kept in `<instance>/.doki/create.json`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aurum_library::scan::Scanner;
use aurum_library::Game;
use aurum_minecraft::modrinth::{ModHit, Modrinth};
use aurum_minecraft::mods::{self, ModEntry, ModIndex};
use aurum_minecraft::official::{self, Official};
use aurum_minecraft::curseforge;
use aurum_minecraft::packs::{self, PackEntry, PackKind};
use aurum_minecraft::{
    doki_client_optional_info, doki_client_versions, install_doki_client_with, latest_crash, mrpack, new_profile_id,
    DokiClientVersion, JavaFinder, Loader, LoaderMeta, McError, McPaths, McProfile, Mojang, PackOrigin, ProfileKind,
    ProfileStore,
};
use serde::{Deserialize, Deserializer, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::{find_game, launch_and_watch, SharedState};

const MIN_MC: &str = "1.16.5";
const DOWNLOAD_URL: &str = "https://www.minecraft.net/download";

pub struct McState {
    pub paths: McPaths,
    inner: Mutex<McInner>,
}

#[derive(Default)]
struct McInner {
    store: ProfileStore,
    /// Profiles with an install running or failed (not persisted).
    status: HashMap<String, Status>,
    /// Profiles with an install, launch or mod change running: a second one is refused.
    busy: HashSet<String>,
    /// Versions whose art was already fetched (or tried) this session.
    /// Last crash not yet taken by the page (its window may have been rebuilt after the event).
    crash: Option<McCrashed>,
}

#[derive(Clone)]
enum Status {
    Installing,
    Error(String),
}

impl McState {
    /// An install, launch or mod change is running (a poisoned lock counts as busy).
    pub fn is_busy(&self) -> bool {
        self.inner.lock().map(|g| !g.busy.is_empty()).unwrap_or(true)
    }

    pub fn new(root: PathBuf) -> Self {
        let paths = McPaths { root };
        let mut store = ProfileStore::load(&paths.profiles_file());
        if rename_old_defaults(&mut store)
            && let Err(e) = store.save(&paths.profiles_file()) {
                log::warn!("could not save renamed profiles: {e}");
            }
        McState { paths, inner: Mutex::new(McInner { store, ..Default::default() }) }
    }

    /// User-picked profile images (the asset scope must allow them).
    pub fn user_art(&self) -> Vec<PathBuf> {
        self.inner.lock().map(|g| g.store.profiles.iter().filter_map(|p| p.art.clone()).collect()).unwrap_or_default()
    }

    fn lock(&self) -> Result<MutexGuard<'_, McInner>, String> {
        self.inner.lock().map_err(|e| e.to_string())
    }

    pub(crate) fn profile(&self, id: &str) -> Result<McProfile, String> {
        self.lock()?.store.get(id).filter(|_| valid_id(id)).cloned().ok_or_else(|| "Profile not found".into())
    }

    fn save(&self, g: &McInner) -> Result<(), String> {
        g.store.save(&self.paths.profiles_file()).map_err(|e| match g.store.load_failed {
            true => e.to_string(),
            false => format!("Profiller kaydedilemedi: {e}"),
        })
    }
}

/// "Doki Client 26.3" -> "Sovereign Client 26.3" for profiles still on their default name from
/// before the rename; a name the user typed is never touched. True when something changed.
fn rename_old_defaults(store: &mut ProfileStore) -> bool {
    let mut changed = false;
    for p in store.profiles.iter_mut().filter(|p| p.kind == ProfileKind::DokiClient) {
        if p.name == format!("Doki Client {}", p.mc_version) {
            p.name = format!("Sovereign Client {}", p.mc_version);
            changed = true;
        }
    }
    changed
}

fn err(e: McError) -> String {
    e.to_string()
}

fn now_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Unix seconds -> `2026-01-01T00:00:00.000Z` (the official launcher's format).
pub fn iso_utc(unix: i64) -> String {
    let (days, secs) = (unix.div_euclid(86_400), unix.rem_euclid(86_400));
    // Days since 1970-01-01 -> civil date (H. Hinnant's algorithm).
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", secs / 3600, secs % 3600 / 60, secs % 60)
}

/// Ids we create: `p` + lowercase base36. Anything else never becomes a path.
fn valid_id(id: &str) -> bool {
    id.len() >= 2 && id.starts_with('p') && id[1..].bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
}

/// Versions and Modrinth ids go into paths and URLs.
fn valid_token(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

// ---------- views and events ----------

#[derive(Serialize, Clone)]
pub struct McProfileView {
    #[serde(flatten)]
    pub profile: McProfile,
    pub art_src: Option<String>,
    pub mod_count: usize,
    pub installing: bool,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct McVersionView {
    pub mc: String,
    pub available: bool,
}

#[derive(Serialize)]
pub struct OptionalView {
    pub project_id: String,
    pub title: String,
    pub desc_tr: String,
    pub license_note_tr: String,
}

#[derive(Serialize, Clone)]
struct McProgress<'a> {
    id: &'a str,
    step: &'a str,
    percent: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct McCrashed {
    pub id: String,
    pub description: String,
    pub suspects: Vec<String>,
}

fn progress(app: &AppHandle, id: &str, step: &str, percent: u8, message: Option<&str>) {
    let _ = app.emit("mc-progress", McProgress { id, step, percent, message: message.map(String::from) });
}

/// Builds the view off the lock (it reads the mod index from disk).
fn view(app: &AppHandle, p: McProfile, status: Option<Status>) -> McProfileView {
    let st = app.state::<McState>();
    let art = p.art.clone();
    let installing = matches!(status, Some(Status::Installing));
    let error = match status {
        Some(Status::Error(e)) => Some(e),
        None if p.launcher_version_id.is_none() => Some("Setup was interrupted, please try again".into()),
        _ => None,
    };
    McProfileView {
        mod_count: ModIndex::load(&st.paths.instance(&p.id)).mods.len(),
        art_src: art.map(|a| a.to_string_lossy().into_owned()),
        installing,
        error,
        profile: p,
    }
}

fn view_of(app: &AppHandle, id: &str) -> Result<McProfileView, String> {
    let (p, s) = {
        let st = app.state::<McState>();
        let g = st.lock()?;
        (g.store.get(id).cloned().ok_or("Profile not found")?, g.status.get(id).cloned())
    };
    Ok(view(app, p, s))
}

// ---------- busy guard ----------

/// Marks a profile busy until dropped.
struct Busy {
    app: AppHandle,
    id: String,
}

impl Drop for Busy {
    fn drop(&mut self) {
        if let Ok(mut g) = self.app.state::<McState>().inner.lock() {
            g.busy.remove(&self.id);
        }
    }
}

fn begin(app: &AppHandle, id: &str) -> Result<(Busy, McProfile), String> {
    let st = app.state::<McState>();
    let mut g = st.lock()?;
    let p = g.store.get(id).filter(|_| valid_id(id)).cloned().ok_or("Profile not found")?;
    if !g.busy.insert(id.to_string()) {
        return Err("Another operation is in progress on this profile".into());
    }
    Ok((Busy { app: app.clone(), id: id.to_string() }, p))
}

/// Runs a mod change; on failure after a new snapshot, rolls it back. Staging leftovers are cleared.
fn guarded<T>(instance: &Path, f: impl FnOnce() -> Result<T, McError>) -> Result<T, String> {
    let latest = || {
        std::fs::read_dir(instance.join(".doki").join("history"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .max_by_key(|n| (n.split('-').next().and_then(|t| t.parse::<u64>().ok()), n.clone()))
    };
    let before = latest();
    let r = f();
    if r.is_err() && latest() != before
        && let Err(e) = mods::undo_last(instance) {
            log::warn!("başarısız mod değişikliği geri alınamadı: {e}");
        }
    let _ = std::fs::remove_dir_all(mods::staging_dir(instance));
    r.map_err(err)
}

/// Installs a fresh instance's mods; its snapshot (of an empty instance) is then dropped so
/// "undo" can never empty a just-installed profile.
fn install_fresh<T>(instance: &Path, f: impl FnOnce() -> Result<T, McError>) -> Result<T, String> {
    let r = guarded(instance, f)?;
    if let Err(e) = mods::discard_last(instance) {
        log::warn!("kurulum kaydı atılamadı: {e}");
    }
    Ok(r)
}

// ---------- create ----------

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Doki,
    Scratch,
    Mrpack,
    ModrinthPack,
    /// An instance of the CurseForge app on this PC (`cf_instance` is its folder).
    Curseforge,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct CreateReq {
    #[serde(default)]
    pub name: String,
    pub kind: ProfileKind,
    pub source: Source,
    #[serde(default)]
    pub mc: Option<String>,
    #[serde(default)]
    pub loader: Option<Loader>,
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default)]
    pub mrpack_path: Option<String>,
    #[serde(default)]
    pub pack_project_id: Option<String>,
    #[serde(default)]
    pub optional_mods: Vec<String>,
    #[serde(default)]
    pub cf_instance: Option<String>,
}

impl CreateReq {
    fn mc(&self) -> Option<&str> {
        self.mc.as_deref().map(str::trim).filter(|s| !s.is_empty())
    }
}

pub fn validate(req: &CreateReq, doki: &[DokiClientVersion]) -> Result<(), String> {
    if req.kind == ProfileKind::Rust {
        return Err("Rust profile coming soon".into());
    }
    let want = if req.source == Source::Doki { ProfileKind::DokiClient } else { ProfileKind::Custom };
    if req.kind != want {
        return Err("Profile type and source do not match".into());
    }
    if req.name.trim().chars().count() > 64 {
        return Err("Profile name can be at most 64 characters".into());
    }
    let mc = || match req.mc() {
        Some(mc) if valid_token(mc) => Ok(mc),
        Some(mc) => Err(format!("Invalid Minecraft version: {mc}")),
        None => Err("No Minecraft version selected".to_string()),
    };
    match req.source {
        Source::Doki => {
            let mc = mc()?;
            let v = doki.iter().find(|v| v.mc == mc).ok_or(format!("Sovereign Client does not support version {mc}"))?;
            if let Some(o) = req.optional_mods.iter().find(|o| !v.optional.iter().any(|x| &x.project_id == *o)) {
                return Err(format!("This version has no such optional mod: {o}"));
            }
        }
        Source::Scratch => {
            mc()?;
        }
        Source::Mrpack => {
            let p = req.mrpack_path.as_deref().map(str::trim).filter(|p| !p.is_empty()).ok_or("No modpack file selected")?;
            if !p.to_lowercase().ends_with(".mrpack") {
                return Err("File must have the .mrpack extension".into());
            }
        }
        Source::ModrinthPack => {
            if !req.pack_project_id.as_deref().is_some_and(valid_token) {
                return Err("No modpack selected".into());
            }
        }
        Source::Curseforge => {
            cf_dir(req)?;
        }
    }
    Ok(())
}

fn default_name(req: &CreateReq) -> String {
    let mc = req.mc().unwrap_or_default();
    match req.source {
        Source::Doki => format!("Sovereign Client {mc}"),
        Source::Scratch => format!("Minecraft {mc}"),
        Source::Mrpack => req
            .mrpack_path
            .as_deref()
            .and_then(|p| Path::new(p).file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Modpack".into()),
        Source::ModrinthPack => "Modpack".into(),
        Source::Curseforge => cf_dir(req)
            .ok()
            .and_then(|d| curseforge::read_instance(&d).ok())
            .map(|i| i.name)
            .unwrap_or_else(|| "CurseForge".into()),
    }
}

/// The chosen CurseForge instance: it must be a folder right inside the CurseForge app's instances.
fn cf_dir(req: &CreateReq) -> Result<PathBuf, String> {
    let p = req.cf_instance.as_deref().map(str::trim).filter(|p| !p.is_empty()).ok_or("No CurseForge instance selected")?;
    let root = curseforge::default_root().and_then(|r| r.canonicalize().ok()).ok_or("CurseForge instances folder not found")?;
    let dir = Path::new(p).canonicalize().map_err(|_| "CurseForge instance not found".to_string())?;
    if dir.parent() != Some(root.as_path()) {
        return Err("Not a CurseForge instance".into());
    }
    Ok(dir)
}

fn new_profile(req: &CreateReq, id: String, now: i64) -> McProfile {
    let name = Some(req.name.trim()).filter(|n| !n.is_empty()).map(String::from).unwrap_or_else(|| default_name(req));
    let (loader, loader_version) = match req.source {
        Source::Doki => (Loader::Fabric, None),
        Source::Scratch => (req.loader.unwrap_or(Loader::Vanilla), req.loader_version.clone().filter(|v| !v.is_empty())),
        Source::Mrpack | Source::ModrinthPack | Source::Curseforge => (Loader::Vanilla, None),
    };
    McProfile {
        id,
        name,
        kind: req.kind,
        from_modpack: None,
        pack_origin: None,
        mc_version: req.mc().unwrap_or_default().to_string(),
        loader,
        loader_version,
        created: now,
        last_played: None,
        art: None,
        ram_mb: None,
        jvm_args: None,
        resolution: None,
        launcher_version_id: None,
    }
}

fn create_file(instance: &Path) -> PathBuf {
    instance.join(".doki").join("create.json")
}

/// What a finished install changes on the profile.
struct Installed {
    mc: String,
    loader: Loader,
    loader_version: Option<String>,
    pack_name: Option<String>,
    launcher_version_id: String,
}

fn install(app: &AppHandle, id: &str, req: &CreateReq) -> Result<Installed, String> {
    let paths = app.state::<McState>().paths.clone();
    let instance = paths.instance(id);
    let cache = paths.cache();
    let official = Official::default_windows().ok_or("APPDATA is not set")?;
    let java = JavaFinder::default_windows();
    let meta = LoaderMeta::new();
    let modrinth = Modrinth::new();
    let step = |s: &str, pct: u8, msg: &str| progress(app, id, s, pct, Some(msg));
    match req.source {
        Source::Doki => {
            let mc = req.mc().unwrap_or_default();
            let v = doki_client_versions().into_iter().find(|v| v.mc == mc).ok_or("Sovereign Client version not found")?;
            step("loader", 10, "Fabric kuruluyor");
            let lvid = meta.install(Loader::Fabric, &v.mc, Some(&v.fabric_loader), &official, &java, &cache).map_err(err)?;
            step("mods", 40, "Modlar indiriliyor");
            install_fresh(&instance, || install_doki_client_with(&v, &req.optional_mods, &instance, &modrinth))?;
            Ok(Installed { mc: v.mc, loader: Loader::Fabric, loader_version: Some(v.fabric_loader), pack_name: None, launcher_version_id: lvid })
        }
        Source::Scratch => {
            let mc = req.mc().unwrap_or_default().to_string();
            let loader = req.loader.unwrap_or(Loader::Vanilla);
            let lv = match (loader, req.loader_version.clone().filter(|v| !v.is_empty())) {
                (Loader::Vanilla, _) => None,
                (_, Some(v)) => Some(v),
                (l, None) => Some(
                    meta.loader_versions(l, &mc).map_err(err)?.into_iter().next().ok_or(format!("No loader version found for {mc}"))?,
                ),
            };
            step("loader", 10, "Installing loader");
            let lvid = meta.install(loader, &mc, lv.as_deref(), &official, &java, &cache).map_err(err)?;
            Ok(Installed { mc, loader, loader_version: lv, pack_name: None, launcher_version_id: lvid })
        }
        Source::Mrpack | Source::ModrinthPack => {
            let pack = match &req.pack_project_id {
                Some(pid) if req.source == Source::ModrinthPack => {
                    step("mods", 5, "Modpack indiriliyor");
                    let f = modrinth.latest_pack_file(pid).map_err(err)?;
                    modrinth.download(&f, &cache.join("packs")).map_err(err)?
                }
                _ => PathBuf::from(req.mrpack_path.as_deref().unwrap_or_default().trim()),
            };
            let info = mrpack::read_pack(&pack).map_err(err)?;
            step("loader", 10, "Installing loader");
            let lvid =
                meta.install(info.loader, &info.mc, info.loader_version.as_deref(), &official, &java, &cache).map_err(err)?;
            step("mods", 40, "Modlar indiriliyor");
            install_fresh(&instance, || mrpack::install_pack(&pack, &instance, &modrinth))?;
            let name = Some(info.name.trim().to_string()).filter(|n| !n.is_empty()).or_else(|| req.pack_project_id.clone());
            Ok(Installed { mc: info.mc, loader: info.loader, loader_version: info.loader_version, pack_name: name, launcher_version_id: lvid })
        }
        Source::Curseforge => {
            let dir = cf_dir(req)?;
            let cf = curseforge::read_instance(&dir).map_err(err)?;
            step("loader", 10, "Installing loader");
            let lvid = meta.install(cf.loader, &cf.mc, cf.loader_version.as_deref(), &official, &java, &cache).map_err(err)?;
            step("mods", 40, "Copying mods");
            install_fresh(&instance, || curseforge::import(&dir, &instance, &modrinth))?;
            Ok(Installed { mc: cf.mc, loader: cf.loader, loader_version: cf.loader_version, pack_name: Some(cf.name), launcher_version_id: lvid })
        }
    }
}

/// The CurseForge app's instances on this PC, for New profile.
#[tauri::command]
pub async fn mc_cf_instances() -> Result<Vec<curseforge::CfInstance>, String> {
    blocking(|| Ok(curseforge::default_root().map(|r| curseforge::list(&r)).unwrap_or_default())).await
}

/// Installs on a thread; the profile stays busy until it ends.
fn spawn_install(app: AppHandle, busy: Busy, req: CreateReq) {
    std::thread::spawn(move || {
        let id = busy.id.clone();
        let res = install(&app, &id, &req);
        let st = app.state::<McState>();
        let Ok(mut g) = st.inner.lock() else { return };
        match res {
            Ok(done) => {
                let default = default_name(&req);
                if let Some(p) = g.store.profiles.iter_mut().find(|p| p.id == id) {
                    // A rename made meanwhile wins over the pack's name.
                    if let Some(n) = done.pack_name.clone().filter(|_| p.name == default && req.name.trim().is_empty()) {
                        p.name = n;
                    }
                    p.mc_version = done.mc;
                    p.loader = done.loader;
                    p.loader_version = done.loader_version;
                    p.from_modpack = done.pack_name.filter(|_| req.source != Source::Scratch && req.source != Source::Doki);
                    p.pack_origin = match req.source {
                        Source::Mrpack | Source::ModrinthPack => Some(PackOrigin::Modrinth),
                        Source::Curseforge => Some(PackOrigin::Curseforge),
                        Source::Doki | Source::Scratch => None,
                    };
                    p.launcher_version_id = Some(done.launcher_version_id);
                }
                g.status.remove(&id);
                if let Err(e) = st.save(&g) {
                    g.status.insert(id.clone(), Status::Error(e.clone()));
                    drop(g);
                    return progress(&app, &id, "error", 0, Some(&e));
                }
                drop(g);
                let _ = std::fs::remove_file(create_file(&st.paths.instance(&id)));
                progress(&app, &id, "done", 100, None);
            }
            Err(e) => {
                log::warn!("minecraft kurulumu başarısız ({id}): {e}");
                g.status.insert(id.clone(), Status::Error(e.clone()));
                drop(g);
                progress(&app, &id, "error", 0, Some(&e));
            }
        }
        drop(busy);
    });
}

#[tauri::command]
pub async fn mc_create(req: CreateReq, app: AppHandle) -> Result<McProfileView, String> {
    blocking(move || {
        validate(&req, &doki_client_versions())?;
        let st = app.state::<McState>();
        let p = {
            let mut g = st.lock()?;
            let mut ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
            while g.store.get(&new_profile_id(ms)).is_some() || st.paths.instance(&new_profile_id(ms)).exists() {
                ms += 1;
            }
            let p = new_profile(&req, new_profile_id(ms), now_unix());
            let file = create_file(&st.paths.instance(&p.id));
            std::fs::create_dir_all(file.parent().expect("has parent")).map_err(|e| e.to_string())?;
            let json = serde_json::to_vec_pretty(&req).map_err(|e| e.to_string())?;
            aurum_library::write_atomic(&file, &json).map_err(|e| e.to_string())?;
            g.store.upsert(p.clone());
            if let Err(e) = st.save(&g) {
                g.store.remove(&p.id);
                return Err(e);
            }
            g.status.insert(p.id.clone(), Status::Installing);
            g.busy.insert(p.id.clone());
            p
        };
        spawn_install(app.clone(), Busy { app: app.clone(), id: p.id.clone() }, req);
        Ok(view(&app, p, Some(Status::Installing)))
    })
    .await
}

#[tauri::command]
pub async fn mc_retry(id: String, app: AppHandle) -> Result<(), String> {
    blocking(move || {
        let (busy, p) = begin(&app, &id)?;
        let st = app.state::<McState>();
        if p.launcher_version_id.is_some() {
            return Err("Profile is already installed".into());
        }
        let req: CreateReq = std::fs::read(create_file(&st.paths.instance(&id)))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .ok_or("Setup info not found; delete the profile and create it again")?;
        st.lock()?.status.insert(id.clone(), Status::Installing);
        progress(&app, &id, "loader", 0, None);
        spawn_install(app.clone(), busy, req);
        Ok(())
    })
    .await
}

// ---------- list, versions ----------

#[tauri::command]
pub async fn mc_profiles(app: AppHandle) -> Result<Vec<McProfileView>, String> {
    blocking(move || {
        let list: Vec<(McProfile, Option<Status>)> = {
            let st = app.state::<McState>();
            let g = st.lock()?;
            g.store.profiles.iter().map(|p| (p.clone(), g.status.get(&p.id).cloned())).collect()
        };
        Ok(list.into_iter().map(|(p, s)| view(&app, p, s)).collect())
    })
    .await
}

#[tauri::command]
pub async fn mc_versions(kind: ProfileKind) -> Result<Vec<McVersionView>, String> {
    blocking(move || match kind {
        ProfileKind::DokiClient => {
            Ok(doki_client_versions().into_iter().map(|v| McVersionView { mc: v.mc, available: v.verified }).collect())
        }
        ProfileKind::Custom => Ok(Mojang::new()
            .release_versions(MIN_MC, "9999")
            .map_err(err)?
            .into_iter()
            .map(|mc| McVersionView { mc, available: true })
            .collect()),
        ProfileKind::Rust => Ok(vec![McVersionView { mc: "26.3".into(), available: false }]),
    })
    .await
}

#[tauri::command]
pub async fn mc_loader_versions(mc: String, loader: Loader) -> Result<Vec<String>, String> {
    blocking(move || LoaderMeta::new().loader_versions(loader, &mc).map_err(err)).await
}

#[tauri::command]
pub fn mc_optional_mods(mc: String) -> Vec<OptionalView> {
    let Some(v) = doki_client_versions().into_iter().find(|v| v.mc == mc) else { return vec![] };
    let info = doki_client_optional_info();
    v.optional
        .iter()
        .map(|o| match info.iter().find(|i| i.project_id == o.project_id) {
            Some(i) => OptionalView {
                project_id: o.project_id.clone(),
                title: i.title.clone(),
                desc_tr: i.desc_tr.clone(),
                license_note_tr: i.license_note_tr.clone(),
            },
            None => OptionalView {
                project_id: o.project_id.clone(),
                title: o.project_id.clone(),
                desc_tr: String::new(),
                license_note_tr: String::new(),
            },
        })
        .collect()
}

#[tauri::command]
pub async fn mc_search_packs(query: String, offset: u32) -> Result<Vec<ModHit>, String> {
    blocking(move || Modrinth::new().search_packs(&query, offset).map_err(err)).await
}

// ---------- settings, delete ----------

/// Absent -> `None` (keep), `null` -> `Some(None)` (clear), value -> `Some(Some(v))`.
fn double<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Deserialize, Default, Debug)]
pub struct McSettingsPatch {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "double")]
    pub ram_mb: Option<Option<u32>>,
    #[serde(default, deserialize_with = "double")]
    pub jvm_args: Option<Option<String>>,
    #[serde(default, deserialize_with = "double")]
    pub resolution: Option<Option<(u32, u32)>>,
    #[serde(default, deserialize_with = "double")]
    pub art: Option<Option<String>>,
}

pub fn apply_patch(p: &mut McProfile, patch: McSettingsPatch) -> Result<(), String> {
    if let Some(n) = patch.name {
        let n = n.trim();
        if n.is_empty() || n.chars().count() > 64 {
            return Err("Profile name must be 1–64 characters".into());
        }
        p.name = n.to_string();
    }
    if let Some(r) = patch.ram_mb {
        if r.is_some_and(|r| !(1024..=65536).contains(&r)) {
            return Err("RAM must be between 1024 and 65536 MB".into());
        }
        p.ram_mb = r;
    }
    if let Some(a) = patch.jvm_args {
        p.jvm_args = a.map(|a| a.trim().to_string()).filter(|a| !a.is_empty());
    }
    if let Some(r) = patch.resolution {
        if r.is_some_and(|(w, h)| !(1..=16384).contains(&w) || !(1..=16384).contains(&h)) {
            return Err("Invalid window size".into());
        }
        p.resolution = r;
    }
    if let Some(a) = patch.art {
        if a.as_deref().is_some_and(|a| !Path::new(a).is_file()) {
            return Err("Image not found".into());
        }
        p.art = a.map(PathBuf::from);
    }
    Ok(())
}

#[tauri::command]
pub fn mc_update(id: String, patch: McSettingsPatch, app: AppHandle) -> Result<McProfileView, String> {
    {
        let st = app.state::<McState>();
        let mut g = st.lock()?;
        let mut p = g.store.get(&id).cloned().ok_or("Profile not found")?;
        apply_patch(&mut p, patch)?;
        let old = g.store.get(&id).cloned();
        g.store.upsert(p.clone());
        if let Err(e) = st.save(&g) {
            g.store.upsert(old.expect("present"));
            return Err(e);
        }
        if let Some(a) = &p.art {
            let _ = app.asset_protocol_scope().allow_file(a);
        }
    }
    view_of(&app, &id)
}

fn running_id(app: &AppHandle) -> Option<String> {
    app.state::<SharedState>().lock().ok()?.running.as_ref().map(|(id, _)| id.clone())
}

#[tauri::command]
pub async fn mc_delete(id: String, app: AppHandle) -> Result<(), String> {
    blocking(move || {
        if running_id(&app).as_deref() == Some(id.as_str()) {
            return Err("A profile cannot be deleted while the game is running".into());
        }
        let (_busy, _) = begin(&app, &id)?;
        let st = app.state::<McState>();
        let instance = st.paths.instance(&id);
        if instance.exists() {
            std::fs::remove_dir_all(&instance).map_err(|e| format!("Could not delete profile folder: {e}"))?;
        }
        {
            let mut g = st.lock()?;
            g.store.remove(&id);
            g.status.remove(&id);
            st.save(&g)?;
        }
        // The shared versions/ folder stays: other launcher profiles may use it.
        if let Some(Err(e)) = Official::default_windows().map(|o| o.remove_profile(&id)) {
            log::warn!("resmî launcher profili silinemedi ({id}): {e}");
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn mc_open_folder(id: String, app: AppHandle) -> Result<(), String> {
    let st = app.state::<McState>();
    if !valid_id(&id) || st.lock()?.store.get(&id).is_none() {
        return Err("Profile not found".into());
    }
    let dir = st.paths.instance(&id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer.exe").arg(dir).spawn().map(drop).map_err(|e| e.to_string())
}

// ---------- mods ----------

fn instance_of(app: &AppHandle, id: &str) -> Result<(McProfile, PathBuf), String> {
    let st = app.state::<McState>();
    let p = st.lock()?.store.get(id).filter(|_| valid_id(id)).cloned().ok_or("Profile not found")?;
    Ok((p, st.paths.instance(id)))
}

#[tauri::command]
pub fn mc_list_mods(id: String, app: AppHandle) -> Result<Vec<ModEntry>, String> {
    Ok(ModIndex::load(&instance_of(&app, &id)?.1).mods)
}

#[tauri::command]
/// `kind`: "mod", "resourcepack" or "shader" (Modrinth project types).
pub async fn mc_search_mods(id: String, kind: String, query: String, offset: u32, app: AppHandle) -> Result<Vec<ModHit>, String> {
    blocking(move || {
        let (p, _) = instance_of(&app, &id)?;
        Modrinth::new().search(&query, &p.mc_version, p.loader, &kind, offset).map_err(err)
    })
    .await
}

#[tauri::command]
pub async fn mc_worlds(id: String, app: AppHandle) -> Result<Vec<aurum_minecraft::worlds::World>, String> {
    blocking(move || Ok(aurum_minecraft::worlds::list(&instance_of(&app, &id)?.1))).await
}

/// Not while this profile's game is open: a world being written can be copied half-saved.
#[tauri::command]
pub async fn mc_world_backup(id: String, folder: String, app: AppHandle) -> Result<(), String> {
    if running_id(&app).as_deref() == Some(id.as_str()) {
        return Err("Close the game first".into());
    }
    blocking(move || aurum_minecraft::worlds::backup(&instance_of(&app, &id)?.1, &folder).map(drop).map_err(err)).await
}

/// Not while this profile's game is open: it would be writing to the world being replaced.
#[tauri::command]
pub async fn mc_world_restore(id: String, folder: String, file: String, app: AppHandle) -> Result<(), String> {
    if running_id(&app).as_deref() == Some(id.as_str()) {
        return Err("Close the game first".into());
    }
    blocking(move || aurum_minecraft::worlds::restore(&instance_of(&app, &id)?.1, &folder, &file).map_err(err)).await
}

#[tauri::command]
pub fn mc_list_packs(id: String, app: AppHandle) -> Result<Vec<PackEntry>, String> {
    Ok(packs::list(&instance_of(&app, &id)?.1))
}

#[tauri::command]
pub async fn mc_add_pack(id: String, kind: String, project_id: String, title: String, app: AppHandle) -> Result<Vec<PackEntry>, String> {
    blocking(move || {
        if !valid_token(&project_id) {
            return Err("Invalid project ID".into());
        }
        let pack_kind = PackKind::parse(&kind).ok_or("Unknown content type")?;
        let (_busy, p) = begin(&app, &id)?;
        let instance = app.state::<McState>().paths.instance(&id);
        let modrinth = Modrinth::new();
        let file = modrinth.pack_file(&project_id, &p.mc_version, &kind).map_err(err)?;
        let title: String = title.chars().take(80).collect();
        packs::install(&instance, pack_kind, &title, &file, |f, d| modrinth.download(f, d)).map_err(err)
    })
    .await
}

#[tauri::command]
pub async fn mc_remove_pack(id: String, project_id: String, app: AppHandle) -> Result<Vec<PackEntry>, String> {
    blocking(move || {
        let _busy = begin(&app, &id)?;
        packs::remove(&app.state::<McState>().paths.instance(&id), &project_id).map_err(err)
    })
    .await
}

#[tauri::command]
pub async fn mc_add_mod(id: String, project_id: String, app: AppHandle) -> Result<Vec<ModEntry>, String> {
    blocking(move || {
        if !valid_token(&project_id) {
            return Err("Invalid mod ID".into());
        }
        let (_busy, p) = begin(&app, &id)?;
        let instance = app.state::<McState>().paths.instance(&id);
        let mut idx = ModIndex::load(&instance);
        let installed: Vec<String> = idx.mods.iter().map(|m| m.project_id.clone()).collect();
        let modrinth = Modrinth::new();
        guarded(&instance, || {
            let files = modrinth.resolve(&project_id, &p.mc_version, p.loader, &installed)?;
            for f in &files {
                modrinth.download(f, &mods::staging_dir(&instance))?;
            }
            mods::snapshot(&instance, "ekle")?;
            idx.add(files, false)
        })?;
        Ok(ModIndex::load(&instance).mods)
    })
    .await
}

#[tauri::command]
pub async fn mc_toggle_mod(id: String, project_id: String, on: bool, app: AppHandle) -> Result<Vec<ModEntry>, String> {
    blocking(move || {
        let _busy = begin(&app, &id)?;
        toggle(&app.state::<McState>().paths.instance(&id), &project_id, on)
    })
    .await
}

/// Snapshot first, so "undo" reverts this toggle rather than the change before it.
fn toggle(instance: &Path, project_id: &str, on: bool) -> Result<Vec<ModEntry>, String> {
    let mut idx = ModIndex::load(instance);
    guarded(instance, || {
        mods::snapshot(instance, "ac-kapat")?;
        idx.set_enabled(instance, project_id, on)
    })?;
    Ok(idx.mods)
}

#[tauri::command]
pub async fn mc_remove_mod(id: String, project_id: String, app: AppHandle) -> Result<Vec<ModEntry>, String> {
    blocking(move || {
        let _busy = begin(&app, &id)?;
        let instance = app.state::<McState>().paths.instance(&id);
        let mut idx = ModIndex::load(&instance);
        guarded(&instance, || {
            mods::snapshot(&instance, "kaldir")?;
            idx.remove(&instance, &project_id)
        })?;
        Ok(ModIndex::load(&instance).mods)
    })
    .await
}

#[tauri::command]
pub async fn mc_undo(id: String, app: AppHandle) -> Result<Vec<ModEntry>, String> {
    blocking(move || {
        let _busy = begin(&app, &id)?;
        let instance = app.state::<McState>().paths.instance(&id);
        mods::undo_last(&instance).map_err(err)?;
        Ok(ModIndex::load(&instance).mods)
    })
    .await
}

// ---------- launch ----------

pub(crate) fn total_memory_mb() -> u64 {
    let mut s = sysinfo::System::new();
    s.refresh_memory();
    s.total_memory() / 1024 / 1024
}

/// The scanned `minecraft:java` game; scanned here if the library scan has not finished yet.
fn minecraft_game(app: &AppHandle) -> Option<Game> {
    let scanned = app.state::<SharedState>().lock().ok().and_then(|s| find_game(&s.games, "minecraft:java").cloned());
    scanned.or_else(|| {
        let (a, p) = (std::env::var_os("APPDATA")?, std::env::var_os("ProgramFiles(x86)")?);
        let package_full_names = aurum_library::scan::xbox::package_full_names_from_registry();
        let scanner = aurum_library::scan::minecraft::MinecraftScanner { appdata: a.into(), program_files_x86: p.into(), package_full_names };
        scanner.scan().ok()?.into_iter().next()
    })
}

#[tauri::command]
pub async fn mc_launch(id: String, app: AppHandle) -> Result<(), String> {
    blocking(move || launch(&app, &id)).await
}

fn launch(app: &AppHandle, id: &str) -> Result<(), String> {
    if running_id(app).as_deref() == Some(id) {
        return Err("This profile is already running".into());
    }
    let (_busy, p) = begin(app, id)?;
    if p.launcher_version_id.is_none() {
        return Err("Profile setup is not complete".into());
    }
    let (Some(official), Some(game)) = (Official::default_windows(), minecraft_game(app)) else {
        return Err(LAUNCHER_MISSING.into());
    };
    let st = app.state::<McState>();
    let instance = st.paths.instance(id);
    std::fs::create_dir_all(&instance).map_err(|e| e.to_string())?;
    let mut entry = p.clone();
    // Automatic RAM is computed at each launch and never stored, so it follows mod count and machine.
    if entry.ram_mb.is_none_or(|r| r == 0) {
        let enabled = ModIndex::load(&instance).mods.iter().filter(|m| m.enabled).count();
        entry.ram_mb = Some(official::auto_ram_mb(total_memory_mb(), enabled));
    }
    if p.kind == ProfileKind::DokiClient
        && let Err(e) = aurum_minecraft::doki_client::uncap_fps(&instance) {
            log::warn!("FPS limit not lifted: {e}");
        }
    let now = now_unix();
    official.upsert_profile(&entry, &instance, &iso_utc(now)).map_err(err)?;

    let on_end = {
        let (app, id, instance) = (app.clone(), id.to_string(), instance.clone());
        Box::new(move |_: aurum_library::WatchEnd| {
            let Some(c) = latest_crash(&instance, now) else { return };
            let ev = McCrashed { id, description: c.description, suspects: c.suspects };
            if let Ok(mut g) = app.state::<McState>().inner.lock() {
                g.crash = Some(ev.clone());
            }
            let _ = app.emit("mc-crashed", ev);
        })
    };
    // Sovereign Client profiles get the full FPS profile unless the user set one for Minecraft.
    launch_and_watch(app.clone(), game, id.to_string(), p.kind == ProfileKind::DokiClient, on_end)?;

    let mut g = st.lock()?;
    if let Some(p) = g.store.profiles.iter_mut().find(|p| p.id == id) {
        p.last_played = Some(now);
    }
    if let Err(e) = st.save(&g) {
        log::warn!("son oynama kaydedilemedi: {e}");
    }
    Ok(())
}

// ---------- official launcher install ----------

/// `mc_launch` error when the official launcher is not installed; the page offers `mc_install_launcher`.
pub const LAUNCHER_MISSING: &str = "launcher_missing";
const INSTALL_LIMIT: Duration = Duration::from_secs(15 * 60);

static INSTALLING: AtomicBool = AtomicBool::new(false);

/// Held while winget runs; a second install is refused until it drops.
struct InstallGuard;

impl InstallGuard {
    fn take() -> Option<Self> {
        (!INSTALLING.swap(true, Ordering::SeqCst)).then_some(InstallGuard)
    }
}

impl Drop for InstallGuard {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::SeqCst);
    }
}

fn winget_command() -> Command {
    let mut cmd = Command::new("winget");
    cmd.args(["install", "--id", "Mojang.MinecraftLauncher", "-e", "--source", "winget"])
        .args(["--accept-package-agreements", "--accept-source-agreements", "--silent"])
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

enum Fail {
    NoWinget,
    Timeout,
    Exit(Option<i32>),
    Io(std::io::Error),
}

fn fail_message(f: &Fail, tail: &str) -> String {
    let head = match f {
        Fail::NoWinget => "Windows Package Manager (winget) not found".to_string(),
        Fail::Timeout => "Kurulum 15 dakikada bitmedi, durduruldu".to_string(),
        // winget exit codes are HRESULTs, documented in hex.
        Fail::Exit(code) => format!("Installation failed (exit code {})", code.map_or("none".into(), |c| format!("{:#x}", c as u32))),
        Fail::Io(e) => format!("Could not start installation: {e}"),
    };
    let msg = format!("{head}. The download page has been opened; you can install the Minecraft Launcher from there.");
    if tail.is_empty() { msg } else { format!("{msg}\n{tail}") }
}

/// Last 20 non-blank lines; winget redraws its progress with `\r` and may write in the OEM code page.
fn log_tail(log: &Path) -> String {
    let bytes = std::fs::read(log).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.split(['\r', '\n']).map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(20)..].join("\n")
}

fn run_winget(log: &Path) -> Result<(), Fail> {
    let out = std::fs::File::create(log).map_err(Fail::Io)?;
    let err = out.try_clone().map_err(Fail::Io)?;
    let mut child = winget_command().stdout(out).stderr(err).spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Fail::NoWinget,
        _ => Fail::Io(e),
    })?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(Fail::Io)? {
            return if status.success() { Ok(()) } else { Err(Fail::Exit(status.code())) };
        }
        if start.elapsed() >= INSTALL_LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Fail::Timeout);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[derive(Clone, Serialize)]
struct LauncherInstall<'a> {
    step: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<&'a str>,
}

/// Installs the official launcher with winget, then rescans so `minecraft:java` appears.
/// On failure the download page is opened and the error carries the winget log tail.
#[tauri::command]
pub async fn mc_install_launcher(app: AppHandle) -> Result<(), String> {
    blocking(move || install_launcher(&app)).await
}

fn install_launcher(app: &AppHandle) -> Result<(), String> {
    let Some(_guard) = InstallGuard::take() else {
        return Err("Minecraft Launcher is already being installed".into());
    };
    let emit = |step: &str, message: Option<&str>| {
        let _ = app.emit("mc-launcher-install", LauncherInstall { step, message });
    };
    emit("start", None);
    let cache = app.state::<McState>().paths.cache();
    let _ = std::fs::create_dir_all(&cache);
    let log = cache.join("launcher-install.log");
    if let Err(f) = run_winget(&log) {
        let _ = std::process::Command::new("explorer.exe").arg(DOWNLOAD_URL).spawn();
        let msg = fail_message(&f, &log_tail(&log));
        log::warn!("minecraft launcher kurulamadı: {msg}");
        emit("error", Some(&msg));
        return Err(msg);
    }
    crate::commands::scan_and_publish(app);
    emit("done", None);
    Ok(())
}

/// The last crash summary, once (the page may have missed `mc-crashed` while its window was closed).
#[tauri::command]
pub fn mc_take_crash(app: AppHandle) -> Result<Option<McCrashed>, String> {
    Ok(app.state::<McState>().lock()?.crash.take())
}

#[cfg(test)]
mod tests {
    use super::*;
    use aurum_minecraft::doki_client::OptionalMod;

    fn req(json: &str) -> CreateReq {
        serde_json::from_str(json).unwrap()
    }

    fn doki() -> Vec<DokiClientVersion> {
        vec![DokiClientVersion {
            mc: "1.21.1".into(),
            fabric_loader: "0.16.10".into(),
            verified: false,
            mods: vec![],
            optional: vec![OptionalMod { project_id: "NNAgCjsB".into(), files: vec![] }],
        }]
    }

    #[test]
    fn launcher_missing_is_a_stable_code() {
        assert_eq!(LAUNCHER_MISSING, "launcher_missing");
    }

    #[test]
    fn winget_command_line() {
        let cmd = winget_command();
        assert_eq!(cmd.get_program(), "winget");
        let args: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        let want = ["install", "--id", "Mojang.MinecraftLauncher", "-e", "--source", "winget"];
        assert_eq!(args, [&want[..], &["--accept-package-agreements", "--accept-source-agreements", "--silent"]].concat());
    }

    #[test]
    fn install_failure_messages() {
        let m = fail_message(&Fail::NoWinget, "");
        assert!(m.contains("winget") && m.contains("download page has been opened"), "{m}");
        assert!(!m.ends_with('\n'));
        let m = fail_message(&Fail::Exit(Some(-1978335189)), "satır 1\nHata: paket yok");
        assert!(m.contains("0x8a15002b") && m.ends_with("\nsatır 1\nHata: paket yok"), "{m}");
        assert!(fail_message(&Fail::Timeout, "").contains("15 dakika"));
        assert!(fail_message(&Fail::Io(std::io::Error::other("erişim yok")), "").contains("erişim yok"));
    }

    #[test]
    fn install_log_tail_skips_progress_noise() {
        let log = std::env::temp_dir().join(format!("doki-tail-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&log);
        assert_eq!(log_tail(&log), "");
        let mut s = String::new();
        for i in 0..30 {
            s += &format!("satır {i}\r\n");
        }
        s += "  - \r  \\ \r\r\nBitti\n";
        std::fs::write(&log, s).unwrap();
        let tail = log_tail(&log);
        let _ = std::fs::remove_file(&log);
        assert!(tail.starts_with("satır 13\n") && tail.ends_with("\\\nBitti"), "{tail}");
    }

    #[test]
    fn only_one_launcher_install_at_a_time() {
        let a = InstallGuard::take().unwrap();
        assert!(InstallGuard::take().is_none());
        drop(a);
        assert!(InstallGuard::take().is_some());
    }

    #[test]
    fn create_req_validation() {
        let ok = |j: &str| validate(&req(j), &doki());
        assert_eq!(ok(r#"{"name":"a","kind":"custom","source":"scratch"}"#), Err("No Minecraft version selected".into()));
        assert_eq!(ok(r#"{"name":"a","kind":"custom","source":"scratch","mc":" "}"#), Err("No Minecraft version selected".into()));
        assert!(ok(r#"{"name":"a","kind":"custom","source":"scratch","mc":"1.20.1","loader":"neo_forge"}"#).is_ok());
        assert!(ok(r#"{"name":"a","kind":"custom","source":"scratch","mc":"../x"}"#).is_err());
        assert_eq!(
            ok(r#"{"name":"a","kind":"custom","source":"mrpack","mrpack_path":"C:\\p\\pack.zip"}"#),
            Err("File must have the .mrpack extension".into())
        );
        assert!(ok(r#"{"name":"a","kind":"custom","source":"mrpack"}"#).is_err());
        assert!(ok(r#"{"name":"","kind":"custom","source":"mrpack","mrpack_path":"C:\\p\\Pack.MRPACK"}"#).is_ok());
        assert_eq!(ok(r#"{"name":"r","kind":"rust","source":"scratch","mc":"26.3"}"#), Err("Rust profile coming soon".into()));
        assert!(ok(r#"{"name":"a","kind":"custom","source":"doki","mc":"1.21.1"}"#).is_err());
        assert!(ok(r#"{"name":"a","kind":"doki_client","source":"doki","mc":"1.21.1","optional_mods":["NNAgCjsB"]}"#).is_ok());
        assert!(ok(r#"{"name":"a","kind":"doki_client","source":"doki","mc":"1.21.1","optional_mods":["x"]}"#).is_err());
        assert!(ok(r#"{"name":"a","kind":"doki_client","source":"doki","mc":"1.8.9"}"#).is_err());
        assert!(ok(r#"{"name":"a","kind":"custom","source":"modrinth_pack","pack_project_id":"1KVo5zza"}"#).is_ok());
        assert!(ok(r#"{"name":"a","kind":"custom","source":"modrinth_pack"}"#).is_err());
    }

    #[test]
    fn only_untouched_old_default_names_are_renamed() {
        let mut store = ProfileStore::default();
        let mk = |name: &str, kind: &str| new_profile(&req(&format!(r#"{{"name":"{name}","kind":"{kind}","source":"{}","mc":"26.3"}}"#, if kind == "custom" { "scratch" } else { "doki" })), "p".into(), 0);
        store.profiles = vec![mk("Doki Client 26.3", "doki_client"), mk("Doki Client best", "doki_client"), mk("Doki Client 26.3", "custom")];
        assert!(rename_old_defaults(&mut store));
        let names: Vec<_> = store.profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Sovereign Client 26.3", "Doki Client best", "Doki Client 26.3"]);
        assert!(!rename_old_defaults(&mut store));
    }

    #[test]
    fn new_profile_defaults() {
        let p = new_profile(&req(r#"{"name":" ","kind":"custom","source":"mrpack","mrpack_path":"C:\\d\\Cool Pack.mrpack"}"#), "p1".into(), 7);
        assert_eq!((p.name.as_str(), p.created, p.launcher_version_id), ("Cool Pack", 7, None));
        let p = new_profile(&req(r#"{"name":"","kind":"doki_client","source":"doki","mc":"1.21.1"}"#), "p2".into(), 0);
        assert_eq!((p.name.as_str(), p.loader, p.mc_version.as_str()), ("Sovereign Client 1.21.1", Loader::Fabric, "1.21.1"));
    }

    #[test]
    fn iso_utc_formats_like_the_launcher() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_utc(1_700_000_000), "2023-11-14T22:13:20.000Z");
        assert_eq!(iso_utc(951_782_400), "2000-02-29T00:00:00.000Z");
        assert_eq!(iso_utc(1_798_761_599), "2026-12-31T23:59:59.000Z");
    }

    #[test]
    fn patch_keeps_absent_and_clears_null() {
        let mut p = new_profile(&req(r#"{"name":"a","kind":"custom","source":"scratch","mc":"1.21.1"}"#), "p1".into(), 0);
        p.ram_mb = Some(4096);
        p.jvm_args = Some("-Xss1M".into());
        let patch: McSettingsPatch = serde_json::from_str(r#"{"name":" Yeni ","jvm_args":null,"resolution":[1280,720]}"#).unwrap();
        apply_patch(&mut p, patch).unwrap();
        assert_eq!((p.name.as_str(), p.ram_mb, p.jvm_args.clone(), p.resolution), ("Yeni", Some(4096), None, Some((1280, 720))));
        let bad: McSettingsPatch = serde_json::from_str(r#"{"ram_mb":100}"#).unwrap();
        assert!(apply_patch(&mut p, bad).is_err());
        let clear: McSettingsPatch = serde_json::from_str(r#"{"ram_mb":null}"#).unwrap();
        apply_patch(&mut p, clear).unwrap();
        assert_eq!(p.ram_mb, None);
    }

    #[test]
    fn ids_and_tokens() {
        assert!(valid_id("pmi3k2x1a") && !valid_id("p") && !valid_id("") && !valid_id("p../") && !valid_id("x1"));
        assert!(valid_token("1.21.1") && valid_token("26.1.2") && !valid_token("../a") && !valid_token("a/b"));
    }

    #[test]
    fn fresh_install_leaves_nothing_to_undo() {
        let d = std::env::temp_dir().join(format!("doki-fresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let inst = d.as_path();
        install_fresh(inst, || {
            mods::snapshot(inst, "doki-client")?;
            std::fs::create_dir_all(inst.join("mods"))?;
            std::fs::write(inst.join("mods").join("a.jar"), b"A")?;
            Ok(())
        })
        .unwrap();
        assert!(matches!(mods::undo_last(inst), Err(McError::NotFound(_))));
        assert!(inst.join("mods/a.jar").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn undo_after_toggle_reverts_only_the_toggle() {
        let d = std::env::temp_dir().join(format!("doki-toggle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(".doki")).unwrap();
        std::fs::create_dir_all(d.join("mods")).unwrap();
        std::fs::write(d.join("mods/a.jar"), b"A").unwrap();
        let entry = r#"{"project_id":"a","version_id":"v","file_name":"a.jar","sha512":"h","enabled":true,"bundled":false}"#;
        std::fs::write(d.join(".doki/mods.json"), format!(r#"{{"mods":[{entry}]}}"#)).unwrap();
        mods::snapshot(&d, "ekle").unwrap(); // an earlier change
        let list = toggle(&d, "a", false).unwrap();
        assert!(!list[0].enabled && d.join("mods/a.jar.disabled").exists());
        mods::undo_last(&d).unwrap();
        assert!(d.join("mods/a.jar").exists() && ModIndex::load(&d).mods[0].enabled);
        // The earlier change's snapshot is still there.
        assert!(mods::undo_last(&d).is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn guarded_undoes_a_failed_change_after_snapshot() {
        let d = std::env::temp_dir().join(format!("doki-guarded-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("mods")).unwrap();
        std::fs::write(d.join("mods").join("a.jar"), b"A").unwrap();
        let r: Result<(), String> = guarded(&d, || {
            mods::snapshot(&d, "t")?;
            std::fs::write(d.join("mods").join("b.jar"), b"B")?;
            Err(McError::Invalid("x".into()))
        });
        assert!(r.is_err());
        assert!(d.join("mods/a.jar").exists() && !d.join("mods/b.jar").exists());
        // A failure before any snapshot undoes nothing.
        let r: Result<(), String> = guarded(&d, || Err(McError::Invalid("y".into())));
        assert!(r.is_err() && d.join("mods/a.jar").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
