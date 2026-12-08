use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tauri_plugin_dialog::DialogExt;

use crate::installer::{self, HkcuRegistry, Paths, Registry, Step};

static PAYLOAD: &[u8] = include_bytes!(env!("DOKI_PAYLOAD_PATH"));
const TEST_ROOT_VAR: &str = "DOKI_SETUP_TEST_ROOT";

/// Real per-user locations, or everything under `test_root` (with the test registry key).
fn resolve_paths(test_root: Option<&Path>) -> Result<(Paths, HkcuRegistry), String> {
    if let Some(root) = test_root {
        let paths = Paths {
            install_dir: root.join("Local").join("Doki Launcher"),
            start_menu_dir: root.join("Programs"),
            desktop_dir: root.join("Desktop"),
            user_data_dir: root.join("Roaming").join("Doki Launcher"),
        };
        return Ok((paths, HkcuRegistry { key: "DokiLauncherTest".into() }));
    }
    let env = |n: &str| std::env::var_os(n).map(PathBuf::from).ok_or(format!("{n} is not set"));
    let roaming = env("APPDATA")?;
    let paths = Paths {
        install_dir: env("LOCALAPPDATA")?.join("Doki Launcher"),
        start_menu_dir: roaming.join(r"Microsoft\Windows\Start Menu\Programs"),
        desktop_dir: dirs::desktop_dir().ok_or("Desktop folder not found")?,
        user_data_dir: roaming.join("Doki Launcher"),
    };
    Ok((paths, HkcuRegistry { key: "DokiLauncher".into() }))
}

fn env_paths() -> Result<(Paths, HkcuRegistry), String> {
    resolve_paths(std::env::var_os(TEST_ROOT_VAR).map(PathBuf::from).as_deref())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Install,
    Uninstall,
    /// Started by Doki with a verified new setup: installs over the old app, then starts it
    /// again unless `--no-launch` (the user had quit Doki).
    Update { launch: bool },
}

/// `args` as from `std::env::args()` (the exe path first).
pub fn mode_of(args: impl IntoIterator<Item = String>) -> Mode {
    let args: Vec<String> = args.into_iter().skip(1).collect();
    if args.iter().any(|a| a == "--uninstall") {
        Mode::Uninstall
    } else if args.iter().any(|a| a == "--update") {
        Mode::Update { launch: !args.iter().any(|a| a == "--no-launch") }
    } else {
        Mode::Install
    }
}

#[derive(Serialize)]
pub struct SetupInfo {
    version: String,
    size_mb: f64,
    default_dir: String,
    mode: &'static str,
    installed_dir: Option<String>,
    /// Update mode: start Doki when done (false: just close).
    relaunch: bool,
}

#[tauri::command]
pub fn setup_info() -> Result<SetupInfo, String> {
    let (paths, reg) = env_paths()?;
    let mode = mode_of(std::env::args());
    Ok(SetupInfo {
        version: env!("DOKI_APP_VERSION").into(),
        size_mb: PAYLOAD.len() as f64 / (1024.0 * 1024.0),
        default_dir: paths.install_dir.to_string_lossy().into_owned(),
        mode: match mode {
            Mode::Install => "install",
            Mode::Uninstall => "uninstall",
            Mode::Update { .. } => "update",
        },
        installed_dir: reg.read_install_dir().map(|p| p.to_string_lossy().into_owned()),
        relaunch: mode == Mode::Update { launch: true },
    })
}

#[tauri::command]
pub async fn pick_dir(app: AppHandle) -> Result<Option<String>, String> {
    // Shows the final folder, so "Konum" is exactly where the files go.
    let picked = app.dialog().file().blocking_pick_folder().and_then(|p| p.into_path().ok());
    Ok(picked.map(|p| installer::install_dir_for(&p).to_string_lossy().into_owned()))
}

#[derive(Deserialize)]
pub struct InstallArgs {
    dir: String,
    desktop: bool,
}

#[derive(Serialize, Clone)]
struct Progress {
    step: &'static str,
    percent: u8,
}

/// Returns at once; progress arrives as `setup-progress`, failure as `setup-error` (message text).
#[tauri::command]
pub fn run_install(app: AppHandle, args: InstallArgs) -> Result<(), String> {
    let (mut paths, reg) = env_paths()?;
    paths.install_dir = installer::install_dir_for(Path::new(&args.dir));
    spawn_install(app, paths, reg, args.desktop, 1)
}

