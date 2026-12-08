//! Self-update from GitHub Releases: check, download, verify (sha256 + ed25519), hand off to the setup.
//! The setup (`--update`) installs over the old app and starts it again (not with `--no-launch`).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::SharedState;
use crate::minecraft::McState;

const LATEST_URL: &str = "https://api.github.com/repos/Dokiskos/sovereign-client/releases/latest";
/// Base64 ed25519 public key; the private half lives only on the release machine.
pub const PUBKEY: &str = include_str!("../update_pubkey.txt");
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const MAX_SETUP: u64 = 200 * 1024 * 1024;
const MAX_JSON: u64 = 1024 * 1024;
const CHECK_FAILED: &str = "Couldn't check for updates";
const DOWNLOAD_FAILED: &str = "Update download failed";
const BAD_SIGNATURE: &str = "Update check failed: invalid signature";
const START_FAILED: &str = "Couldn't start the update";

/// Logs the detail and returns the short text the user sees.
fn failed(user: &str, detail: impl std::fmt::Display) -> String {
    log::warn!("{user}: {detail}");
    user.into()
}

/// "1.3.1" or "v1.3.1"; anything else (prereleases like "1.4.0-beta" included) is None.
pub fn parse_version(v: &str) -> Option<[u64; 3]> {
    let mut parts = v.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u64>().ok());
    let r = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(r)
}

pub fn is_newer(remote: &str, current: &str) -> bool {
    matches!((parse_version(remote), parse_version(current)), (Some(r), Some(c)) if r > c)
}

/// The `latest.json` release asset. Unknown fields are ignored; `notes` may be missing.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct LatestJson {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    pub setup: String,
    pub sha256: String,
    pub signature: String,
}

pub fn parse_latest(bytes: &[u8]) -> Result<LatestJson, String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let l: LatestJson = serde_json::from_slice(bytes).map_err(|e| format!("latest.json is invalid: {e}"))?;
    // The name becomes a path under %TEMP%: a bare .exe file name only.
    let bare = !l.setup.contains(['/', '\\', ':']) && l.setup.len() > 4 && l.setup.to_ascii_lowercase().ends_with(".exe");
    if !bare {
        return Err(format!("latest.json names an invalid setup file: {:?}", l.setup));
    }
    Ok(l)
}

/// What the release key signs: the version and file name too, so an old signed setup can't be
/// passed off as a newer release (downgrade).
pub fn signed_message(version: &str, setup: &str, sha256_hex: &str) -> Vec<u8> {
    format!("doki-update-v1\n{version}\n{setup}\n{sha256_hex}").into_bytes()
}

/// Checks `bytes` against `l.sha256` and `l.signature` (base64 ed25519 over `signed_message`) with `pubkey` (base64).
pub fn verify(bytes: &[u8], l: &LatestJson, pubkey: &str) -> Result<(), String> {
    let sha = format!("{:x}", Sha256::digest(bytes));
    if !sha.eq_ignore_ascii_case(l.sha256.trim()) {
        return Err("The update download is damaged (checksum mismatch).".into());
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    let key: [u8; 32] = b64.decode(pubkey.trim()).ok().and_then(|k| k.try_into().ok()).ok_or("The update key is invalid.")?;
    let key = VerifyingKey::from_bytes(&key).map_err(|_| "The update key is invalid.")?;
    let sig: [u8; 64] = b64.decode(l.signature.trim()).ok().and_then(|s| s.try_into().ok()).ok_or("The update signature is invalid.")?;
    key.verify_strict(&signed_message(&l.version, &l.setup, &sha), &Signature::from_bytes(&sig))
        .map_err(|_| "The update signature does not match.".into())
}

/// Opens `file` so nobody can write, rename or delete it while the handle lives, and verifies the
/// bytes read through that handle. Keep the handle until the setup has been started.
pub fn lock_and_verify(file: &Path, l: &LatestJson, pubkey: &str) -> Result<std::fs::File, String> {
    use std::os::windows::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1) // FILE_SHARE_READ only
        .open(file)
        .map_err(|e| format!("Could not open the update: {e}"))?;
    let mut bytes = vec![];
    (&f).take(MAX_SETUP).read_to_end(&mut bytes).map_err(|e| format!("Could not read the update: {e}"))?;
    verify(&bytes, l, pubkey)?;
    Ok(f)
}

