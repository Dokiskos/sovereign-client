use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use aurum_library::{
    cached_card, default_scanners, scan_all, watch_game, ArtResolver, Game, GameId, HiddenGame, LibraryStore, PlayStats,
    ProcInfo, Source, SysProcesses, WatchEnd,
};
use aurum_library::tune::{is_protected_process, Engine, Journal, Priority, Profile as TuneProfile, WindowsOps};
use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewWindow, WebviewWindowBuilder};
use crate::discord::{self, Presence};

pub struct AppState {
    pub store: LibraryStore,
    pub games: Vec<Game>,
    pub data_dir: PathBuf,
    /// A scan (list + art fill) is running; a rescan meanwhile is a no-op.
    pub scanning: bool,
    /// The watched game's id and the flag that cancels its watch.
    pub running: Option<(String, Arc<AtomicBool>)>,
    /// Last launched game, so a recreated window selects it again.
    pub last_played: Option<String>,
    /// The main window's place before it was destroyed for a game, re-applied when it is rebuilt.
    pub window_geom: Option<WindowGeom>,
}

#[derive(Clone, Copy)]
pub struct WindowGeom {
    pub pos: PhysicalPosition<i32>,
    pub size: PhysicalSize<u32>,
    pub maximized: bool,
}

type Rect = ((i32, i32), (u32, u32));

/// Moves a window of `size` at `pos` fully onto the monitor holding its center (else the first one);
/// a window larger than the monitor keeps its top-left corner on it.
pub fn clamp_to_monitor(pos: (i32, i32), size: (u32, u32), monitors: &[Rect]) -> (i32, i32) {
    let (w, h) = (size.0 as i32, size.1 as i32);
    let (cx, cy) = (pos.0 + w / 2, pos.1 + h / 2);
    let holds = |((mx, my), (mw, mh)): &&Rect| cx >= *mx && cx < mx + *mw as i32 && cy >= *my && cy < my + *mh as i32;
    let Some(((mx, my), (mw, mh))) = monitors.iter().find(holds).or(monitors.first()) else { return pos };
    (pos.0.clamp(*mx, (mx + *mw as i32 - w).max(*mx)), pos.1.clamp(*my, (my + *mh as i32 - h).max(*my)))
}

/// `size` shrunk to the work area of the monitor holding the window center (else the first one).
pub fn clamp_size(pos: (i32, i32), size: (u32, u32), monitors: &[Rect]) -> (u32, u32) {
    let (cx, cy) = (pos.0 + size.0 as i32 / 2, pos.1 + size.1 as i32 / 2);
    let holds = |((mx, my), (mw, mh)): &&Rect| cx >= *mx && cx < mx + *mw as i32 && cy >= *my && cy < my + *mh as i32;
    match monitors.iter().find(holds).or(monitors.first()) {
        Some((_, (mw, mh))) => (size.0.min(*mw), size.1.min(*mh)),
        None => size,
    }
}

fn save_geom(w: &WebviewWindow) -> Option<WindowGeom> {
    // A minimized window reports a parking position far off-screen: not worth keeping.
    if w.is_minimized().unwrap_or(true) {
        return None;
    }
    Some(WindowGeom { pos: w.outer_position().ok()?, size: w.inner_size().ok()?, maximized: w.is_maximized().ok()? })
}

fn apply_geom(w: &WebviewWindow, g: WindowGeom) {
    let monitors: Vec<Rect> = w
        .primary_monitor()
        .ok()
        .flatten()
        .into_iter()
        .chain(w.available_monitors().unwrap_or_default())
        .map(|m| {
            let a = m.work_area();
            ((a.position.x, a.position.y), (a.size.width, a.size.height))
        })
        .collect();
    let size = clamp_size((g.pos.x, g.pos.y), (g.size.width, g.size.height), &monitors);
    let (x, y) = clamp_to_monitor((g.pos.x, g.pos.y), size, &monitors);
    let _ = w.set_position(PhysicalPosition::new(x, y));
    if g.maximized {
        let _ = w.maximize();
    } else {
        let _ = w.set_size(PhysicalSize::new(size.0, size.1));
    }
}

pub type SharedState = Mutex<AppState>;

/// HIDDEN invariant: launch_game sets it just before destroying the window for a game; the
/// ExitRequested handler (lib.rs) consumes it (swap to false) to keep the app alive in the tray;
/// show_main clears it when the window comes back (launch_game also clears it if destroy failed).
pub static HIDDEN: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Deserialize)]
pub struct Settings {
    pub sgdb_api_key: Option<String>,
    pub hide_on_launch: bool,
    pub restore_on_exit: bool,
    /// Empty when a caller predates themes; the UI shows unknown values as "imperial".
    #[serde(default)]
    pub theme: String,
    #[serde(default = "yes")]
    pub auto_update: bool,
    #[serde(default = "yes")]
    pub discord_rpc: bool,
    #[serde(default)]
    pub start_with_windows: bool,
    #[serde(default)]
    pub close_to_tray: bool,
    #[serde(default)]
    pub clips: aurum_library::ClipSettings,
}

fn yes() -> bool {
    true
}

impl From<&LibraryStore> for Settings {
    fn from(s: &LibraryStore) -> Self {
        Settings {
            sgdb_api_key: s.sgdb_api_key.clone(),
            hide_on_launch: s.hide_on_launch,
            restore_on_exit: s.restore_on_exit,
            theme: s.theme.clone(),
            auto_update: s.auto_update,
            discord_rpc: s.discord_rpc,
            start_with_windows: s.start_with_windows,
            close_to_tray: s.close_to_tray,
            clips: s.clips.clone(),
        }
    }
}

