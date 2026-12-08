//! A Minecraft server for a profile, run on this PC (free: no hosting). One at a time. Friends join
//! through the player's playit.gg tunnel, whose address stays the same.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aurum_minecraft::server::{accept_eula, eula_accepted, place_icon, prepare, read_settings, server_dir, server_mods, use_world, write_settings, Settings};
use aurum_minecraft::{JavaFinder, Loader, LoaderMeta};
use aurum_minecraft::modrinth::Modrinth;
use aurum_minecraft::servers;
use aurum_minecraft::Mojang;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::minecraft::{total_memory_mb, McState};

const LOG_LINES: usize = 500;

#[derive(Default)]
pub struct McServer(Arc<Mutex<Shared>>);

#[derive(Default)]
struct Shared {
    /// the profile whose server is (or was last) running
    id: Option<String>,
    running: bool,
    starting: bool,
    stdin: Option<ChildStdin>,
    pid: Option<u32>,
    address: Option<String>,
    /// why there is no address (shown in its place)
    address_error: Option<String>,
    log: VecDeque<String>,
    /// playitd, running for as long as the server does
    playit: Option<Child>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct ServerView {
    pub running: bool,
    pub starting: bool,
    pub address: Option<String>,
    pub address_error: Option<String>,
    pub log: Vec<String>,
    pub eula: bool,
    /// another profile's server is running
    pub busy: bool,
    pub settings: Settings,
    /// a playit.gg account is linked
    pub playit: bool,
    /// this PC's memory, for the RAM slider
    pub total_mb: u64,
    /// Simple Voice Chat is on
    pub voice: bool,
    /// an anti-censorship tool that rewrites packets (zapret, GoodbyeDPI) runs while the server
    /// does: it garbles playit's connections, so nobody else can join
    pub dpi_tool: Option<&'static str>,
}

fn dpi_tool_in<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<&'static str> {
    let mut found = None;
    for n in names {
        let n = n.to_lowercase();
        if n == "winws.exe" || n == "winws2.exe" {
            return Some("zapret");
        }
        if n.starts_with("goodbyedpi") {
            found = Some("GoodbyeDPI");
        }
    }
    found
}

/// Looked up at most every 5 s: the panel asks every second.
fn dpi_tool() -> Option<&'static str> {
    use std::sync::OnceLock;
    use std::time::Instant;
    static LAST: OnceLock<Mutex<Option<(Instant, Option<&'static str>)>>> = OnceLock::new();
    let mut last = LAST.get_or_init(Default::default).lock().ok()?;
    if let Some((at, tool)) = *last {
        if at.elapsed() < Duration::from_secs(5) {
            return tool;
        }
    }
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let tool = dpi_tool_in(sys.processes().values().filter_map(|p| p.name().to_str()));
    *last = Some((Instant::now(), tool));
    tool
}

fn push(sh: &Arc<Mutex<Shared>>, line: String) {
    if let Ok(mut s) = sh.lock() {
        if s.log.len() >= LOG_LINES {
            s.log.pop_front();
        }
        s.log.push_back(line);
    }
}

fn read_lines(sh: Arc<Mutex<Shared>>, r: impl Read + Send + 'static) {
    std::thread::spawn(move || {
        for line in BufReader::new(r).lines().map_while(Result::ok) {
            push(&sh, line);
        }
    });
}

#[tauri::command]
pub fn mc_server_status(id: String, app: AppHandle) -> Result<ServerView, String> {
    let dir = dir_of(&app, &id);
    let s = app.state::<McServer>();
    let s = s.0.lock().map_err(|e| e.to_string())?;
    let mine = s.id.as_deref() == Some(id.as_str());
    let running = mine && s.running;
    drop(s);
    let dpi_tool = if running { dpi_tool() } else { None };
    let s = app.state::<McServer>();
    let s = s.0.lock().map_err(|e| e.to_string())?;
    Ok(ServerView {
        running: mine && s.running,
        starting: mine && s.starting,
        address: if mine && s.running { s.address.clone() } else { None },
        address_error: if mine && s.running { s.address_error.clone() } else { None },
        log: if mine { s.log.iter().cloned().collect() } else { vec![] },
        eula: eula_accepted(&dir),
        busy: !mine && (s.running || s.starting),
        settings: read_settings(&dir),
        total_mb: total_memory_mb(),
        playit: crate::playit::secret(&app).is_some(),
        voice: servers::voice_on(&dir),
        dpi_tool,
    })
}