/// Removes everything in `dir` but `keep`, so no planted DLL sits beside the setup we run.
pub fn clear_dir_except(dir: &Path, keep: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path == keep {
            continue;
        }
        if path.is_dir() { std::fs::remove_dir_all(&path)? } else { std::fs::remove_file(&path)? }
    }
    Ok(())
}

/// A downloaded and verified setup waiting to be run.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub file: PathBuf,
    pub latest: LatestJson,
}

/// The update to run now. Nothing while `blocked` (a game or Minecraft work running: it stays
/// pending), and nothing once a setup was started (`applied`), so two setups never run at once.
pub fn take_for_apply(pending: &mut Option<Pending>, blocked: bool, applied: &AtomicBool) -> Option<Pending> {
    if blocked || pending.is_none() || applied.swap(true, Ordering::SeqCst) {
        return None;
    }
    pending.take()
}

/// Restart: the setup starts Doki again. Quit ("Later"): it just closes.
pub fn setup_args(relaunch: bool) -> &'static [&'static str] {
    if relaunch { &["--update"] } else { &["--update", "--no-launch"] }
}

/// Payload of "update-status" and `update_status`. `state`: idle, checking, uptodate, downloading,
/// ready or error. `dismissed`: the user chose "Later" for this version.
#[derive(Clone, Serialize)]
pub struct Status {
    pub current: &'static str,
    pub state: &'static str,
    pub version: Option<String>,
    pub message: Option<String>,
    pub dismissed: bool,
}

pub struct Updater {
    busy: AtomicBool,
    /// A setup was started (Restart or quit): no second one, no new pending update.
    applied: AtomicBool,
    status: Mutex<Status>,
    pending: Mutex<Option<Pending>>,
    /// The version the user said "Later" to; kept for the session, across window rebuilds.
    later: Mutex<Option<String>>,
}

impl Default for Updater {
    fn default() -> Self {
        let status = Status { current: CURRENT, state: "idle", version: None, message: None, dismissed: false };
        Updater {
            busy: AtomicBool::new(false),
            applied: AtomicBool::new(false),
            status: Mutex::new(status),
            pending: Mutex::new(None),
            later: Mutex::new(None),
        }
    }
}

fn publish(app: &AppHandle, mut s: Status) {
    let u = app.state::<Updater>();
    s.dismissed = s.version.is_some() && u.later.lock().is_ok_and(|l| *l == s.version);
    if let Ok(mut cur) = u.status.lock() {
        *cur = s.clone();
    }
    let _ = app.emit("update-status", s);
}

fn set_status(app: &AppHandle, state: &'static str, version: Option<String>, message: Option<String>) {
    publish(app, Status { current: CURRENT, state, version, message, dismissed: false });
}

/// Why an update can't run right now, if it can't.
fn blocked(app: &AppHandle) -> Option<&'static str> {
    // A poisoned lock counts as running: never risk updating under a game.
    if app.state::<SharedState>().lock().map(|s| s.running.is_some()).unwrap_or(true) {
        return Some("A game is running. The update installs when you quit Sovereign Client after playing.");
    }
    if app.state::<McState>().is_busy() {
        return Some("Minecraft is still being set up. Try again when it is done.");
    }
    None
}

/// Checks after a short delay, then every 6 hours, while "Check automatically" is on.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        loop {
            if app.state::<SharedState>().lock().is_ok_and(|s| s.store.auto_update) {
                check_in_background(app.clone());
            }
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}