pub fn apply_settings(store: &mut LibraryStore, s: Settings) {
    store.sgdb_api_key = s.sgdb_api_key;
    store.hide_on_launch = s.hide_on_launch;
    store.restore_on_exit = s.restore_on_exit;
    store.theme = s.theme;
    store.auto_update = s.auto_update;
    store.discord_rpc = s.discord_rpc;
    store.start_with_windows = s.start_with_windows;
    store.close_to_tray = s.close_to_tray;
    store.clips = s.clips;
}

/// Applies settings to a copy and saves it; the caller swaps it in only on success.
pub fn save_settings(store: &LibraryStore, s: Settings, path: &Path) -> std::io::Result<LibraryStore> {
    let mut next = store.clone();
    apply_settings(&mut next, s);
    next.save(path)?;
    Ok(next)
}

pub fn find_game<'a>(games: &'a [Game], id: &str) -> Option<&'a Game> {
    games.iter().find(|g| g.id.0 == id)
}

/// Fills only art the live list still lacks, so overrides made during the fetch survive.
pub fn merge_filled_art(live: &mut [Game], filled: &[Game]) {
    for f in filled {
        if let Some(g) = live.iter_mut().find(|g| g.id == f.id) {
            if g.art.hero.is_none() {
                g.art.hero = f.art.hero.clone();
            }
            if g.art.logo.is_none() {
                g.art.logo = f.art.logo.clone();
            }
            // Thumbnail and color belong to the hero they were made from: never pair them with another one.
            if g.art.hero != f.art.hero {
                continue;
            }
            if g.art.card.is_none() {
                g.art.card = f.art.card.clone();
            }
            if g.art.accent.is_none() {
                g.art.accent = f.art.accent.clone();
            }
        }
    }
}

fn card_dir(art_dir: &Path, g: &Game) -> PathBuf {
    art_dir.join(g.id.0.replace(':', "_"))
}

/// Generates the grid thumbnail and accent color of every game that lacks them (no lock held).
fn fill_cards(games: &mut [Game], art_dir: &Path) {
    for g in games.iter_mut() {
        if let (None, Some(hero)) = (&g.art.card, &g.art.hero) {
            g.art.card = aurum_library::make_card_thumbnail(hero, &card_dir(art_dir, g));
        }
        if g.art.accent.is_none() {
            g.art.accent = g.art.card.as_ref().or(g.art.hero.as_ref()).or(g.art.logo.as_ref()).and_then(|p| aurum_library::accent_color(p));
        }
    }
}

/// Disk-only art (cached SteamGridDB files, fresh thumbnails) so the first list never shows raw 4K heroes.
fn fill_from_cache(games: &mut [Game], r: &ArtResolver) {
    for g in games.iter_mut() {
        r.fill_from_cache(g);
        if g.art.card.is_none() {
            g.art.card = g.art.hero.as_deref().and_then(|h| cached_card(h, &card_dir(&r.cache_dir, g)));
        }
        // Only from the small cached card: the first list must already carry the color, but cheaply.
        if g.art.accent.is_none() {
            g.art.accent = g.art.card.as_deref().and_then(aurum_library::accent_color);
        }
    }
}

/// Fetches missing hero/logo (8 games in parallel), then builds their thumbnails. No lock held.
fn fetch_missing_art(games: &mut [Game], r: &ArtResolver) {
    let mut missing: Vec<&mut Game> =
        games.iter_mut().filter(|g| g.art.hero.is_none() || g.art.logo.is_none()).collect();
    for chunk in missing.chunks_mut(8) {
        std::thread::scope(|sc| {
            for g in chunk.iter_mut() {
                sc.spawn(move || r.fill(g));
            }
        });
    }
    fill_cards(games, &r.cache_dir);
}

fn resolver(s: &AppState) -> ArtResolver {
    ArtResolver::new(s.data_dir.join("art"), s.store.sgdb_api_key.clone())
}

#[derive(Clone, Serialize)]
struct LibraryEvent<'a> {
    games: &'a [Game],
    scanning: bool,
}

fn emit_library(app: &AppHandle, games: &[Game], scanning: bool) {
    let _ = app.emit("library-updated", LibraryEvent { games, scanning });
}

/// Merges fetched art into the live list and emits it; `end` also closes the running scan.
fn publish(app: &AppHandle, filled: &[Game], end: bool) {
    let Ok(mut s) = app.state::<SharedState>().inner().lock() else { return };
    merge_filled_art(&mut s.games, filled);
    if end {
        s.scanning = false;
    }
    let (games, scanning) = (s.games.clone(), s.scanning);
    drop(s);
    emit_library(app, &games, scanning);
}

/// Publishes the final list and ends the scan on drop, so a panic never leaves rescan disabled.
struct ScanEnd {
    app: AppHandle,
    filled: Vec<Game>,
}

impl Drop for ScanEnd {
    fn drop(&mut self) {
        publish(&self.app, &self.filled, true);
    }
}

pub fn store_path(dir: &Path) -> PathBuf {
    dir.join("library.json")
}

fn lock(state: &SharedState) -> Result<std::sync::MutexGuard<'_, AppState>, String> {
    state.lock().map_err(|e| e.to_string())
}

