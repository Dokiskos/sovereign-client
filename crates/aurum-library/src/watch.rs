use crate::model::{Game, LaunchTarget, Source};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const POLL: Duration = Duration::from_secs(2);
pub const START_TIMEOUT: Duration = Duration::from_secs(180);
/// How long the game must stay gone before it counts as closed.
pub fn exit_grace(source: Source) -> Duration {
    // EA titles often restart through the EA app (anti-cheat, updates) with longer gaps.
    Duration::from_secs(if source == Source::Ea { 30 } else { 5 })
}

#[derive(Clone, Debug)]
pub struct ProcInfo {
    pub pid: u32,
    pub exe: PathBuf,
    /// Owns at least one visible top-level window (minimized counts).
    pub has_window: bool,
}

pub trait ProcessList {
    fn processes(&self) -> Vec<ProcInfo>;
}

pub struct SysProcesses;

impl ProcessList for SysProcesses {
    fn processes(&self) -> Vec<ProcInfo> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
        let mut sys = System::new();
        // Exe info only (no CPU/memory): keeps each 2 s poll cheap.
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
        let windowed = visible_window_pids();
        sys.processes()
            .iter()
            .filter_map(|(pid, p)| {
                Some(ProcInfo { pid: pid.as_u32(), exe: p.exe()?.to_path_buf(), has_window: windowed.contains(&pid.as_u32()) })
            })
            .collect()
    }
}

/// Pids owning a visible top-level window, from one EnumWindows pass.
fn visible_window_pids() -> std::collections::HashSet<u32> {
    use std::collections::HashSet;
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};

    unsafe extern "system" fn add(hwnd: HWND, set: LPARAM) -> BOOL {
        // SAFETY: `set` is the &mut HashSet passed to EnumWindows below, alive for the whole call.
        unsafe {
            if IsWindowVisible(hwnd) != 0 {
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, &mut pid);
                (*(set as *mut HashSet<u32>)).insert(pid);
            }
        }
        1
    }
    let mut set = HashSet::new();
    // SAFETY: EnumWindows calls `add` synchronously; `set` outlives it.
    unsafe { EnumWindows(Some(add), &mut set as *mut HashSet<u32> as LPARAM) };
    set
}

fn lower(p: &Path) -> PathBuf {
    PathBuf::from(p.to_string_lossy().to_lowercase())
}

// Name suffixes: a substring like "crash" would reject Crashlands or CrashBandicoot.
const HELPERS: [&str; 10] = [
    "crashhandler",
    "crashhandler64",
    "unitycrashhandler32",
    "unitycrashhandler64",
    "crashpad_handler",
    "crashreporter",
    "crashreportclient",
    "bugreporter",
    "updater",
    "update",
];

/// The game itself, not a windowless leftover (Roblox keeps its player running) or a helper.
pub fn is_game(p: &ProcInfo, game: &Game) -> bool {
    let name = p.exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let stem = name.strip_suffix(".exe").unwrap_or(&name);
    let helper = HELPERS.iter().any(|h| stem.ends_with(h));
    p.has_window && !helper && matches_game(&p.exe, game)
}

/// True when `exe` lives under the game's install dir (or the launch exe's folder), case-insensitively.
pub fn matches_game(exe: &Path, game: &Game) -> bool {
    let exe_l = lower(exe);
    if game.source == Source::Minecraft {
        // shortcut: any javaw/Minecraft(.Windows) process counts; upgrade if false positives matter.
        let name = exe_l.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if ["javaw.exe", "minecraft.windows.exe", "minecraft.exe"].contains(&name) {
            return true;
        }
    }
    let mut roots = vec![game.install_dir.clone()];
    if let LaunchTarget::Exe { path, .. } = &game.launch {
        // A store client's folder (Battle.net) is not the game: the client keeps running after it.
        let client = path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Battle.net Launcher.exe"));
        if game.source != Source::Battlenet && !client {
            roots.extend(path.parent().map(Path::to_path_buf));
        }
    }
    // No parent = empty path or a drive root (D:\): either would match every process on the drive.
    roots.iter().filter(|r| r.parent().is_some()).any(|r| exe_l.starts_with(lower(r)))
}

#[derive(Debug, PartialEq, Eq)]
pub enum WatchEnd {
    Exited,
    NeverStarted,
    Cancelled,
}

