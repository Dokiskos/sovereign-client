use std::io;
use std::path::{Component, Path, PathBuf};

pub struct Paths {
    pub install_dir: PathBuf,
    pub start_menu_dir: PathBuf,
    pub desktop_dir: PathBuf,
    pub user_data_dir: PathBuf,
}

#[derive(Clone, Debug)]
pub struct UninstallEntry {
    pub display_name: String,
    pub display_version: String,
    pub publisher: String,
    pub install_location: PathBuf,
    pub display_icon: PathBuf,
    pub uninstall_string: String,
    pub estimated_size_kb: u32,
}

pub trait Registry {
    fn write_uninstall(&self, e: &UninstallEntry) -> io::Result<()>;
    fn delete_uninstall(&self) -> io::Result<()>;
    fn read_install_dir(&self) -> Option<PathBuf>;
    /// The installed version (DisplayVersion), if recorded.
    fn read_version(&self) -> Option<String>;
}

pub struct HkcuRegistry {
    pub key: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Copying,
    Shortcuts,
    Registering,
    Done,
}

#[derive(thiserror::Error, Debug)]
pub enum InstallError {
    #[error("Sovereign Client is running. Close it and try again.")]
    InUse,
    #[error("Sovereign Client is running or the file cannot be accessed. Close it and try again.")]
    AccessDenied,
    #[error("Uninstall stopped: {} is not a Sovereign Client folder.", .0.display())]
    NotOurDir(PathBuf),
    #[error("Could not write to the install folder: {0}")]
    Io(#[from] io::Error),
}

// shortcut: folder and exe keep the old "Doki Launcher" name so installs, updates and user data stay
// where they are; rename them only with a migration for existing installs.
const DIR_NAME: &str = "Doki Launcher";
const EXE: &str = "Doki Launcher.exe";
const UNINSTALLER: &str = "Uninstall Doki Launcher.exe";
const LNK: &str = "Sovereign Client.lnk";
/// Shortcut name before the rename to Sovereign Client; replaced on install, removed on uninstall.
const OLD_LNK: &str = "Doki Launcher.lnk";

/// The folder we install into for a folder the user picked: always our own subfolder,
/// so uninstall never has to touch a folder the user owns.
pub fn install_dir_for(chosen: &Path) -> PathBuf {
    match chosen.file_name() {
        Some(n) if n.to_string_lossy().eq_ignore_ascii_case(DIR_NAME) => chosen.to_path_buf(),
        _ => chosen.join(DIR_NAME),
    }
}

/// Writes `dir/name` via a `.tmp` sibling and a rename, so a failed write never leaves a half file.
fn place(dir: &Path, name: &str, write: impl FnOnce(&Path) -> io::Result<()>) -> Result<(), InstallError> {
    let tmp = dir.join(format!("{name}.tmp"));
    let r = write(&tmp).and_then(|_| std::fs::rename(&tmp, dir.join(name)));
    r.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        match e.raw_os_error() {
            Some(5) => InstallError::AccessDenied, // ACCESS_DENIED: running exe or read-only file
            Some(32) => InstallError::InUse,       // SHARING_VIOLATION
            _ => e.into(),
        }
    })
}