/// Scans, publishes the list, then fills missing art in the background and publishes again.
/// While a scan runs, returns the current list without starting another.
pub(crate) fn scan_and_publish(app: &AppHandle) -> Vec<Game> {
    let state = app.state::<SharedState>();
    let (snapshot, r) = {
        let Ok(mut s) = state.lock() else { return vec![] };
        if s.scanning {
            return s.games.clone();
        }
        s.scanning = true;
        (s.store.clone(), resolver(&s))
    };
    let mut end = ScanEnd { app: app.clone(), filled: vec![] };
    let mut games = scan_all(&default_scanners(), &snapshot);
    fill_from_cache(&mut games, &r);
    log::info!("tarama bitti: {} oyun", games.len());
    if let Ok(mut s) = state.lock() {
        s.games = games.clone();
    }
    emit_library(app, &games, true);

    end.filled = games.clone();
    std::thread::spawn(move || {
        fill_cards(&mut end.filled, &r.cache_dir);
        publish(&end.app, &end.filled, false);
        fetch_missing_art(&mut end.filled, &r);
        // `end` drops here: final publish with scanning = false.
    });
    games
}

pub fn start_initial_scan(app: AppHandle) {
    std::thread::spawn(move || {
        scan_and_publish(&app);
    });
}

#[tauri::command]
pub fn list_games(state: State<SharedState>) -> Result<Vec<Game>, String> {
    Ok(lock(&state)?.games.clone())
}

/// Undo log of FPS-profile changes; whatever it still holds is reverted at the next start.
pub fn tune_journal(data_dir: &Path) -> PathBuf {
    data_dir.join("tune-journal.json")
}

/// The game's exe as the watcher saw it: "fullscreen optimizations" needs it from the next launch on.
fn remember_exe(app: &AppHandle, id: &GameId, exe: &Path) {
    let state = app.state::<SharedState>();
    let Ok(mut s) = state.lock() else { return };
    if s.store.profiles.get(id).and_then(|p| p.last_exe.as_deref()) == Some(exe) {
        return;
    }
    let mut next = s.store.clone();
    next.profiles.entry(id.clone()).or_default().last_exe = Some(exe.to_path_buf());
    match next.save(&store_path(&s.data_dir)) {
        Ok(()) => s.store = next,
        Err(e) => log::warn!("game exe not saved: {e}"),
    }
}

/// Result of a quick latency check: TCP connect times (no admin rights needed, unlike ICMP ping).
#[derive(Serialize, Debug, PartialEq)]
pub struct PingResult {
    /// Milliseconds of each answered try.
    samples: Vec<u32>,
    lost: u32,
}

/// A host name or IP: letters, digits, dots, dashes, colons (IPv6), at most 253 characters.
fn valid_host(h: &str) -> bool {
    !h.is_empty() && h.len() <= 253 && h.chars().all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c))
}