/// One check at a time; the outcome arrives as "update-status". Failures are logged, never raised.
pub fn check_in_background(app: AppHandle) {
    let u = app.state::<Updater>();
    if u.applied.load(Ordering::SeqCst) {
        return;
    }
    // An update already waits: nothing to check until it is applied.
    let waiting = u.pending.lock().ok().and_then(|p| p.as_ref().map(|p| p.latest.version.clone()));
    if let Some(v) = waiting {
        return set_status(&app, "ready", Some(v), None);
    }
    if u.busy.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        set_status(&app, "checking", None, None);
        let u = app.state::<Updater>();
        match check(&app) {
            Ok(None) => set_status(&app, "uptodate", None, None),
            // Started a setup meanwhile: this one is not offered again.
            Ok(Some(_)) if u.applied.load(Ordering::SeqCst) => {}
            Ok(Some(p)) => {
                let v = p.latest.version.clone();
                if let Ok(mut pending) = u.pending.lock() {
                    *pending = Some(p);
                }
                set_status(&app, "ready", Some(v), None);
            }
            Err(e) => {
                set_status(&app, "error", None, Some(e));
            }
        }
        u.busy.store(false, Ordering::SeqCst);
    });
}

#[derive(Deserialize)]
struct Release {
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

fn get(client: &reqwest::blocking::Client, url: &str, user: &str) -> Result<reqwest::blocking::Response, String> {
    client.get(url).send().and_then(|r| r.error_for_status()).map_err(|e| failed(user, e))
}

/// Maps the status of `releases/latest`: Ok(true) read the release, Ok(false) no release is
/// published yet (GitHub answers 404), anything else failed.
fn latest_status(code: u16) -> Result<bool, String> {
    match code {
        200..=299 => Ok(true),
        404 => Ok(false),
        _ => Err(failed(CHECK_FAILED, format!("releases/latest answered HTTP {code}"))),
    }
}

/// Reads at most `cap` bytes from `r` into `out`; more is an error.
fn copy_capped(r: impl Read, out: &mut impl std::io::Write, cap: u64, user: &str) -> Result<(), String> {
    let n = std::io::copy(&mut r.take(cap + 1), out).map_err(|e| failed(user, e))?;
    if n > cap {
        return Err(failed(user, "download is too large"));
    }
    Ok(())
}

/// The newer release, downloaded and verified; None when this version is the latest.
fn check(app: &AppHandle) -> Result<Option<Pending>, String> {
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .user_agent(format!("DokiLauncher/{CURRENT}"))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| failed(CHECK_FAILED, e))?;
    let resp = client.get(LATEST_URL).send().map_err(|e| failed(CHECK_FAILED, e))?;
    if !latest_status(resp.status().as_u16())? {
        return Ok(None);
    }
    let rel: Release = resp.json().map_err(|e| failed(CHECK_FAILED, e))?;
    if rel.draft || rel.prerelease {
        return Ok(None);
    }
    let url = |name: &str| {
        rel.assets.iter().find(|a| a.name == name).map(|a| a.browser_download_url.clone()).ok_or_else(|| failed(CHECK_FAILED, format!("the release has no {name}")))
    };
    let mut json = vec![];
    copy_capped(get(&client, &url("latest.json")?, CHECK_FAILED)?, &mut json, MAX_JSON, CHECK_FAILED)?;
    let latest = parse_latest(&json).map_err(|e| failed(CHECK_FAILED, e))?;
    let dir = std::env::temp_dir().join("doki-update");
    if !is_newer(&latest.version, CURRENT) {
        let _ = std::fs::remove_dir_all(&dir); // the setup of the update now running
        return Ok(None);
    }
    let file = dir.join(&latest.setup);
    let save_err = |e: std::io::Error| failed(DOWNLOAD_FAILED, e);
    // Kept from an earlier check: verifying again is enough.
    if lock_and_verify(&file, &latest, PUBKEY).is_ok() {
        clear_dir_except(&dir, &file).map_err(save_err)?;
    } else {
        let _ = std::fs::remove_dir_all(&dir);
        set_status(app, "downloading", Some(latest.version.clone()), None);
        std::fs::create_dir_all(&dir).map_err(save_err)?;
        let part = dir.join(format!("{}.part", latest.setup));
        let r = std::fs::File::create(&part)
            .map_err(save_err)
            .and_then(|mut f| copy_capped(get(&client, &url(&latest.setup)?, DOWNLOAD_FAILED)?, &mut f, MAX_SETUP, DOWNLOAD_FAILED))
            .and_then(|_| lock_and_verify(&part, &latest, PUBKEY).map(drop).map_err(|e| failed(BAD_SIGNATURE, e)))
            .and_then(|_| std::fs::rename(&part, &file).map_err(save_err));
        if let Err(e) = r {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    }
    Ok(Some(Pending { file, latest }))
}

enum ApplyError {
    /// The file failed verification (and was deleted): this update is gone.
    Rejected(String),
    /// The update is still good; only starting it failed.
    Failed(String),
}

/// Locks and verifies the setup (it waited in %TEMP%), clears its folder, starts it detached.
fn run_setup(p: &Pending, relaunch: bool) -> Result<(), ApplyError> {
    use std::os::windows::process::CommandExt;
    let lock = lock_and_verify(&p.file, &p.latest, PUBKEY).map_err(|e| {
        let _ = std::fs::remove_file(&p.file);
        ApplyError::Rejected(failed(BAD_SIGNATURE, e))
    })?;
    let dir = p.file.parent().ok_or_else(|| ApplyError::Failed(failed(START_FAILED, "the update has no folder")))?;
    clear_dir_except(dir, &p.file).map_err(|e| ApplyError::Failed(failed(START_FAILED, e)))?;
    std::process::Command::new(&p.file)
        .args(setup_args(relaunch))
        .current_dir(std::env::temp_dir())
        .creation_flags(0x0000_0008 | 0x0000_0200) // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        .spawn()
        .map_err(|e| ApplyError::Failed(failed(START_FAILED, e)))?;
    drop(lock); // held until the setup process exists
    Ok(())
}

/// "Later": the app is quitting, so install the waiting update now (unless something blocks it).
/// The setup closes when done instead of starting Doki again.
pub fn apply_on_exit(app: &AppHandle) {
    let blocked = blocked(app).is_some();
    let u = app.state::<Updater>();
    let Some(p) = u.pending.lock().ok().and_then(|mut g| take_for_apply(&mut g, blocked, &u.applied)) else { return };
    let _ = run_setup(&p, false); // failures are logged inside
}

#[tauri::command]
pub fn update_status(updater: State<Updater>) -> Result<Status, String> {
    updater.status.lock().map(|s| s.clone()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_check(app: AppHandle) {
    check_in_background(app);
}

/// "Later" for `version`: no banner for it for the rest of this session.
#[tauri::command]
pub fn update_later(app: AppHandle, version: String) -> Result<(), String> {
    let u = app.state::<Updater>();
    *u.later.lock().map_err(|e| e.to_string())? = Some(version);
    let s = u.status.lock().map_err(|e| e.to_string())?.clone();
    publish(&app, s);
    Ok(())
}

/// "Restart to update": starts the setup and quits; the setup starts Doki again.
/// Off the main thread: verifying reads the whole setup.
#[tauri::command]
pub async fn update_apply(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || apply_now(&app)).await.map_err(|e| e.to_string())?
}

fn apply_now(app: &AppHandle) -> Result<(), String> {
    if let Some(why) = blocked(app) {
        return Err(why.into());
    }
    let u = app.state::<Updater>();
    let p = u.pending.lock().ok().and_then(|mut g| take_for_apply(&mut g, false, &u.applied)).ok_or("No update is ready.")?;
    match run_setup(&p, true) {
        Ok(()) => {
            app.exit(0);
            Ok(())
        }
        Err(ApplyError::Failed(e)) => {
            // Still a good update: keep offering it.
            if let Ok(mut g) = u.pending.lock() {
                *g = Some(p);
            }
            u.applied.store(false, Ordering::SeqCst);
            Err(e)
        }
        Err(ApplyError::Rejected(e)) => {
            u.applied.store(false, Ordering::SeqCst);
            set_status(app, "error", None, Some(e.clone())); // hides the banner
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(parse_version("v1.3.1"), Some([1, 3, 1]));
        assert!(is_newer("1.3.1", "1.3.0"));
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(is_newer("v2.0.0", "1.99.99"));
        assert!(!is_newer("1.3.0", "1.3.0"));
        assert!(!is_newer("1.2.9", "1.3.0"));
        // Prereleases and junk are never offered.
        assert!(!is_newer("1.4.0-beta.1", "1.3.0"));
        assert!(!is_newer("1.4", "1.3.0"));
        assert!(!is_newer("1.4.0.1", "1.3.0"));
        assert!(!is_newer("", "1.3.0"));
    }

    const FULL: &str = r#"{"version":"1.3.1","notes":"Fixes","setup":"Doki-Launcher-Setup-1.3.1.exe","sha256":"ab","signature":"cd"}"#;

    #[test]
    fn latest_json_parses_with_extra_and_missing_optional_fields() {
        let l = parse_latest(FULL.as_bytes()).unwrap();
        assert_eq!(l.version, "1.3.1");
        assert_eq!(l.setup, "Doki-Launcher-Setup-1.3.1.exe");
        let extra = r#"{"version":"1.3.1","setup":"a.exe","sha256":"ab","signature":"cd","future":[1,2]}"#;
        assert_eq!(parse_latest(extra.as_bytes()).unwrap().notes, "");
        // Written by Notepad or PowerShell 5: a UTF-8 BOM in front.
        assert_eq!(parse_latest(format!("\u{feff}{FULL}").as_bytes()).unwrap().version, "1.3.1");
    }

    #[test]
    fn latest_json_rejects_missing_fields_and_unsafe_names() {
        assert!(parse_latest(br#"{"version":"1.3.1","setup":"a.exe","sha256":"ab"}"#).is_err());
        assert!(parse_latest(b"not json").is_err());
        for bad in [r"..\\evil.exe", "dir/a.exe", "C:a.exe", "a.msi", ""] {
            let j = format!(r#"{{"version":"1","setup":"{bad}","sha256":"a","signature":"b"}}"#);
            assert!(parse_latest(j.as_bytes()).is_err(), "{bad}");
        }
    }

    const SETUP: &str = "Doki-Launcher-Setup-1.3.1.exe";

    fn b64(b: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(b)
    }

    /// A latest.json for `bytes`, signed by the test key [7; 32].
    fn signed(bytes: &[u8], version: &str) -> (LatestJson, String) {
        let key = SigningKey::from_bytes(&[7; 32]);
        let sha256 = format!("{:x}", Sha256::digest(bytes));
        let signature = b64(&key.sign(&signed_message(version, SETUP, &sha256)).to_bytes());
        let l = LatestJson { version: version.into(), notes: String::new(), setup: SETUP.into(), sha256, signature };
        (l, b64(&key.verifying_key().to_bytes()))
    }

    #[test]
    fn signed_message_binds_version_name_and_checksum() {
        assert_eq!(signed_message("1.3.1", "a.exe", "ab"), b"doki-update-v1\n1.3.1\na.exe\nab".to_vec());
    }

    #[test]
    fn verify_accepts_a_good_signature() {
        let (l, pk) = signed(b"SETUP", "1.3.1");
        assert_eq!(verify(b"SETUP", &l, &pk), Ok(()));
        let upper = LatestJson { sha256: l.sha256.to_uppercase(), ..l };
        assert_eq!(verify(b"SETUP", &upper, &pk), Ok(()));
    }

    #[test]
    fn verify_rejects_tampering() {
        let (l, pk) = signed(b"SETUP", "1.3.1");
        // Wrong file for the checksum.
        assert!(verify(b"EVIL", &l, &pk).is_err());
        // An old signed setup re-labelled as a newer version (downgrade).
        let (old, _) = signed(b"OLD", "1.2.0");
        assert!(verify(b"OLD", &LatestJson { version: "9.9.9".into(), ..old.clone() }, &pk).is_err());
        assert!(verify(b"OLD", &LatestJson { setup: "Other.exe".into(), ..old }, &pk).is_err());
        // Checksum matches the file, but the signature is for another file.
        let (evil, _) = signed(b"EVIL", "1.3.1");
        assert!(verify(b"EVIL", &LatestJson { signature: l.signature.clone(), ..evil.clone() }, &pk).is_err());
        // Signed by another key.
        let other = b64(&SigningKey::from_bytes(&[9; 32]).verifying_key().to_bytes());
        assert!(verify(b"EVIL", &evil, &other).is_err());
        // Garbage signature or key.
        assert!(verify(b"SETUP", &LatestJson { signature: "!!".into(), ..l.clone() }, &pk).is_err());
        assert!(verify(b"SETUP", &l, "").is_err());
    }

    #[test]
    fn compiled_public_key_is_valid() {
        let k = base64::engine::general_purpose::STANDARD.decode(PUBKEY.trim()).unwrap();
        assert!(VerifyingKey::from_bytes(&k.try_into().unwrap()).is_ok());
    }

    #[test]
    fn capped_copy_refuses_oversized_downloads() {
        let mut out = vec![];
        assert!(copy_capped(&b"12345"[..], &mut out, 5, DOWNLOAD_FAILED).is_ok());
        assert_eq!(copy_capped(&b"123456"[..], &mut vec![], 5, DOWNLOAD_FAILED), Err(DOWNLOAD_FAILED.into()));
        assert_eq!(out, b"12345");
    }

    #[test]
    fn no_release_yet_is_up_to_date_and_failures_are_short() {
        assert_eq!(latest_status(200), Ok(true));
        assert_eq!(latest_status(404), Ok(false));
        for code in [403, 500, 503] {
            assert_eq!(latest_status(code), Err(CHECK_FAILED.into()));
        }
    }

    #[test]
    fn network_errors_map_to_the_short_text() {
        let client = reqwest::blocking::Client::new();
        // Port 1 on localhost refuses the connection.
        assert_eq!(get(&client, "http://127.0.0.1:1/", CHECK_FAILED).err(), Some(CHECK_FAILED.into()));
    }

    #[test]
    fn later_closes_the_setup_restart_relaunches() {
        assert_eq!(setup_args(true), ["--update"]);
        assert_eq!(setup_args(false), ["--update", "--no-launch"]);
    }

    #[test]
    fn update_waits_while_blocked_and_applies_only_once() {
        let p = Pending { file: "x.exe".into(), latest: parse_latest(FULL.as_bytes()).unwrap() };
        let applied = AtomicBool::new(false);
        let mut pending = Some(p.clone());
        // A game or Minecraft work running: kept for later.
        assert_eq!(take_for_apply(&mut pending, true, &applied), None);
        assert_eq!(pending.as_ref(), Some(&p));
        assert!(!applied.load(Ordering::SeqCst));
        assert_eq!(take_for_apply(&mut pending, false, &applied), Some(p.clone()));
        assert_eq!(pending, None);
        // Restart ran a setup: the exit path must not start a second one.
        pending = Some(p);
        assert_eq!(take_for_apply(&mut pending, false, &applied), None);
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("doki-upd-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_the_setup_is_left_beside_it() {
        let d = scratch("clear");
        let keep = d.join(SETUP);
        std::fs::write(&keep, b"SETUP").unwrap();
        std::fs::write(d.join("version.dll"), b"planted").unwrap();
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("sub").join("x.dll"), b"planted").unwrap();
        clear_dir_except(&d, &keep).unwrap();
        let left: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().path()).collect();
        assert_eq!(left, [keep]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn verified_setup_stays_locked_until_released() {
        let d = scratch("lock");
        let file = d.join(SETUP);
        std::fs::write(&file, b"SETUP").unwrap();
        let (l, pk) = signed(b"SETUP", "1.3.1");
        let lock = lock_and_verify(&file, &l, &pk).unwrap();
        assert!(std::fs::write(&file, b"EVIL").is_err(), "no swap while locked");
        assert!(std::fs::remove_file(&file).is_err(), "no delete while locked");
        assert!(std::fs::read(&file).is_ok(), "still runnable");
        drop(lock);
        std::fs::write(&file, b"EVIL").unwrap();
        assert!(lock_and_verify(&file, &l, &pk).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}