#[tauri::command]
/// `world`: a single-player world folder to play (copied into the server once), else `settings.level`.
/// `ram_mb`: the most memory the server may use; None = automatic. `voice`: Simple Voice Chat.
pub async fn mc_server_start(
    id: String,
    accept: bool,
    settings: Settings,
    world: Option<String>,
    ram_mb: Option<u64>,
    voice: bool,
    app: AppHandle,
) -> Result<(), String> {
    let sh = app.state::<McServer>().0.clone();
    {
        let mut s = sh.lock().map_err(|e| e.to_string())?;
        if s.running || s.starting {
            return Err("A server is already running".into());
        }
        *s = Shared { id: Some(id.clone()), starting: true, ..Shared::default() };
    }
    let result = tauri::async_runtime::spawn_blocking({
        let (app, sh, id) = (app.clone(), sh.clone(), id.clone());
        move || start(&app, &sh, &id, accept, settings, world, ram_mb, voice)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    if let Ok(mut s) = sh.lock() {
        s.starting = false;
        if let Err(e) = &result {
            s.log.push_back(e.clone());
        }
    }
    result
}

#[allow(clippy::too_many_arguments)] // the start request's own fields
fn start(
    app: &AppHandle,
    sh: &Arc<Mutex<Shared>>,
    id: &str,
    accept: bool,
    mut settings: Settings,
    world: Option<String>,
    ram_mb: Option<u64>,
    voice: bool,
) -> Result<(), String> {
    let mc = app.state::<McState>();
    let standalone = servers::get(&mc.paths.root, id);
    let dir = dir_of(app, id);
    if crate::playit::secret(app).is_none() {
        return Err("Link playit.gg first".into());
    }
    if !eula_accepted(&dir) {
        if !accept {
            return Err("Accept the Minecraft EULA to start a server".into());
        }
        accept_eula(&dir).map_err(|e| e.to_string())?;
    }
    if let Some(w) = world {
        if standalone.is_some() {
            return Err("Invalid world name".into());
        }
        settings.level = use_world(&mc.paths.instance(id), &w).map_err(|e| e.to_string())?;
    }
    write_settings(&dir, &settings).map_err(|e| e.to_string())?;
    place_icon(&dir).map_err(|e| e.to_string())?;
    let java = JavaFinder::default_windows()
        .find()
        .ok_or("Java not found. Open this version once in the official launcher, then try again.")?;
    let args = match &standalone {
        Some(meta) => {
            push(sh, format!("Preparing the server for Minecraft {}…", meta.mc));
            servers::login_plugin(&dir, meta, settings.cracked, &Modrinth::new()).map_err(|e| e.to_string())?;
            servers::prepare_server(&dir, meta, &LoaderMeta::new(), &Mojang::new(), servers::PAPER_API, &java).map_err(|e| e.to_string())?
        }
        None => profile_args(&mc, sh, id, settings.cracked, &java)?,
    };
    // Simple Voice Chat: its mod or plugin, and a UDP tunnel players' voice reaches it through.
    let (version, loader, paper) = match &standalone {
        Some(m) => (m.mc.clone(), m.kind.loader(), m.kind == servers::ServerKind::Paper),
        None => {
            let p = mc.profile(id)?;
            // A vanilla profile's server runs on Fabric.
            (p.mc_version, if p.loader == Loader::Vanilla { Loader::Fabric } else { p.loader }, false)
        }
    };
    servers::voice_chat(&dir, paper, loader, &version, voice, &Modrinth::new()).map_err(|e| e.to_string())?;
    if voice {
        let key = crate::playit::secret(app).unwrap_or_default();
        match crate::playit::address(&key, &crate::playit::VOICE, &[]) {
            Ok(host) => {
                servers::set_voice_host(&dir, paper, &host).map_err(|e| e.to_string())?;
                push(sh, format!("Voice chat: {host}"));
            }
            Err(e) => push(sh, format!("Voice chat: {e}")),
        }
    }
    launch(app, sh, id, &dir, &java, &args, ram_mb)
}

/// A profile's server: the profile's Minecraft and loader, its mods that run on a server.
fn profile_args(mc: &McState, sh: &Arc<Mutex<Shared>>, id: &str, cracked: bool, java: &std::path::Path) -> Result<Vec<String>, String> {
    let p = mc.profile(id)?;
    let instance = mc.paths.instance(id);
    let meta = LoaderMeta::new();
    push(sh, format!("Preparing the server for Minecraft {}…", p.mc_version));
    if matches!(p.loader, Loader::Forge | Loader::NeoForge) {
        let args = meta
            .install_server(p.loader, &p.mc_version, p.loader_version.as_deref(), java, &server_dir(&instance))
            .map_err(|e| e.to_string())?;
        server_mods(&instance, &p.mc_version, p.loader, &Modrinth::new(), cracked).map_err(|e| e.to_string())?;
        return Ok(args);
    }
    let loader = if p.loader == Loader::Fabric { p.loader_version.clone() } else { None };
    let loader = match loader {
        Some(v) => v,
        None => meta
            .loader_versions(Loader::Fabric, &p.mc_version)
            .map_err(|e| e.to_string())?
            .into_iter()
            .next()
            .ok_or("No Fabric version for this Minecraft version")?,
    };
    let jar = prepare(&instance, &p.mc_version, &loader, &meta.fabric_base, &Modrinth::new(), cracked).map_err(|e| e.to_string())?;
    Ok(vec!["-jar".into(), jar.to_string_lossy().into_owned()])
}

/// Runs the server (`args` after the memory flags) in `dir` with playitd beside it.
fn launch(
    app: &AppHandle,
    sh: &Arc<Mutex<Shared>>,
    id: &str,
    dir: &std::path::Path,
    java: &std::path::Path,
    args: &[String],
    ram_mb: Option<u64>,
) -> Result<(), String> {
    // A quarter of the PC's memory, between 2 and 6 GB: the game itself may run beside it.
    let ram = server_ram(ram_mb, total_memory_mb());
    let mut cmd = Command::new(java);
    // The same G1 settings as the game: shorter GC pauses, fewer lag spikes.
    cmd.args(aurum_minecraft::official::DEFAULT_JVM.split_whitespace())
        .args([format!("-Xmx{ram}M"), format!("-Xms{}M", ram / 2)])
        .args(args)
        .arg("nogui")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| format!("Server could not start: {e}"))?;
    read_lines(sh.clone(), child.stdout.take().ok_or("no output")?);
    read_lines(sh.clone(), child.stderr.take().ok_or("no output")?);
    {
        let mut s = sh.lock().map_err(|e| e.to_string())?;
        s.stdin = child.stdin.take();
        s.pid = Some(child.id());
        s.running = true;
    }
    log::info!("minecraft server started for {id}");
    // The tunnel: playitd runs beside the server; the address comes from playit's API.
    match crate::playit::start_daemon(app) {
        Ok(d) => {
            sh.lock().map_err(|e| e.to_string())?.playit = Some(d);
            let (sh, key) = (sh.clone(), crate::playit::secret(app).unwrap_or_default());
            std::thread::spawn(move || match crate::playit::address(&key, &crate::playit::GAME, &[]) {
                Ok(a) => {
                    if let Ok(mut s) = sh.lock() {
                        s.address = s.running.then_some(a);
                    }
                }
                Err(e) => {
                    if let Ok(mut s) = sh.lock() {
                        s.address_error = Some(e.clone());
                    }
                    push(&sh, e);
                }
            });
        }
        Err(e) => push(sh, e),
    }
    let sh = sh.clone();
    std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code());
        if let Ok(mut s) = sh.lock() {
            s.running = false;
            s.stdin = None;
            s.pid = None;
            s.address = None;
            if let Some(mut d) = s.playit.take() {
                let _ = d.kill();
            }
            s.log.push_back(format!("Server stopped{}", code.map(|c| format!(" (code {c})")).unwrap_or_default()));
        }
    });
    Ok(())
}