pub fn install(
    payload: &[u8],
    self_exe: &Path,
    version: &str,
    paths: &Paths,
    desktop: bool,
    reg: &dyn Registry,
    progress: &mut dyn FnMut(Step, u8),
) -> Result<(), InstallError> {
    progress(Step::Copying, 0);
    let dir = &paths.install_dir;
    std::fs::create_dir_all(dir)?;
    let exe = dir.join(EXE);
    place(dir, EXE, |tmp| std::fs::write(tmp, payload))?;
    progress(Step::Copying, 40);
    let uninstaller = dir.join(UNINSTALLER);
    if self_exe != uninstaller {
        place(dir, UNINSTALLER, |tmp| std::fs::copy(self_exe, tmp).map(|_| ()))?;
    }
    progress(Step::Copying, 70);

    progress(Step::Shortcuts, 75);
    let mut links = vec![&paths.start_menu_dir];
    if desktop {
        links.push(&paths.desktop_dir);
    }
    for d in links {
        std::fs::create_dir_all(d)?;
        let mut lnk = mslnk::ShellLink::new(&exe).map_err(|e| io::Error::other(e.to_string()))?;
        lnk.set_working_dir(Some(dir.to_string_lossy().into_owned()));
        lnk.set_icon_location(Some(exe.to_string_lossy().into_owned()));
        lnk.create_lnk(d.join(LNK)).map_err(|e| io::Error::other(e.to_string()))?;
    }
    for d in [&paths.start_menu_dir, &paths.desktop_dir] {
        let _ = std::fs::remove_file(d.join(OLD_LNK)); // a leftover old name is harmless; never fail the install on it
    }

    progress(Step::Registering, 90);
    reg.write_uninstall(&UninstallEntry {
        display_name: "Sovereign Client".into(),
        display_version: version.into(),
        publisher: "Sovereign".into(),
        install_location: dir.clone(),
        display_icon: exe,
        uninstall_string: format!("\"{}\" --uninstall", uninstaller.display()),
        estimated_size_kb: (payload.len() / 1024) as u32,
    })?;
    progress(Step::Done, 100);
    Ok(())
}

/// Where `--update` installs: the registered folder (when absolute), else the default one; and
/// whether to refresh the desktop shortcut (only if the user still has it).
pub fn update_plan(registered: Option<PathBuf>, paths: &Paths) -> (PathBuf, bool) {
    let dir = registered.filter(|d| d.is_absolute()).unwrap_or_else(|| paths.install_dir.clone());
    (dir, [LNK, OLD_LNK].iter().any(|l| paths.desktop_dir.join(l).is_file()))
}

/// "1.3.1" as numbers; anything else (prereleases included) is None.
fn parse_version(v: &str) -> Option<[u64; 3]> {
    let mut parts = v.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u64>().ok());
    let r = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(r)
}

/// `--update` installs only a newer version than the recorded one, so an old (validly signed)
/// setup can't downgrade. With no readable recorded version there is nothing to protect.
pub fn update_allowed(own: &str, installed: Option<&str>) -> bool {
    match (parse_version(own), installed.and_then(parse_version)) {
        (Some(own), Some(installed)) => own > installed,
        (own, None) => own.is_some(),
        (None, Some(_)) => false,
    }
}

/// Runs `f` up to `tries` times, calling `wait` in between, while the old app still holds its exe.
pub fn retry_while_in_use<T>(
    tries: u32,
    wait: &dyn Fn(),
    mut f: impl FnMut() -> Result<T, InstallError>,
) -> Result<T, InstallError> {
    let mut n = 1;
    loop {
        match f() {
            Err(InstallError::InUse | InstallError::AccessDenied) if n < tries => {
                wait();
                n += 1;
            }
            r => return r,
        }
    }
}