/// `--update`: installs over the existing app (user data untouched), waiting up to ~30 s for the
/// old Doki to quit. Reports like `run_install`. False (nothing done) when this setup is not newer
/// than the installed version.
#[tauri::command]
pub fn run_update(app: AppHandle) -> Result<bool, String> {
    let (mut paths, reg) = env_paths()?;
    if !installer::update_allowed(env!("DOKI_APP_VERSION"), reg.read_version().as_deref()) {
        return Ok(false);
    }
    let (dir, desktop) = installer::update_plan(reg.read_install_dir(), &paths);
    paths.install_dir = dir;
    spawn_install(app, paths, reg, desktop, 30)?;
    Ok(true)
}

fn spawn_install(app: AppHandle, paths: Paths, reg: HkcuRegistry, desktop: bool, tries: u32) -> Result<(), String> {
    let self_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let mut progress = |step, percent| {
            let step = match step {
                Step::Copying => "copying",
                Step::Shortcuts => "shortcuts",
                Step::Registering => "registering",
                Step::Done => "done",
            };
            let _ = app.emit("setup-progress", Progress { step, percent });
        };
        let wait = || std::thread::sleep(std::time::Duration::from_secs(1));
        let r = installer::retry_while_in_use(tries, &wait, || {
            installer::install(PAYLOAD, &self_exe, env!("DOKI_APP_VERSION"), &paths, desktop, &reg, &mut progress)
        });
        if let Err(e) = r {
            let _ = app.emit("setup-error", e.to_string());
        }
    });
    Ok(())
}

#[tauri::command]
pub fn launch_installed(app: AppHandle) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let (_, reg) = env_paths()?;
    let dir = reg.read_install_dir().ok_or("Installation not found")?;
    std::process::Command::new(dir.join("Doki Launcher.exe"))
        .current_dir(&dir)
        .creation_flags(0x0000_0008 | 0x0000_0200) // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        .spawn()
        .map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}

#[derive(Deserialize)]
pub struct UninstallArgs {
    delete_user_data: bool,
}

#[tauri::command]
pub fn run_uninstall(args: UninstallArgs) -> Result<Option<String>, String> {
    let (paths, reg) = env_paths()?;
    let done = installer::uninstall(&paths, args.delete_user_data, &reg).map_err(|e| e.to_string())?;
    if std::env::var_os(TEST_ROOT_VAR).is_none() {
        remove_autostart();
    }
    installer::schedule_self_delete(&done.dir).map_err(|e| e.to_string())?;
    Ok(done.user_data_error.map(|e| format!("Could not delete settings: {e}")))
}

/// The app's "Start with Windows" entry; a missing one is fine.
fn remove_autostart() {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    if let Ok(run) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", winreg::enums::KEY_SET_VALUE) {
        let _ = run.delete_value("Sovereign Client");
    }
}

#[tauri::command]
pub fn close(app: AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_comes_from_the_arguments() {
        let m = |a: &[&str]| mode_of(a.iter().map(|s| s.to_string()));
        assert_eq!(m(&[r"C:\x\setup.exe"]), Mode::Install);
        assert_eq!(m(&[r"C:\x\setup.exe", "--uninstall"]), Mode::Uninstall);
        assert_eq!(m(&[r"C:\x\setup.exe", "--update"]), Mode::Update { launch: true });
        // "Later": Doki was quit on purpose, so the setup only closes.
        assert_eq!(m(&[r"C:\x\setup.exe", "--update", "--no-launch"]), Mode::Update { launch: false });
        assert_eq!(m(&[r"C:\x\setup.exe", "--no-launch"]), Mode::Install);
        assert_eq!(m(&[r"C:\x\--update", "--updates"]), Mode::Install);
        // Removing is never mistaken for an update.
        assert_eq!(m(&["setup.exe", "--update", "--uninstall"]), Mode::Uninstall);
    }

    #[test]
    fn test_root_overrides_all_paths() {
        let root = Path::new(r"C:\x\Çağrı");
        let (p, reg) = resolve_paths(Some(root)).unwrap();
        for d in [&p.install_dir, &p.start_menu_dir, &p.desktop_dir, &p.user_data_dir] {
            assert!(d.starts_with(root), "{d:?}");
        }
        assert_eq!(reg.key, "DokiLauncherTest");
    }
}