/// Where a server lives: its own folder, or the profile's `server` folder.
fn dir_of(app: &AppHandle, id: &str) -> std::path::PathBuf {
    let mc = app.state::<McState>();
    if servers::valid_id(id) {
        servers::dir(&mc.paths.root, id)
    } else {
        server_dir(&mc.paths.instance(id))
    }
}

/// The server's memory: the user's choice, kept between 1 GB and all but 2 GB of the PC; else a
/// quarter of the PC, 2 to 6 GB (the game itself may run beside it).
pub fn server_ram(chosen: Option<u64>, total: u64) -> u64 {
    match chosen {
        Some(mb) => mb.clamp(1024, total.saturating_sub(2048).max(1024)),
        None => (total / 4).clamp(2048, 6144),
    }
}

/// Replaces the server's public address with a new one; a running server switches to it.
#[tauri::command]
pub async fn mc_server_new_address(id: String, app: AppHandle) -> Result<String, String> {
    let key = crate::playit::secret(&app).ok_or("Link playit.gg first")?;
    let sh = app.state::<McServer>().0.clone();
    let address = tauri::async_runtime::spawn_blocking(move || crate::playit::new_address(&key))
        .await
        .map_err(|e| e.to_string())??;
    if let Ok(mut s) = sh.lock() {
        if s.id.as_deref() == Some(id.as_str()) && s.running {
            s.address = Some(address.clone());
            s.address_error = None;
        }
    }
    Ok(address)
}