fn remove_file_if_exists(p: PathBuf) -> io::Result<()> {
    match std::fs::remove_file(p) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Only a deep, absolute folder that holds one of our exes may be cleaned up.
fn check_ours(dir: &Path) -> Result<(), InstallError> {
    let deep = dir.is_absolute() && dir.parent().is_some() && dir.components().filter(|c| !matches!(c, Component::CurDir)).count() >= 3;
    if deep && (dir.join(EXE).is_file() || dir.join(UNINSTALLER).is_file()) {
        Ok(())
    } else {
        Err(InstallError::NotOurDir(dir.to_path_buf()))
    }
}

#[derive(Debug)]
pub struct Uninstalled {
    /// The install folder; the caller passes it to `schedule_self_delete`.
    pub dir: PathBuf,
    /// Deleting user data is best effort: the app itself is gone either way.
    pub user_data_error: Option<io::Error>,
}

/// Removes shortcuts and our known files, then the registry entry last, so a failure
/// keeps the Apps-list entry for a retry. Never deletes anything it did not create.
pub fn uninstall(paths: &Paths, delete_user_data: bool, reg: &dyn Registry) -> Result<Uninstalled, InstallError> {
    let dir = reg.read_install_dir().filter(|d| !d.as_os_str().is_empty()).unwrap_or_else(|| paths.install_dir.clone());
    check_ours(&dir)?;
    for l in [LNK, OLD_LNK] {
        remove_file_if_exists(paths.start_menu_dir.join(l))?;
        remove_file_if_exists(paths.desktop_dir.join(l))?;
    }
    for name in [EXE, &format!("{EXE}.tmp"), &format!("{UNINSTALLER}.tmp")] {
        remove_file_if_exists(dir.join(name))?;
    }
    // The running uninstaller cannot delete its own image; schedule_self_delete finishes it.
    let _ = std::fs::remove_file(dir.join(UNINSTALLER));
    let _ = std::fs::remove_dir(&dir); // non-recursive: stays if the user put files there
    let user_data_error = match delete_user_data.then(|| std::fs::remove_dir_all(&paths.user_data_dir)) {
        Some(Err(e)) if e.kind() != io::ErrorKind::NotFound => Some(e),
        _ => None,
    };
    reg.delete_uninstall()?;
    Ok(Uninstalled { dir, user_data_error })
}

/// After this process exits, deletes our uninstaller from `dir` and removes `dir` if empty.
/// cmd retries for up to ~30 s because the exe stays locked while we run; it starts in
/// %TEMP% so its own working folder does not keep `dir` busy.
/// shortcut: a `%` in the path may be expanded by cmd; switch to a `--finish-uninstall` mode if that ever matters.
pub fn schedule_self_delete(dir: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    let exe = dir.join(UNINSTALLER);
    let (exe, dir) = (exe.display(), dir.display());
    std::process::Command::new("cmd")
        .raw_arg(format!(
            "/c \"for /l %i in (1,1,30) do (ping -n 2 127.0.0.1 >nul & del /f /q \"{exe}\" 2>nul & if not exist \"{exe}\" (rmdir \"{dir}\" 2>nul & exit))\""
        ))
        .current_dir(std::env::temp_dir())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
        .map(|_| ())
}

const UNINSTALL_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

impl HkcuRegistry {
    fn path(&self) -> String {
        // An empty or nested key would make delete_subkey_all hit the whole Uninstall list.
        assert!(!self.key.is_empty() && !self.key.contains('\\'), "geçersiz kayıt anahtarı: {:?}", self.key);
        format!(r"{UNINSTALL_PATH}\{}", self.key)
    }
}

impl Registry for HkcuRegistry {
    fn write_uninstall(&self, e: &UninstallEntry) -> io::Result<()> {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(self.path())?;
        k.set_value("DisplayName", &e.display_name)?;
        k.set_value("DisplayVersion", &e.display_version)?;
        k.set_value("Publisher", &e.publisher)?;
        k.set_value("InstallLocation", &e.install_location.to_string_lossy().into_owned())?;
        k.set_value("DisplayIcon", &e.display_icon.to_string_lossy().into_owned())?;
        k.set_value("UninstallString", &e.uninstall_string)?;
        k.set_value("EstimatedSize", &e.estimated_size_kb)?;
        k.set_value("NoModify", &1u32)?;
        k.set_value("NoRepair", &1u32)
    }
    fn delete_uninstall(&self) -> io::Result<()> {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        match RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(self.path()) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
    fn read_install_dir(&self) -> Option<PathBuf> {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey(self.path()).ok()?;
        k.get_value::<String, _>("InstallLocation").ok().filter(|s| !s.is_empty()).map(PathBuf::from)
    }
    fn read_version(&self) -> Option<String> {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        RegKey::predef(HKEY_CURRENT_USER).open_subkey(self.path()).ok()?.get_value("DisplayVersion").ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::fs;
    use std::os::windows::fs::OpenOptionsExt;

    #[derive(Default)]
    struct FakeReg(RefCell<Option<UninstallEntry>>);
    impl Registry for FakeReg {
        fn write_uninstall(&self, e: &UninstallEntry) -> io::Result<()> {
            *self.0.borrow_mut() = Some(e.clone());
            Ok(())
        }
        fn delete_uninstall(&self) -> io::Result<()> {
            *self.0.borrow_mut() = None;
            Ok(())
        }
        fn read_install_dir(&self) -> Option<PathBuf> {
            self.0.borrow().as_ref().map(|e| e.install_location.clone())
        }
        fn read_version(&self) -> Option<String> {
            self.0.borrow().as_ref().map(|e| e.display_version.clone())
        }
    }

    fn setup() -> (tempfile::TempDir, Paths, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("Çağrı");
        let paths = Paths {
            install_dir: root.join("Local").join("Doki Launcher"),
            start_menu_dir: root.join("Programs"),
            desktop_dir: root.join("Desktop"),
            user_data_dir: root.join("Roaming").join("Doki Launcher"),
        };
        fs::create_dir_all(&root).unwrap();
        let me = root.join("setup.exe");
        fs::write(&me, b"SETUP").unwrap();
        (t, paths, me)
    }

    fn run(p: &Paths, me: &Path, desktop: bool, reg: &FakeReg, payload: &[u8]) -> Result<(), InstallError> {
        install(payload, me, "1.2.3", p, desktop, reg, &mut |_, _| {})
    }

    #[test]
    fn install_creates_exe_uninstaller_shortcuts_and_registry() {
        let (_t, p, me) = setup();
        let reg = FakeReg::default();
        run(&p, &me, true, &reg, b"APP").unwrap();
        assert_eq!(fs::read(p.install_dir.join("Doki Launcher.exe")).unwrap(), b"APP");
        assert_eq!(fs::read(p.install_dir.join("Uninstall Doki Launcher.exe")).unwrap(), b"SETUP");
        assert!(!p.install_dir.join("Doki Launcher.exe.tmp").exists());
        assert!(p.start_menu_dir.join("Sovereign Client.lnk").is_file());
        assert!(p.desktop_dir.join("Sovereign Client.lnk").is_file());
        let e = reg.0.borrow().clone().unwrap();
        assert_eq!(e.display_version, "1.2.3");
        assert_eq!(e.install_location, p.install_dir);
        assert!(e.uninstall_string.ends_with("Uninstall Doki Launcher.exe\" --uninstall"));
        assert_eq!(reg.read_install_dir(), Some(p.install_dir.clone()));
    }

    #[test]
    fn install_without_desktop_shortcut() {
        let (_t, p, me) = setup();
        run(&p, &me, false, &FakeReg::default(), b"APP").unwrap();
        assert!(p.start_menu_dir.join("Sovereign Client.lnk").is_file());
        assert!(!p.desktop_dir.join("Sovereign Client.lnk").exists());
    }

    #[test]
    fn reinstall_keeps_user_data() {
        let (_t, p, me) = setup();
        let reg = FakeReg::default();
        run(&p, &me, true, &reg, b"OLD").unwrap();
        fs::create_dir_all(&p.user_data_dir).unwrap();
        fs::write(p.user_data_dir.join("library.json"), b"mine").unwrap();
        run(&p, &me, true, &reg, b"NEW").unwrap();
        assert_eq!(fs::read(p.install_dir.join("Doki Launcher.exe")).unwrap(), b"NEW");
        assert_eq!(fs::read(p.user_data_dir.join("library.json")).unwrap(), b"mine");
    }

    #[test]
    fn install_fails_cleanly_when_exe_locked() {
        let (_t, p, me) = setup();
        let reg = FakeReg::default();
        run(&p, &me, true, &reg, b"OLD").unwrap();
        let exe = p.install_dir.join("Doki Launcher.exe");
        let _lock = fs::OpenOptions::new().read(true).share_mode(0).open(&exe).unwrap();
        let err = run(&p, &me, true, &reg, b"NEW").unwrap_err();
        assert!(matches!(err, InstallError::InUse | InstallError::AccessDenied), "{err:?}");
        assert!(!p.install_dir.join("Doki Launcher.exe.tmp").exists());
        drop(_lock);
        assert_eq!(fs::read(&exe).unwrap(), b"OLD");
    }

    fn installed() -> (tempfile::TempDir, Paths, FakeReg) {
        let (t, p, me) = setup();
        let reg = FakeReg::default();
        run(&p, &me, true, &reg, b"APP").unwrap();
        fs::create_dir_all(&p.user_data_dir).unwrap();
        fs::write(p.user_data_dir.join("library.json"), b"mine").unwrap();
        (t, p, reg)
    }

    #[test]
    fn install_fails_cleanly_when_access_denied() {
        let (_t, p, me) = setup();
        let reg = FakeReg::default();
        run(&p, &me, true, &reg, b"OLD").unwrap();
        let exe = p.install_dir.join("Doki Launcher.exe");
        let mut perms = fs::metadata(&exe).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&exe, perms.clone()).unwrap();
        let err = run(&p, &me, true, &reg, b"NEW").unwrap_err();
        assert!(matches!(err, InstallError::AccessDenied), "{err:?}");
        assert_eq!(err.to_string(), "Sovereign Client is running or the file cannot be accessed. Close it and try again.");
        assert!(!p.install_dir.join("Doki Launcher.exe.tmp").exists());
        assert_eq!(fs::read(&exe).unwrap(), b"OLD");
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(&exe, perms).unwrap();
    }

    #[test]
    fn install_appends_doki_folder() {
        assert_eq!(install_dir_for(Path::new(r"D:\Oyunlar")), Path::new(r"D:\Oyunlar\Doki Launcher"));
        assert_eq!(install_dir_for(Path::new(r"D:\Oyunlar\Doki Launcher")), Path::new(r"D:\Oyunlar\Doki Launcher"));
        assert_eq!(install_dir_for(Path::new(r"D:\Oyunlar\doki launcher")), Path::new(r"D:\Oyunlar\doki launcher"));
        assert_eq!(install_dir_for(Path::new(r"D:\")), Path::new(r"D:\Doki Launcher"));
    }

    #[test]
    fn uninstall_removes_everything() {
        let (_t, p, reg) = installed();
        let done = uninstall(&p, true, &reg).unwrap();
        assert_eq!(done.dir, p.install_dir);
        assert!(done.user_data_error.is_none());
        assert!(!p.start_menu_dir.join("Sovereign Client.lnk").exists());
        assert!(!p.desktop_dir.join("Sovereign Client.lnk").exists());
        assert!(reg.0.borrow().is_none());
        assert!(!p.user_data_dir.exists());
        assert!(!p.install_dir.exists());
    }

    #[test]
    fn uninstall_keeps_user_data_by_default() {
        let (_t, p, reg) = installed();
        uninstall(&p, false, &reg).unwrap();
        assert!(reg.0.borrow().is_none());
        assert!(p.user_data_dir.join("library.json").is_file());
    }

    #[test]
    fn uninstall_keeps_unknown_files() {
        let (_t, p, reg) = installed();
        fs::write(p.install_dir.join("notlarım.txt"), b"mine").unwrap();
        uninstall(&p, false, &reg).unwrap();
        assert!(!p.install_dir.join("Doki Launcher.exe").exists());
        assert!(!p.install_dir.join("Uninstall Doki Launcher.exe").exists());
        assert_eq!(fs::read(p.install_dir.join("notlarım.txt")).unwrap(), b"mine");
    }

    /// Points the registry at `dir`, then checks uninstall refuses and deletes nothing.
    fn assert_refused(dir: &Path) {
        let (_t, p, reg) = installed();
        reg.0.borrow_mut().as_mut().unwrap().install_location = dir.to_path_buf();
        let err = uninstall(&p, true, &reg).unwrap_err();
        assert!(matches!(err, InstallError::NotOurDir(_)), "{err:?}");
        assert!(p.start_menu_dir.join("Sovereign Client.lnk").is_file());
        assert!(p.user_data_dir.join("library.json").is_file());
        assert!(reg.0.borrow().is_some());
    }

    #[test]
    fn uninstall_refuses_drive_root() {
        assert_refused(Path::new(r"C:\"));
        assert_refused(Path::new(r"C:\Users"));
        assert_refused(Path::new(r"Doki Launcher"));
    }

    #[test]
    fn uninstall_refuses_foreign_folder() {
        let t = tempfile::tempdir().unwrap();
        let foreign = t.path().join("Belgelerim");
        fs::create_dir_all(&foreign).unwrap();
        fs::write(foreign.join("tez.docx"), b"x").unwrap();
        assert_refused(&foreign);
        assert!(foreign.join("tez.docx").is_file());
    }

    #[test]
    fn uninstall_falls_back_to_default_dir_when_registry_empty() {
        let (_t, p, reg) = installed();
        reg.0.borrow_mut().as_mut().unwrap().install_location = PathBuf::new();
        assert_eq!(uninstall(&p, false, &reg).unwrap().dir, p.install_dir);
        assert!(!p.install_dir.exists());
    }

    #[test]
    fn update_targets_the_registered_folder_and_keeps_shortcut_choice() {
        let (_t, p, _) = setup();
        let custom = PathBuf::from(r"D:\Oyunlar\Doki Launcher");
        assert_eq!(update_plan(Some(custom.clone()), &p), (custom, false));
        // No usable registry value: the default folder.
        assert_eq!(update_plan(None, &p).0, p.install_dir);
        assert_eq!(update_plan(Some(PathBuf::from("Doki Launcher")), &p).0, p.install_dir);
        // A desktop shortcut the user kept is refreshed; a deleted one is not brought back.
        fs::create_dir_all(&p.desktop_dir).unwrap();
        fs::write(p.desktop_dir.join("Sovereign Client.lnk"), b"").unwrap();
        assert!(update_plan(None, &p).1);
    }

    #[test]
    fn old_doki_shortcuts_are_replaced_and_their_desktop_choice_kept() {
        let (_t, p, me) = setup();
        let reg = FakeReg::default();
        fs::create_dir_all(&p.desktop_dir).unwrap();
        fs::create_dir_all(&p.start_menu_dir).unwrap();
        fs::write(p.desktop_dir.join("Doki Launcher.lnk"), b"").unwrap();
        fs::write(p.start_menu_dir.join("Doki Launcher.lnk"), b"").unwrap();
        let (_, desktop) = update_plan(None, &p);
        assert!(desktop);
        run(&p, &me, desktop, &reg, b"APP").unwrap();
        for d in [&p.desktop_dir, &p.start_menu_dir] {
            assert!(d.join("Sovereign Client.lnk").is_file());
            assert!(!d.join("Doki Launcher.lnk").exists());
        }
    }

    #[test]
    fn update_only_moves_forward() {
        assert!(update_allowed("1.3.1", Some("1.3.0")));
        assert!(update_allowed("1.10.0", Some("1.9.9")));
        // An old (validly signed) setup never replaces a newer install.
        assert!(!update_allowed("1.3.0", Some("1.3.1")));
        assert!(!update_allowed("1.3.0", Some("1.3.0")));
        assert!(!update_allowed("1.3.0-beta", Some("1.2.0")));
        // No recorded version (registry entry missing or odd): nothing to protect.
        assert!(update_allowed("1.3.0", None));
        assert!(update_allowed("1.3.0", Some("")));
    }

    #[test]
    fn registry_reports_the_installed_version() {
        let (_t, p, reg) = installed();
        assert_eq!(reg.read_version().as_deref(), Some("1.2.3"));
        let _ = p;
    }

    #[test]
    fn retry_waits_while_the_old_app_holds_its_exe() {
        let (mut calls, waits) = (0, std::cell::Cell::new(0));
        let r = retry_while_in_use(30, &|| waits.set(waits.get() + 1), || {
            calls += 1;
            if calls < 3 { Err(InstallError::InUse) } else { Ok(calls) }
        });
        assert_eq!(r.unwrap(), 3);
        assert_eq!(waits.get(), 2);
        // Gives up after `tries`, and never retries other errors.
        let mut n = 0;
        assert!(matches!(retry_while_in_use(3, &|| {}, || { n += 1; Err::<(), _>(InstallError::AccessDenied) }), Err(InstallError::AccessDenied)));
        assert_eq!(n, 3);
        let mut m = 0;
        assert!(matches!(retry_while_in_use(3, &|| {}, || { m += 1; Err::<(), _>(InstallError::Io(io::Error::other("disk"))) }), Err(InstallError::Io(_))));
        assert_eq!(m, 1);
    }

    #[test]
    fn progress_reaches_100() {
        let (_t, p, me) = setup();
        let mut seen = vec![];
        install(b"APP", &me, "1", &p, true, &FakeReg::default(), &mut |s, n| seen.push((s, n))).unwrap();
        assert_eq!(seen.last(), Some(&(Step::Done, 100)));
        assert!(seen.windows(2).all(|w| w[0].1 <= w[1].1));
        assert_eq!(seen[0].1, 0);
    }
}