pub fn watch_game(
    game: &Game,
    procs: &dyn ProcessList,
    clock: &dyn Fn() -> Instant,
    sleep: &dyn Fn(Duration),
    cancel: &AtomicBool,
    on_found: &mut dyn FnMut(&ProcInfo),
) -> WatchEnd {
    let start = clock();
    let grace = exit_grace(game.source);
    let mut last_seen: Option<Instant> = None;
    let is_java = |p: &ProcInfo| p.exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case("javaw.exe"));
    let mut java_seen = false;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return WatchEnd::Cancelled;
        }
        let now = clock();
        let list = procs.processes();
        if let Some(p) = list.iter().find(|p| is_game(p, game)) {
            if last_seen.is_none() {
                on_found(p); // once: the first sighting (CPU priority, remembering the exe)
                java_seen = is_java(p);
            }
            last_seen = Some(now);
        }
        // Minecraft's launcher shows up first; the game itself is the javaw that starts later.
        if game.source == Source::Minecraft && !java_seen {
            if let Some(j) = list.iter().find(|p| is_java(p) && is_game(p, game)) {
                on_found(j);
                java_seen = true;
            }
        }
        match last_seen {
            Some(t) if now - t >= grace => return WatchEnd::Exited,
            None if now - start >= START_TIMEOUT => return WatchEnd::NeverStarted,
            _ => {}
        }
        sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Art, GameId};
    use std::cell::{Cell, RefCell};

    fn game(source: Source, dir: &str, launch: LaunchTarget) -> Game {
        Game { id: GameId::new(source, "x"), name: "x".into(), source, install_dir: dir.into(), launch, art: Art::default() }
    }
    fn steam(dir: &str) -> Game {
        game(Source::Steam, dir, LaunchTarget::Uri { uri: "steam://run/1".into() })
    }

    fn proc(exe: &str, has_window: bool) -> ProcInfo {
        ProcInfo { pid: 7, exe: exe.into(), has_window }
    }

    /// Scripted process list: the nth call returns the nth entry (last one repeats).
    struct Script(RefCell<Vec<Vec<ProcInfo>>>);
    impl ProcessList for Script {
        fn processes(&self) -> Vec<ProcInfo> {
            let mut v = self.0.borrow_mut();
            if v.len() > 1 { v.remove(0) } else { v[0].clone() }
        }
    }

    /// Runs watch_game with a fake clock that advances by the slept duration.
    fn run_on(g: &Game, script: Vec<Vec<ProcInfo>>, cancel: &AtomicBool) -> (WatchEnd, Duration) {
        let t0 = Instant::now();
        let now = Cell::new(t0);
        let end = watch_game(g, &Script(RefCell::new(script)), &|| now.get(), &|d| now.set(now.get() + d), cancel, &mut |_| {});
        (end, now.get() - t0)
    }

    fn run(script: Vec<bool>, cancel: &AtomicBool) -> (WatchEnd, Duration) {
        let s = script.into_iter().map(|r| if r { vec![proc(r"C:\Games\Foo\foo.exe", true)] } else { vec![] }).collect();
        run_on(&steam(r"C:\Games\Foo"), s, cancel)
    }

    #[test]
    fn exits_after_game_closes() {
        let (end, _) = run(vec![false, true, true, false], &AtomicBool::new(false));
        assert_eq!(end, WatchEnd::Exited);
    }

    #[test]
    fn restores_when_game_never_starts() {
        let (end, elapsed) = run(vec![false], &AtomicBool::new(false));
        assert_eq!(end, WatchEnd::NeverStarted);
        assert!(elapsed >= START_TIMEOUT && elapsed < START_TIMEOUT + POLL * 2);
    }

    #[test]
    fn brief_gap_is_not_exit() {
        // one missed poll (2 s) < exit grace (5 s), then the game is back
        let mut s = vec![true, false, true, true];
        s.extend(vec![false; 10]);
        let (end, elapsed) = run(s, &AtomicBool::new(false));
        assert_eq!(end, WatchEnd::Exited);
        assert!(elapsed > POLL * 4, "must not exit during the gap");
    }

    #[test]
    fn new_watch_cancels_previous() {
        let (end, _) = run(vec![true], &AtomicBool::new(true));
        assert_eq!(end, WatchEnd::Cancelled);
    }

    #[test]
    fn matches_case_insensitive_under_install_dir() {
        let g = steam(r"C:\Games\Foo");
        assert!(matches_game(Path::new(r"c:\games\FOO\bin\Foo.exe"), &g));
        assert!(!matches_game(Path::new(r"C:\Games\Foobar\x.exe"), &g));
        assert!(!matches_game(Path::new(r"C:\Other\x.exe"), &g));
        let e = game(Source::Manual, r"C:\Games\Foo", LaunchTarget::Exe { path: r"D:\Elsewhere\Foo.exe".into(), args: vec![] });
        assert!(matches_game(Path::new(r"d:\elsewhere\helper.exe"), &e));
    }

    #[test]
    fn minecraft_matches_javaw() {
        let g = game(Source::Minecraft, r"C:\Users\u\AppData\Roaming\.minecraft", LaunchTarget::Uri { uri: "x".into() });
        assert!(matches_game(Path::new(r"C:\Program Files\Runtime\bin\JavaW.exe"), &g));
        assert!(matches_game(Path::new(r"C:\X\Minecraft.Windows.exe"), &g));
        assert!(!matches_game(Path::new(r"C:\X\notepad.exe"), &steam(r"C:\Games\Foo")));
    }

    #[test]
    #[ignore = "measures the real process list"]
    fn real_poll_time() {
        let t = Instant::now();
        let n = SysProcesses.processes().len();
        println!("processes: {n} in {:?}", t.elapsed());
        for _ in 0..3 {
            let t = Instant::now();
            let w = SysProcesses.processes().iter().filter(|p| p.has_window).count();
            println!("next call: {:?} ({w} with a visible window)", t.elapsed());
        }
        for p in SysProcesses.processes().iter().filter(|p| p.exe.to_string_lossy().contains("Roblox")) {
            println!("{p:?}");
        }
    }

    #[test]
    fn drive_root_exe_parent_never_matches() {
        let e = game(Source::Manual, r"D:\", LaunchTarget::Exe { path: r"D:\foo.exe".into(), args: vec![] });
        assert!(!matches_game(Path::new(r"D:\Other\x.exe"), &e));
    }

    #[test]
    fn empty_install_dir_never_matches() {
        let g = steam("");
        assert!(!matches_game(Path::new(r"C:\anything.exe"), &g));
        let e = game(Source::Manual, "", LaunchTarget::Exe { path: "foo.exe".into(), args: vec![] });
        assert!(!matches_game(Path::new(r"C:\anything.exe"), &e));
    }

    fn roblox() -> Game {
        game(Source::Roblox, r"C:\Users\u\AppData\Local\Roblox", LaunchTarget::Uri { uri: "roblox-player:".into() })
    }

    #[test]
    fn windowless_process_is_not_the_game() {
        let g = steam(r"C:\Games\Foo");
        assert!(is_game(&proc(r"C:\Games\Foo\foo.exe", true), &g));
        assert!(!is_game(&proc(r"C:\Games\Foo\foo.exe", false), &g));
    }

    #[test]
    fn crash_handler_is_not_the_game() {
        let g = roblox();
        for exe in ["RobloxCrashHandler.exe", "crashpad_handler.exe", "UnityCrashReporter.exe", "Updater.exe"] {
            assert!(!is_game(&proc(&format!(r"C:\Users\u\AppData\Local\Roblox\Versions\v1\{exe}"), true), &g), "{exe}");
        }
    }

    #[test]
    fn crashlands_is_still_a_game() {
        let g = steam(r"C:\Games\Crash");
        for exe in ["Crashlands.exe", "CrashBandicoot.exe"] {
            assert!(is_game(&proc(&format!(r"C:\Games\Crash\{exe}"), true), &g), "{exe}");
        }
    }

    #[test]
    fn roblox_background_player_counts_as_exited() {
        let player = r"C:\Users\u\AppData\Local\Roblox\Versions\v1\RobloxPlayerBeta.exe";
        let crash = r"C:\Users\u\AppData\Local\Roblox\Versions\v1\RobloxCrashHandler.exe";
        let playing = vec![proc(player, true), proc(crash, false)];
        let closed = vec![proc(player, false), proc(crash, false)];
        let (end, elapsed) = run_on(&roblox(), vec![playing.clone(), playing, closed], &AtomicBool::new(false));
        assert_eq!(end, WatchEnd::Exited);
        assert!(elapsed <= POLL * 2 + exit_grace(Source::Roblox) + POLL, "{elapsed:?}");
    }

    #[test]
    fn battlenet_client_folder_is_not_the_game() {
        let client = r"C:\Program Files (x86)\Battle.net\Battle.net Launcher.exe";
        let launch = LaunchTarget::Exe { path: client.into(), args: vec!["--exec=launch Pro".into()] };
        let g = game(Source::Battlenet, r"C:\Games\Overwatch", launch.clone());
        assert!(!matches_game(Path::new(r"C:\Program Files (x86)\Battle.net\Battle.net.exe"), &g));
        assert!(matches_game(Path::new(r"C:\Games\Overwatch\Overwatch.exe"), &g));
        // Also a manual card pointing at the client.
        let m = game(Source::Manual, r"C:\Games\Overwatch", launch);
        assert!(!matches_game(Path::new(r"C:\Program Files (x86)\Battle.net\Battle.net.exe"), &m));
    }

    #[test]
    fn minecraft_store_launcher_matches_by_name() {
        let g = game(Source::Minecraft, r"C:\Users\u\AppData\Roaming\.minecraft", LaunchTarget::Uri { uri: "x".into() });
        assert!(matches_game(Path::new(r"C:\Program Files\WindowsApps\Microsoft.4297127D64EC6_1\Minecraft.exe"), &g));
        assert!(!matches_game(Path::new(r"C:\X\Minecraft.exe"), &steam(r"C:\Games\Foo")));
    }

    #[test]
    fn ea_uses_longer_grace() {
        assert_eq!(exit_grace(Source::Ea), Duration::from_secs(30));
        assert_eq!(exit_grace(Source::Steam), Duration::from_secs(5));
        let g = game(Source::Ea, r"C:\Games\Fifa", LaunchTarget::Uri { uri: "x".into() });
        let (end, elapsed) = run_on(&g, vec![vec![proc(r"C:\Games\Fifa\fifa.exe", true)], vec![]], &AtomicBool::new(false));
        assert_eq!(end, WatchEnd::Exited);
        assert!(elapsed >= Duration::from_secs(30), "{elapsed:?}");
    }

    #[test]
    fn the_game_is_reported_once_when_first_seen() {
        let g = steam("C:/games/x");
        let t0 = Instant::now();
        let now = Cell::new(t0);
        let seen = RefCell::new(vec![]);
        let script = vec![vec![], vec![proc("C:/games/x/x.exe", true)], vec![proc("C:/games/x/x.exe", true)], vec![]];
        let end = watch_game(&g, &Script(RefCell::new(script)), &|| now.get(), &|d| now.set(now.get() + d), &AtomicBool::new(false), &mut |p| {
            seen.borrow_mut().push(p.exe.clone())
        });
        assert_eq!(end, WatchEnd::Exited);
        assert_eq!(*seen.borrow(), [std::path::PathBuf::from("C:/games/x/x.exe")]);
    }

    #[test]
    fn minecraft_java_is_reported_after_the_launcher() {
        let exe = r"C:\Program Files (x86)\Minecraft Launcher\MinecraftLauncher.exe";
        let g = game(Source::Minecraft, r"C:\Users\u\AppData\Roaming\.minecraft", LaunchTarget::Exe { path: exe.into(), args: vec![] });
        let launcher = proc(exe, true);
        let java = proc(r"C:\Users\u\AppData\Roaming\.minecraft\runtime\bin\javaw.exe", true);
        let script = vec![vec![launcher.clone()], vec![launcher.clone(), java.clone()], vec![launcher, java], vec![]];
        let t0 = Instant::now();
        let now = Cell::new(t0);
        let seen = RefCell::new(vec![]);
        watch_game(&g, &Script(RefCell::new(script)), &|| now.get(), &|d| now.set(now.get() + d), &AtomicBool::new(false), &mut |p| {
            seen.borrow_mut().push(p.exe.file_name().unwrap().to_string_lossy().into_owned())
        });
        assert_eq!(*seen.borrow(), ["MinecraftLauncher.exe", "javaw.exe"]);
    }
}