/// Eight connects to `host`:443, one at a time, each given a second.
#[tauri::command]
pub async fn ping_test(host: String) -> Result<PingResult, String> {
    let host = host.trim().to_string();
    let host = if host.is_empty() { "1.1.1.1".to_string() } else { host };
    if !valid_host(&host) {
        return Err("Invalid host".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        use std::net::{TcpStream, ToSocketAddrs};
        let addr = (host.as_str(), 443).to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("Host not found")?;
        let mut r = PingResult { samples: vec![], lost: 0 };
        for _ in 0..8 {
            let t = std::time::Instant::now();
            match TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(1)) {
                Ok(_) => r.samples.push(t.elapsed().as_millis() as u32),
                Err(_) => r.lost += 1,
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        Ok(r)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Every game's FPS profile and the apps frozen while a game runs (RAM saver).
#[derive(Serialize)]
pub struct TuneView {
    profiles: HashMap<GameId, TuneProfile>,
    freeze_list: Vec<String>,
}

fn tune_view(s: &AppState) -> TuneView {
    TuneView { profiles: s.store.profiles.clone(), freeze_list: s.store.freeze_list.clone() }
}

#[tauri::command]
pub fn tune_get(state: State<SharedState>) -> Result<TuneView, String> {
    Ok(tune_view(&*lock(&state)?))
}

/// Saves a game's profile; the exe the watcher remembered is kept.
#[tauri::command]
pub fn tune_set_profile(id: String, profile: TuneProfile, state: State<SharedState>) -> Result<TuneView, String> {
    let mut s = lock(&state)?;
    let gid = find_game(&s.games, &id).ok_or("game not found")?.id.clone();
    let mut next = s.store.clone();
    let slot = next.profiles.entry(gid).or_default();
    *slot = TuneProfile { last_exe: slot.last_exe.take(), ..profile };
    next.save(&store_path(&s.data_dir)).map_err(|e| e.to_string())?;
    s.store = next;
    Ok(tune_view(&s))
}

/// Process names (like "Discord.exe") to freeze; system, own and anti-cheat processes are refused.
#[tauri::command]
pub fn tune_set_freeze_list(list: Vec<String>, state: State<SharedState>) -> Result<TuneView, String> {
    let list: Vec<String> = list.iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
    if let Some(bad) = list.iter().find(|n| is_protected_process(n) || n.contains(['/', '\\'])) {
        return Err(format!("{bad} cannot be frozen"));
    }
    let mut s = lock(&state)?;
    let mut next = s.store.clone();
    next.freeze_list = list;
    next.save(&store_path(&s.data_dir)).map_err(|e| e.to_string())?;
    s.store = next;
    Ok(tune_view(&s))
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Where the player is inside the game (a Minecraft server, a Roblox experience), under the
/// game's name in the Discord status, for as long as this launch runs.
fn follow_activity(app: &AppHandle, game: &Game, event_id: &str, cancel: &Arc<AtomicBool>) {
    let source = match game.source {
        Source::Roblox => std::env::var_os("LOCALAPPDATA").map(|l| crate::activity::Source::Roblox(PathBuf::from(l).join("Roblox").join("logs"))),
        // A profile plays in its own folder; the library's Minecraft in .minecraft.
        Source::Minecraft if event_id != game.id.0 => {
            Some(crate::activity::Source::Minecraft(app.state::<crate::minecraft::McState>().paths.instance(event_id)))
        }
        Source::Minecraft => std::env::var_os("APPDATA").map(|a| crate::activity::Source::Minecraft(PathBuf::from(a).join(".minecraft"))),
        _ => None,
    };
    let Some(source) = source else { return };
    let (app, cancel) = (app.clone(), cancel.clone());
    let started = std::time::SystemTime::now();
    std::thread::spawn(move || {
        let alive = || !cancel.load(Ordering::Relaxed) && app.state::<SharedState>().lock().is_ok_and(|s| s.running.as_ref().is_some_and(|(_, c)| Arc::ptr_eq(c, &cancel)));
        crate::activity::follow(source, started, alive, |d| app.state::<Presence>().send(discord::Msg::Detail(d)));
    });
}

/// Opens the Terms or the Privacy Policy on GitHub in the browser (only these two addresses).
/// Discord status for something inside the app (chess). A running game keeps its own status.
#[tauri::command]
pub fn discord_status(text: Option<String>, app: AppHandle, state: State<SharedState>) -> Result<(), String> {
    if lock(&state)?.running.is_some() {
        return Ok(());
    }
    app.state::<Presence>().send(text.map_or(discord::Msg::Idle, discord::Msg::Playing));
    Ok(())
}

#[tauri::command]
pub fn open_doc(doc: String) -> Result<(), String> {
    let url = match doc.as_str() {
        "terms" => "https://github.com/Dokiskos/sovereign-client/blob/main/TERMS.md",
        "privacy" => "https://github.com/Dokiskos/sovereign-client/blob/main/PRIVACY.md",
        "minecraft-eula" => "https://aka.ms/MinecraftEULA",
        _ => return Err("unknown document".into()),
    };
    std::process::Command::new("explorer.exe").arg(url).spawn().map(drop).map_err(|e| e.to_string())
}

/// Opens the folder with the app's log files.
#[tauri::command]
pub fn open_logs() -> Result<(), String> {
    let dir = crate::logfile::dir().ok_or("APPDATA is not set")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer.exe").arg(dir).spawn().map(drop).map_err(|e| e.to_string())
}

/// Play time and favorites for the library page.
#[derive(Serialize)]
pub struct LibraryMeta {
    play: HashMap<GameId, PlayStats>,
    favorites: Vec<GameId>,
    /// Games whose background or logo the user picked (the menu offers to reset them).
    custom_hero: Vec<GameId>,
    custom_logo: Vec<GameId>,
}

fn meta(s: &AppState) -> LibraryMeta {
    let o = &s.store.art_overrides;
    LibraryMeta {
        play: s.store.play.clone(),
        favorites: s.store.favorites.clone(),
        custom_hero: o.iter().filter(|(_, a)| a.hero.is_some()).map(|(id, _)| id.clone()).collect(),
        custom_logo: o.iter().filter(|(_, a)| a.logo.is_some()).map(|(id, _)| id.clone()).collect(),
    }
}

/// Drops the background (`kind` "hero") or logo the user picked; a rescan brings back the game's
/// own. The picked file itself is left alone.
#[tauri::command]
pub fn reset_art(id: String, kind: String, app: AppHandle, state: State<SharedState>) -> Result<LibraryMeta, String> {
    let m = {
        let mut s = lock(&state)?;
        let g = find_game(&s.games, &id).cloned().ok_or("game not found")?;
        let mut next = s.store.clone();
        if let Some(o) = next.art_overrides.get_mut(&g.id) {
            match kind.as_str() {
                "hero" => o.hero = None,
                "logo" => o.logo = None,
                _ => return Err("unknown art kind".into()),
            }
            if o.hero.is_none() && o.logo.is_none() {
                next.art_overrides.remove(&g.id);
            }
        }
        next.save(&store_path(&s.data_dir)).map_err(|e| e.to_string())?;
        s.store = next;
        if kind == "hero" {
            // The thumbnail and accent were made from the picked picture.
            let _ = std::fs::remove_file(card_dir(&s.data_dir.join("art"), &g).join("card.jpg"));
        }
        meta(&s)
    };
    start_initial_scan(app);
    Ok(m)
}

#[tauri::command]
pub fn library_meta(state: State<SharedState>) -> Result<LibraryMeta, String> {
    Ok(meta(&*lock(&state)?))
}

#[tauri::command]
pub fn set_favorite(id: String, on: bool, state: State<SharedState>) -> Result<LibraryMeta, String> {
    let mut s = lock(&state)?;
    let mut next = s.store.clone();
    next.set_favorite(&GameId(id), on);
    next.save(&store_path(&s.data_dir)).map_err(|e| e.to_string())?;
    s.store = next;
    Ok(meta(&s))
}

/// Takes a game out of the library (and every later scan) until it is shown again.
#[tauri::command]
pub fn hide_game(id: String, app: AppHandle, state: State<SharedState>) -> Result<(), String> {
    let (games, scanning) = {
        let mut s = lock(&state)?;
        let g = find_game(&s.games, &id).cloned().ok_or("game not found")?;
        let mut next = s.store.clone();
        if !next.hidden.iter().any(|h| h.id == g.id) {
            next.hidden.push(HiddenGame { id: g.id.clone(), name: g.name });
        }
        next.save(&store_path(&s.data_dir)).map_err(|e| e.to_string())?;
        s.store = next;
        s.games.retain(|x| x.id != g.id);
        (s.games.clone(), s.scanning)
    };
    emit_library(&app, &games, scanning);
    Ok(())
}

#[tauri::command]
pub fn hidden_games(state: State<SharedState>) -> Result<Vec<HiddenGame>, String> {
    Ok(lock(&state)?.store.hidden.clone())
}

/// Shows a hidden game again; a rescan brings it back into the library.
#[tauri::command]
pub fn unhide_game(id: String, app: AppHandle, state: State<SharedState>) -> Result<Vec<HiddenGame>, String> {
    let left = {
        let mut s = lock(&state)?;
        let mut next = s.store.clone();
        next.hidden.retain(|h| h.id.0 != id);
        next.save(&store_path(&s.data_dir)).map_err(|e| e.to_string())?;
        s.store = next;
        s.store.hidden.clone()
    };
    start_initial_scan(app);
    Ok(left)
}

#[tauri::command]
pub async fn rescan(app: AppHandle) -> Result<Vec<Game>, String> {
    tauri::async_runtime::spawn_blocking(move || scan_and_publish(&app))
        .await
        .map_err(|e| e.to_string())
}

#[derive(Clone, Serialize)]
struct GameEnded {
    id: String,
    end: String,
}

/// Shows the main window, recreating it from config if it was destroyed for a game.
/// Call off the main thread: building a webview there can deadlock on Windows.
pub fn show_main(app: &AppHandle) {
    HIDDEN.store(false, Ordering::SeqCst);
    let w = match app.get_webview_window("main") {
        Some(w) => w,
        None => {
            let Some(cfg) = app.config().app.windows.first() else { return };
            // Built hidden so it appears straight at its old place.
            match WebviewWindowBuilder::from_config(app, cfg).and_then(|b| b.visible(false).build()) {
                Ok(w) => {
                    let geom = app.state::<SharedState>().lock().ok().and_then(|s| s.window_geom);
                    if let Some(g) = geom {
                        apply_geom(&w, g);
                    }
                    w
                }
                Err(e) => return log::warn!("pencere yeniden açılamadı: {e}"),
            }
        }
    };
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
}

#[tauri::command]
pub fn launch_game(id: String, app: AppHandle, state: State<SharedState>) -> Result<(), String> {
    let game = find_game(&lock(&state)?.games, &id).cloned().ok_or("game not found")?;
    launch_and_watch(app, game, id.clone(), false, Box::new(|_| {}))?;
    lock(&state)?.last_played = Some(id);
    Ok(())
}

/// Starts `game`, marks `event_id` as running and watches the game on a thread: hides the main
/// window if set, and when the game ends clears `running`, runs `on_end`, brings the window back if
/// set and emits "game-ended" with `event_id`. Nothing of that runs when a later launch cancelled
/// this watch. Errs (and changes nothing) when the game could not be started.
pub fn launch_and_watch(
    app: AppHandle,
    game: Game,
    event_id: String,
    auto_tune: bool,
    on_end: Box<dyn FnOnce(WatchEnd) + Send>,
) -> Result<(), String> {
    // The game's FPS profile goes on before it starts (power plan, fullscreen flag, frozen apps).
    let (tune, journal_path) = {
        let state = app.state::<SharedState>();
        let s = lock(&state)?;
        let stored = s.store.profiles.get(&game.id).cloned();
        let profile = stored.clone().filter(TuneProfile::is_active).or_else(|| auto_tune.then(|| max_profile(stored)));
        (profile.map(|p| (p, s.store.freeze_list.clone())), tune_journal(&s.data_dir))
    };
    if let Some((p, freeze)) = &tune {
        for e in Engine::new(&WindowsOps, &Journal::new(&journal_path)).before_launch(p, freeze) {
            log::warn!("{e}");
        }
    }
    if let Err(e) = aurum_library::launch(&game) {
        Engine::new(&WindowsOps, &Journal::new(&journal_path)).revert_all();
        return Err(e.to_string());
    }
    app.state::<Presence>().send(discord::Msg::Playing(game.name.clone()));
    crate::clips::game_started(&app, game.name.clone());
    let id = event_id;
    let cancel = Arc::new(AtomicBool::new(false));
    let (hide, restore) = {
        let state = app.state::<SharedState>();
        let mut s = lock(&state)?;
        if let Some((_, old)) = s.running.replace((id.clone(), cancel.clone())) {
            old.store(true, Ordering::Relaxed);
        }
        (s.store.hide_on_launch, s.store.restore_on_exit)
    };
    let started = (std::time::Instant::now(), unix_now());
    follow_activity(&app, &game, &id, &cancel);
    std::thread::spawn(move || {
        // Destroyed, not hidden: the webview's ~100 MB is freed while the game runs.
        if let Some(w) = app.get_webview_window("main").filter(|_| hide) {
            if let (Some(g), Ok(mut s)) = (save_geom(&w), app.state::<SharedState>().lock()) {
                s.window_geom = Some(g);
            }
            HIDDEN.store(true, Ordering::SeqCst);
            if w.destroy().is_err() {
                HIDDEN.store(false, Ordering::SeqCst);
            }
        }
        let journal = Journal::new(&journal_path);
        let mut on_found = |p: &ProcInfo| {
            if let Some(e) = tune.as_ref().and_then(|(t, _)| Engine::new(&WindowsOps, &journal).on_game_process(p.pid, t)) {
                log::warn!("{e}");
            }
            remember_exe(&app, &game.id, &p.exe);
        };
        let end = watch_game(&game, &SysProcesses, &std::time::Instant::now, &std::thread::sleep, &cancel, &mut on_found);
        // Re-checked: a second launch may have cancelled this watch right as it finished.
        // (Its changes stay: the launch that replaced it reverts everything when it ends.)
        if end == WatchEnd::Cancelled || cancel.load(Ordering::Relaxed) {
            return;
        }
        crate::clips::game_ended(&app);
        Engine::new(&WindowsOps, &journal).revert_all();
        // Cleared before the window comes back, so the new page reads "not running".
        if let Ok(mut s) = app.state::<SharedState>().lock() {
            if s.running.as_ref().is_some_and(|(_, c)| Arc::ptr_eq(c, &cancel)) {
                s.running = None;
            }
            // A game never seen running only counts as "last played", not as time.
            let secs = if end == WatchEnd::Exited { started.0.elapsed().as_secs() } else { 0 };
            let mut next = s.store.clone();
            next.record_play(&game.id, secs, started.1);
            match next.save(&store_path(&s.data_dir)) {
                Ok(()) => s.store = next,
                Err(e) => log::warn!("play time not saved: {e}"),
            }
        }
        // Before the window comes back, so its new page can already read what on_end recorded.
        app.state::<Presence>().send(discord::Msg::Idle);
        let end_name = format!("{end:?}");
        on_end(end);
        // Restore off: never show, unminimize or focus the window (game-ended still updates its page).
        if restore {
            show_main(&app);
        }
        let _ = app.emit("game-ended", GameEnded { id, end: end_name });
    });
    Ok(())
}

#[derive(Serialize)]
pub struct GameStatus {
    pub running: Option<String>,
    pub last_played: Option<String>,
}

#[tauri::command]
pub fn game_status(state: State<SharedState>) -> Result<GameStatus, String> {
    let s = lock(&state)?;
    Ok(GameStatus { running: s.running.as_ref().map(|(id, _)| id.clone()), last_played: s.last_played.clone() })
}

/// The game's install folder, only for known ids and existing folders.
pub fn folder_of(games: &[Game], id: &str) -> Result<PathBuf, String> {
    let dir = &find_game(games, id).ok_or("game not found")?.install_dir;
    if !dir.is_dir() {
        return Err(format!("game folder not found: {}", dir.display()));
    }
    Ok(dir.clone())
}

#[tauri::command]
pub fn open_folder(id: String, state: State<SharedState>) -> Result<(), String> {
    let dir = folder_of(&lock(&state)?.games, &id)?;
    std::process::Command::new("explorer.exe").arg(dir).spawn().map(drop).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn add_manual_game(exe_path: String, app: AppHandle, state: State<SharedState>) -> Result<Game, String> {
    if std::env::current_exe().is_ok_and(|me| in_own_folder(Path::new(&exe_path), &me)) {
        return Err("This is Sovereign Client itself".into());
    }
    let (game, games, scanning, r) = {
        let mut s = lock(&state)?;
        let existing = s.games.clone();
        let game = s.store.add_manual(Path::new(&exe_path), &existing).map_err(|e| e.to_string())?;
        if let Err(e) = s.store.save(&store_path(&s.data_dir)) {
            s.store.manual.pop(); // not persisted: don't keep it in memory either
            return Err(e.to_string());
        }
        s.games.push(game.clone());
        s.games.sort_by_key(|g| g.name.to_lowercase());
        (game, s.games.clone(), s.scanning, resolver(&s))
    };
    emit_library(&app, &games, scanning);
    let mut filled = [game.clone()];
    std::thread::spawn(move || {
        fetch_missing_art(&mut filled, &r);
        publish(&app, &filled, false);
    });
    Ok(game)
}

#[tauri::command]
pub fn set_art_override(
    id: String,
    hero: Option<String>,
    logo: Option<String>,
    app: AppHandle,
    state: State<SharedState>,
) -> Result<(), String> {
    let mut s = lock(&state)?;
    // Only known ids: the id becomes a cache path below.
    let gid = find_game(&s.games, &id).ok_or("game not found")?.id.clone();
    let new_hero = hero.is_some();
    let o = s.store.art_overrides.entry(gid.clone()).or_default();
    if hero.is_some() {
        o.hero = hero.map(PathBuf::from);
    }
    if logo.is_some() {
        o.logo = logo.map(PathBuf::from);
    }
    let art = o.clone();
    s.store.save(&store_path(&s.data_dir)).map_err(|e| e.to_string())?;
    let art_dir = s.data_dir.join("art");
    let Some(g) = s.games.iter_mut().find(|g| g.id == gid) else { return Ok(()) };
    if art.logo.is_some() {
        g.art.logo = art.logo;
    }
    if new_hero {
        // The old thumbnail and accent show the old hero: drop them and rebuild both off the lock.
        let _ = std::fs::remove_file(card_dir(&art_dir, g).join("card.jpg"));
        g.art.card = None;
        g.art.accent = None;
        g.art.hero = art.hero;
        let mut rebuilt = [g.clone()];
        std::thread::spawn(move || {
            fill_cards(&mut rebuilt, &art_dir);
            publish(&app, &rebuilt, false);
        });
    }
    Ok(())
}

#[tauri::command]
pub fn get_settings(state: State<SharedState>) -> Result<Settings, String> {
    Ok(Settings::from(&lock(&state)?.store))
}

#[tauri::command]
pub fn set_settings(settings: Settings, state: State<SharedState>, presence: State<Presence>) -> Result<(), String> {
    crate::clips::valid_keys(&settings.clips)?;
    let mut s = lock(&state)?;
    s.store = save_settings(&s.store, settings, &store_path(&s.data_dir)).map_err(|e| e.to_string())?;
    presence.send(discord::Msg::Enabled(s.store.discord_rpc));
    if let Err(e) = crate::autostart::set(s.store.start_with_windows) {
        log::warn!("autostart not updated: {e}");
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Profile {
    pub name: String,
    pub avatar: Option<String>,
    pub source: &'static str,
}

/// The last Steam account (name + avatar), else the Windows user name.
#[tauri::command]
pub fn get_profile() -> Profile {
    let steam = aurum_library::scan::steam::SteamScanner::detect().and_then(|s| aurum_library::steam_profile(&s.steam_root));
    match steam {
        Some(p) => Profile { name: p.name, avatar: p.avatar.map(|a| a.to_string_lossy().into_owned()), source: "steam" },
        None => Profile { name: std::env::var("USERNAME").unwrap_or_else(|_| "Player".into()), avatar: None, source: "windows" },
    }
}

/// Everything that adds speed without touching the picture or the user's apps (no freezing,
/// mouse left alone); used when the user has set no profile of their own.
fn max_profile(stored: Option<TuneProfile>) -> TuneProfile {
    TuneProfile {
        power_plan: true,
        priority: Priority::High,
        gpu_high: true,
        windowed_opt: true,
        max_refresh: true,
        game_dvr_off: true,
        wifi_power_off: true,
        last_exe: stored.and_then(|p| p.last_exe),
        ..TuneProfile::default()
    }
}

/// True for the launcher's own exe and anything beside it (the uninstaller).
fn in_own_folder(exe: &Path, me: &Path) -> bool {
    let low = |p: &Path| p.to_string_lossy().to_lowercase();
    exe.parent().zip(me.parent()).is_some_and(|(a, b)| low(a) == low(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use aurum_library::GameId;
    #[test]
    fn ping_hosts_are_checked() {
        assert!(valid_host("1.1.1.1") && valid_host("eu.riot.net") && valid_host("::1"));
        assert!(!valid_host("") && !valid_host("a b") && !valid_host("x;calc") && !valid_host(&"a".repeat(254)));
    }

    #[test]
    fn max_profile_keeps_the_known_exe_and_leaves_apps_and_mouse_alone() {
        let p = max_profile(Some(TuneProfile { last_exe: Some("C:/j/javaw.exe".into()), ..TuneProfile::default() }));
        assert!(p.is_active() && p.gpu_high && p.priority == Priority::High);
        assert!(!p.ram_saver && !p.mouse_accel_off && p.last_exe.is_some());
    }

    #[test]
    fn own_exe_and_uninstaller_are_refused() {
        let me = Path::new(r"C:\Apps\Doki Launcher\Doki Launcher.exe");
        assert!(in_own_folder(Path::new(r"c:\apps\doki launcher\Uninstall Doki Launcher.exe"), me));
        assert!(!in_own_folder(Path::new(r"C:\Games\Roblox.exe"), me));
    }

    #[test]
    fn find_game_by_id_returns_none_for_unknown() {
        assert!(find_game(&[], "steam:1").is_none());
    }
    #[test]
    fn settings_roundtrip_through_store() {
        let mut store = aurum_library::LibraryStore::default();
        assert_eq!(Settings::from(&store).theme, "imperial");
        let s = Settings { sgdb_api_key: Some("k".into()), hide_on_launch: false, restore_on_exit: true, theme: "sakura".into(), auto_update: false, discord_rpc: false, start_with_windows: false, close_to_tray: true, clips: Default::default() };
        apply_settings(&mut store, s);
        let back = Settings::from(&store);
        assert_eq!(back.sgdb_api_key.as_deref(), Some("k"));
        assert!(!back.hide_on_launch && back.restore_on_exit);
        assert_eq!(back.theme, "sakura");
        assert!(!back.auto_update);
    }

    #[test]
    fn settings_from_an_older_ui_keep_auto_update_on() {
        let s: Settings = serde_json::from_str(r#"{"sgdb_api_key":null,"hide_on_launch":true,"restore_on_exit":true}"#).unwrap();
        assert!(s.auto_update);
        assert!(Settings::from(&aurum_library::LibraryStore::default()).auto_update);
    }

    #[test]
    fn failed_settings_save_leaves_store_untouched() {
        let d = tempfile_dir("doki-settings-fail");
        let blocker = d.join("file");
        std::fs::write(&blocker, b"x").unwrap();
        let mut store = aurum_library::LibraryStore::default();
        store.hide_on_launch = true;
        let new = Settings { sgdb_api_key: Some("k".into()), hide_on_launch: false, restore_on_exit: false, theme: "sunset".into(), auto_update: true, discord_rpc: true, start_with_windows: false, close_to_tray: false, clips: Default::default() };
        // The save path's parent is a file, so saving fails.
        assert!(save_settings(&store, new, &blocker.join("library.json")).is_err());
        assert!(store.hide_on_launch && store.sgdb_api_key.is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    fn game(hero: Option<&str>, logo: Option<&str>) -> Game {
        use aurum_library::{Art, LaunchTarget, Source};
        Game {
            id: GameId("steam:1".into()),
            name: "g".into(),
            source: Source::Steam,
            install_dir: PathBuf::new(),
            launch: LaunchTarget::Uri { uri: "x".into() },
            art: Art { hero: hero.map(PathBuf::from), logo: logo.map(PathBuf::from), ..Default::default() },
        }
    }

    #[test]
    fn merge_filled_art_keeps_live_art_and_fills_missing() {
        let mut live = [game(Some("override"), None), game(None, None)];
        live[1].id = GameId("steam:2".into());
        let mut fetched = [game(Some("fetched"), Some("logo")), game(Some("fetched2"), None)];
        fetched[1].id = GameId("steam:2".into());
        fetched[1].art.card = Some(PathBuf::from("card.jpg"));
        fetched[1].art.accent = Some("#aa3322".into());
        merge_filled_art(&mut live, &fetched);
        assert_eq!(live[0].art.hero, Some(PathBuf::from("override")));
        assert_eq!(live[0].art.logo, Some(PathBuf::from("logo")));
        assert_eq!(live[1].art.hero, Some(PathBuf::from("fetched2")));
        assert_eq!(live[1].art.card, Some(PathBuf::from("card.jpg")));
        assert_eq!(live[1].art.accent.as_deref(), Some("#aa3322"));
    }

    #[test]
    fn merge_skips_card_and_accent_of_a_replaced_hero() {
        // A scan that started before a hero override must not bring back the old hero's thumbnail or color.
        let mut live = [game(Some("override"), None)];
        let mut fetched = game(Some("old_hero"), None);
        fetched.art.card = Some(PathBuf::from("old_card.jpg"));
        fetched.art.accent = Some("#aa3322".into());
        merge_filled_art(&mut live, &[fetched]);
        assert_eq!(live[0].art.card, None);
        assert_eq!(live[0].art.accent, None);
    }

    #[test]
    fn fill_from_cache_sets_accent_from_cached_card() {
        let d = tempfile_dir("doki-accent-cache");
        let hero = d.join("hero.png");
        red_png(&hero);
        let r = ArtResolver::new(d.join("art"), None);
        let mut g = game(Some(hero.to_str().unwrap()), None);
        aurum_library::make_card_thumbnail(&hero, &card_dir(&r.cache_dir, &g)).unwrap();
        fill_from_cache(std::slice::from_mut(&mut g), &r);
        assert!(g.art.card.is_some());
        assert!(g.art.accent.is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    fn tempfile_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Writes a 1x1 red PNG (this crate has no image encoder of its own).
    fn red_png(path: &Path) {
        const PNG: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00,
            0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00,
            0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18,
            0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        std::fs::write(path, PNG).unwrap();
    }

    #[test]
    fn clamp_keeps_window_on_a_monitor() {
        let mons = [((0, 0), (1920, 1080)), ((1920, 0), (2560, 1440))];
        // On the second monitor: kept.
        assert_eq!(clamp_to_monitor((2000, 100), (1280, 800), &mons), (2000, 100));
        // Hanging off the right edge of the first one: pulled back inside it.
        assert_eq!(clamp_to_monitor((1000, 500), (1280, 800), &mons[..1]), (640, 280));
        // Monitor gone: moved onto the first monitor.
        assert_eq!(clamp_to_monitor((5000, 3000), (1280, 800), &mons), (640, 280));
        // Larger than the monitor: top-left corner stays visible.
        assert_eq!(clamp_to_monitor((-50, -50), (3000, 2000), &mons[..1]), (0, 0));
        assert_eq!(clamp_to_monitor((7, 8), (10, 10), &[]), (7, 8));
        // Absurd saved size is shrunk to the work area.
        assert_eq!(clamp_size((0, 0), (9000, 500), &mons), (1920, 500));
        assert_eq!(clamp_size((2000, 0), (3000, 1000), &mons), (2560, 1000));
        assert_eq!(clamp_size((0, 0), (800, 600), &mons), (800, 600));
    }

    #[test]
    fn folder_of_rejects_unknown_id() {
        assert_eq!(folder_of(&[game(None, None)], "steam:2"), Err("game not found".to_string()));
    }

    #[test]
    fn folder_of_rejects_missing_dir() {
        let mut g = game(None, None);
        g.install_dir = std::env::temp_dir().join("doki-yok-boyle-klasor");
        assert!(folder_of(&[g], "steam:1").is_err());
    }

    #[test]
    fn folder_of_returns_existing_install_dir() {
        let mut g = game(None, None);
        g.install_dir = std::env::temp_dir();
        assert_eq!(folder_of(&[g], "steam:1"), Ok(std::env::temp_dir()));
    }
}