#[tauri::command]
pub fn mc_server_command(id: String, line: String, app: AppHandle) -> Result<(), String> {
    let line = line.trim();
    if line.is_empty() || line.len() > 256 || line.contains(['\n', '\r']) {
        return Err("Invalid command".into());
    }
    let s = app.state::<McServer>();
    let mut s = s.0.lock().map_err(|e| e.to_string())?;
    if s.id.as_deref() != Some(id.as_str()) || !s.running {
        return Err("The server is not running".into());
    }
    s.log.push_back(format!("> {line}"));
    let w = s.stdin.as_mut().ok_or("The server is not running")?;
    writeln!(w, "{line}").and_then(|_| w.flush()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn mc_server_stop(id: String, app: AppHandle) -> Result<(), String> {
    let sh = app.state::<McServer>().0.clone();
    let pid = {
        let mut s = sh.lock().map_err(|e| e.to_string())?;
        if s.id.as_deref() != Some(id.as_str()) || !s.running {
            return Ok(());
        }
        if let Some(w) = s.stdin.as_mut() {
            let _ = writeln!(w, "stop").and_then(|_| w.flush());
        }
        s.pid
    };
    // "stop" saves the world; a server that hangs is ended after a minute.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        let still = sh.lock().is_ok_and(|s| s.running && s.pid == pid);
        if let (true, Some(pid)) = (still, pid) {
            log::warn!("minecraft server did not stop, ending it");
            let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).status();
        }
    });
    Ok(())
}

/// When the app quits: ask the server to save and stop (it finishes on its own); end the tunnel.
pub fn stop_on_exit(app: &AppHandle) {
    if let Ok(mut s) = app.state::<McServer>().0.lock() {
        if let (true, Some(w)) = (s.running, s.stdin.as_mut()) {
            let _ = writeln!(w, "stop").and_then(|_| w.flush());
        }
        if let Some(mut d) = s.playit.take() {
            let _ = d.kill();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::server_ram;

    #[test]
    fn packet_rewriting_tools_are_noticed() {
        assert_eq!(super::dpi_tool_in(["explorer.exe", "winws2.exe"]), Some("zapret"));
        assert_eq!(super::dpi_tool_in(["GoodbyeDPI.exe"]), Some("GoodbyeDPI"));
        assert_eq!(super::dpi_tool_in(["java.exe", "playitd.exe"]), None);
    }

    #[test]
    fn ram_choice_is_kept_within_the_pc() {
        assert_eq!(server_ram(None, 16384), 4096);
        assert_eq!(server_ram(None, 4096), 2048);
        assert_eq!(server_ram(Some(8192), 16384), 8192);
        assert_eq!(server_ram(Some(15000), 16384), 14336); // 2 GB stays free
        assert_eq!(server_ram(Some(100), 16384), 1024);
        assert_eq!(server_ram(Some(4096), 2048), 1024); // a tiny PC still gets the minimum
    }
}

// ---------- servers of their own ----------

fn now_secs() -> (i64, u128) {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (d.as_secs() as i64, d.as_millis())
}

fn standalone(app: &AppHandle, id: &str) -> Result<(std::path::PathBuf, servers::ServerMeta), String> {
    let root = app.state::<McState>().paths.root.clone();
    let meta = servers::get(&root, id).ok_or("Server not found")?;
    Ok((servers::dir(&root, id), meta))
}

fn is_running(app: &AppHandle, id: &str) -> bool {
    app.state::<McServer>().0.lock().is_ok_and(|s| s.id.as_deref() == Some(id) && (s.running || s.starting))
}

#[tauri::command]
pub fn mc_servers(app: AppHandle) -> Vec<servers::ServerMeta> {
    servers::list(&app.state::<McState>().paths.root)
}

/// Minecraft releases a server can be made for (Fabric and Paper may still lack the newest).
#[tauri::command]
pub async fn mc_server_versions() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(|| Mojang::new().release_versions("1.16.5", "99").map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn mc_server_create(name: String, mc: String, kind: servers::ServerKind, app: AppHandle) -> Result<servers::ServerMeta, String> {
    let (now, seed) = now_secs();
    servers::create(&app.state::<McState>().paths.root, &name, &mc, kind, now, seed).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn mc_server_delete(id: String, app: AppHandle) -> Result<(), String> {
    if is_running(&app, &id) {
        return Err("Stop the server first".into());
    }
    servers::remove(&app.state::<McState>().paths.root, &id, now_secs().0).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn mc_server_content(id: String, content: servers::Content, app: AppHandle) -> Result<Vec<String>, String> {
    let (dir, _) = standalone(&app, &id)?;
    Ok(servers::list_content(&dir, content))
}

#[tauri::command]
pub async fn mc_server_search(
    id: String,
    content: servers::Content,
    query: String,
    offset: u32,
    app: AppHandle,
) -> Result<Vec<aurum_minecraft::modrinth::ModHit>, String> {
    let (_, meta) = standalone(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        Modrinth::new().search(&query, &meta.mc, meta.kind.loader(), content.project_type(), offset).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mc_server_add(id: String, content: servers::Content, project_id: String, app: AppHandle) -> Result<Vec<String>, String> {
    let (dir, meta) = standalone(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        servers::add_from_modrinth(&dir, &meta, content, &project_id, &Modrinth::new()).map_err(|e| e.to_string())?;
        Ok(servers::list_content(&dir, content))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn mc_server_add_file(id: String, content: servers::Content, path: String, app: AppHandle) -> Result<Vec<String>, String> {
    let (dir, meta) = standalone(&app, &id)?;
    servers::add_file(&dir, &meta, content, std::path::Path::new(&path)).map_err(|e| e.to_string())?;
    Ok(servers::list_content(&dir, content))
}

#[tauri::command]
pub fn mc_server_remove_content(id: String, content: servers::Content, name: String, app: AppHandle) -> Result<Vec<String>, String> {
    let (dir, _) = standalone(&app, &id)?;
    servers::remove_content(&dir, content, &name).map_err(|e| e.to_string())?;
    Ok(servers::list_content(&dir, content))
}

/// Opens the server's folder in Explorer (for configs and files the app doesn't manage).
#[tauri::command]
pub fn mc_server_open_folder(id: String, app: AppHandle) -> Result<(), String> {
    let dir = dir_of(&app, &id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Command::new("explorer.exe").arg(dir).spawn().map(drop).map_err(|e| e.to_string())
}
