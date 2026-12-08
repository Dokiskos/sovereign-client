//! Clips by voice: while clips record, the default microphone is heard on this PC by Vosk
//! (Apache-2.0), limited to the user's phrases; saying one saves a clip of its length.
//! Vosk and its small English model are downloaded on first use (pinned SHA-256) and loaded at
//! run time, so the app links nothing of it. No sound leaves the PC.

use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use aurum_library::ClipPhrase;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

use crate::clips::{data_dir, fetch, save_and_tell};

const LIB_URL: &str = "https://github.com/alphacep/vosk-api/releases/download/v0.3.45/vosk-win64-0.3.45.zip";
const LIB_SHA256: &str = "f1dcc9cca460630f81ea8f71794f69c80bed6556d2a4e6237b5785e1d2dff34b";
const MODEL_URL: &str = "https://alphacephei.com/vosk/models/vosk-model-small-en-us-0.15.zip";
const MODEL_SHA256: &str = "30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498";
/// Vosk hears 16 kHz mono.
const RATE: usize = 16_000;

/// The microphone is open now (for the app's indicator).
static LISTENING: AtomicBool = AtomicBool::new(false);

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("vosk"))
}

pub fn ready(app: &AppHandle) -> bool {
    dir(app).is_ok_and(|d| d.join("libvosk.dll").is_file() && d.join("model").join("README").is_file())
}

#[tauri::command]
pub fn voice_ready(app: AppHandle) -> bool {
    ready(&app)
}

#[tauri::command]
pub fn voice_listening() -> bool {
    LISTENING.load(Ordering::Relaxed)
}

#[tauri::command]
pub async fn voice_install(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || install(&app)).await.map_err(|e| e.to_string())?
}

static INSTALL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn install(app: &AppHandle) -> Result<(), String> {
    let _one = INSTALL.lock().unwrap_or_else(|e| e.into_inner());
    if ready(app) {
        return Ok(());
    }
    let d = dir(app)?;
    let lib = fetch(app, LIB_URL, "voice-progress")?;
    unzip(&lib, LIB_SHA256, "vosk-win64-0.3.45/", &d, |n| n.ends_with(".dll"))?;
    let model = fetch(app, MODEL_URL, "voice-progress")?;
    // README last: its presence is what "installed" means.
    unzip(&model, MODEL_SHA256, "vosk-model-small-en-us-0.15/", &d.join("model"), |n| !n.ends_with("README"))?;
    unzip(&model, MODEL_SHA256, "vosk-model-small-en-us-0.15/", &d.join("model"), |n| n.ends_with("README"))
}

/// Checks the pinned hash, then writes the files under `prefix` that `keep` takes into `to`
/// (each through a temp name, so a half file never counts).
fn unzip(zip: &[u8], sha: &str, prefix: &str, to: &Path, keep: impl Fn(&str) -> bool) -> Result<(), String> {
    if format!("{:x}", Sha256::digest(zip)) != sha {
        return Err("Voice download is damaged".into());
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = f.name().strip_prefix(prefix).map(str::to_string) else { continue };
        // enclosed_name: no "..", so nothing lands outside `to`
        if f.is_dir() || rel.is_empty() || !keep(&rel) || f.enclosed_name().is_none() {
            continue;
        }
        let out = to.join(&rel);
        std::fs::create_dir_all(out.parent().ok_or("bad path")?).map_err(|e| e.to_string())?;
        let mut data = Vec::new();
        f.read_to_end(&mut data).map_err(|e| e.to_string())?;
        let tmp = out.with_extension("part");
        std::fs::write(&tmp, &data).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The phrase as Vosk's words: lower case, letters, digits and apostrophes, single spaces.
pub fn normalize(s: &str) -> String {
    let s: String = s.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The grammar Vosk listens for: the phrases, and "[unk]" for everything else.
fn grammar(phrases: &[ClipPhrase]) -> String {
    let mut words: Vec<String> = phrases.iter().map(|p| normalize(&p.phrase)).filter(|p| !p.is_empty()).collect();
    words.push("[unk]".into());
    serde_json::to_string(&words).unwrap_or_default()
}

/// The length of the phrase Vosk's final result `json` holds, if it is one of `phrases`.
fn heard(json: &str, phrases: &[ClipPhrase]) -> Option<u32> {
    let text = serde_json::from_str::<serde_json::Value>(json).ok()?["text"].as_str().map(normalize)?;
    phrases.iter().find(|p| !text.is_empty() && normalize(&p.phrase) == text).map(|p| p.seconds.clamp(10, 1200))
}

// ---- libvosk, loaded at run time ----

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
}

type ModelNew = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type RecNewGrm = unsafe extern "C" fn(*mut c_void, f32, *const c_char) -> *mut c_void;
type Accept = unsafe extern "C" fn(*mut c_void, *const i16, c_int) -> c_int;
type Result_ = unsafe extern "C" fn(*mut c_void) -> *const c_char;
type Free = unsafe extern "C" fn(*mut c_void);
type LogLevel = unsafe extern "C" fn(c_int);

/// A recognizer for a fixed list of phrases. The library stays loaded for the app's life.
pub struct Recognizer {
    model: *mut c_void,
    rec: *mut c_void,
    accept: Accept,
    result: Result_,
    rec_free: Free,
    model_free: Free,
}

// Used by one thread at a time.
unsafe impl Send for Recognizer {}

impl Recognizer {
    pub fn new(dir: &Path, phrases: &[ClipPhrase]) -> Result<Recognizer, String> {
        use std::os::windows::ffi::OsStrExt;
        let dll: Vec<u16> = dir.join("libvosk.dll").as_os_str().encode_wide().chain([0]).collect();
        // LOAD_WITH_ALTERED_SEARCH_PATH: its libstdc++ and friends come from the same folder.
        let lib = unsafe { LoadLibraryExW(dll.as_ptr(), std::ptr::null_mut(), 0x8) };
        if lib.is_null() {
            return Err("Voice recognition could not be loaded".into());
        }
        let sym = |name: &str| -> Result<*mut c_void, String> {
            let c = CString::new(name).map_err(|e| e.to_string())?;
            let p = unsafe { GetProcAddress(lib, c.as_ptr()) };
            if p.is_null() { Err(format!("libvosk has no {name}")) } else { Ok(p) }
        };
        unsafe {
            let log: LogLevel = std::mem::transmute(sym("vosk_set_log_level")?);
            let model_new: ModelNew = std::mem::transmute(sym("vosk_model_new")?);
            let rec_new: RecNewGrm = std::mem::transmute(sym("vosk_recognizer_new_grm")?);
            let mut r = Recognizer {
                model: std::ptr::null_mut(),
                rec: std::ptr::null_mut(),
                accept: std::mem::transmute(sym("vosk_recognizer_accept_waveform_s")?),
                result: std::mem::transmute(sym("vosk_recognizer_result")?),
                rec_free: std::mem::transmute(sym("vosk_recognizer_free")?),
                model_free: std::mem::transmute(sym("vosk_model_free")?),
            };
            log(-1);
            let path = CString::new(dir.join("model").to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
            r.model = model_new(path.as_ptr());
            if r.model.is_null() {
                return Err("The voice model could not be loaded".into());
            }
            let g = CString::new(grammar(phrases)).map_err(|e| e.to_string())?;
            r.rec = rec_new(r.model, RATE as f32, g.as_ptr());
            if r.rec.is_null() {
                return Err("Voice recognition could not start".into()); // drop frees the model
            }
            Ok(r)
        }
    }

    /// Feeds 16 kHz mono samples; at the end of an utterance returns Vosk's result JSON.
    pub fn feed(&mut self, pcm: &[i16]) -> Option<String> {
        unsafe {
            if (self.accept)(self.rec, pcm.as_ptr(), pcm.len() as c_int) == 1 {
                Some(CStr::from_ptr((self.result)(self.rec)).to_string_lossy().into_owned())
            } else {
                None
            }
        }
    }
}

impl Drop for Recognizer {
    fn drop(&mut self) {
        unsafe {
            if !self.rec.is_null() {
                (self.rec_free)(self.rec);
            }
            if !self.model.is_null() {
                (self.model_free)(self.model);
            }
        }
    }
}

/// Listens on its own thread until `stop`: the default microphone, through Vosk.
pub fn listen(app: AppHandle, phrases: Vec<ClipPhrase>, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        if let Err(e) = run(&app, &phrases, &stop) {
            log::warn!("voice: {e}");
            let _ = app.emit("clip-error", e);
        }
        LISTENING.store(false, Ordering::Relaxed);
        let _ = app.emit("clip-mic", false);
    });
}

fn run(app: &AppHandle, phrases: &[ClipPhrase], stop: &AtomicBool) -> Result<(), String> {
    use wasapi::*;
    let mut rec = Recognizer::new(&dir(app)?, phrases)?;
    let _ = initialize_mta();
    let device = DeviceEnumerator::new().and_then(|d| d.get_default_device(Direction::Capture)).map_err(|_| "No microphone")?;
    let mut client = device.get_iaudioclient().map_err(|e| e.to_string())?;
    let format = WaveFormat::new(16, 16, SampleType::Int, RATE, 1, None);
    let mode = StreamMode::PollingShared { autoconvert: true, buffer_duration_hns: 2_000_000 };
    client.initialize_client(&format, Direction::Capture, mode, None).map_err(|e| e.to_string())?;
    let cap = client.get_audiocaptureclient().map_err(|e| e.to_string())?;
    client.start_stream().map_err(|e| e.to_string())?;
    LISTENING.store(true, Ordering::Relaxed);
    let _ = app.emit("clip-mic", true);
    log::info!("voice: listening for {}", grammar(phrases));
    let mut q: VecDeque<u8> = VecDeque::new();
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(50));
        while let Ok(Some(n)) = cap.get_next_packet_size() {
            if n == 0 || cap.read_from_device_to_deque(&mut q).is_err() {
                break;
            }
        }
        let bytes: Vec<u8> = q.drain(..q.len() & !1).collect();
        let pcm: Vec<i16> = bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        if pcm.is_empty() {
            continue;
        }
        if let Some(secs) = rec.feed(&pcm).and_then(|j| heard(&j, phrases)) {
            log::info!("voice: heard a phrase, saving {secs} s");
            save_and_tell(app, secs);
        }
    }
    let _ = client.stop_stream();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(phrase: &str, seconds: u32) -> ClipPhrase {
        ClipPhrase { phrase: phrase.into(), seconds }
    }

    #[test]
    fn phrases_normalize_and_match() {
        assert_eq!(normalize("  Clip, THAT! "), "clip that");
        let ps = [p("Clip that", 30), p("save the last five", 300)];
        assert_eq!(grammar(&ps), r#"["clip that","save the last five","[unk]"]"#);
        assert_eq!(heard(r#"{"text" : "clip that"}"#, &ps), Some(30));
        assert_eq!(heard(r#"{"text" : "save the last five"}"#, &ps), Some(300));
        assert_eq!(heard(r#"{"text" : "clip"}"#, &ps), None);
        assert_eq!(heard(r#"{"text" : ""}"#, &ps), None);
        assert_eq!(heard("not json", &ps), None);
    }

    /// Real recognition: `VOSK_DIR` holds libvosk.dll and model\, `VOSK_WAV` 16 kHz mono 16-bit
    /// speech of "clip that" (e.g. from Windows' speech synthesizer).
    #[test]
    #[ignore]
    fn vosk_hears_clip_that() {
        let dir = PathBuf::from(std::env::var("VOSK_DIR").unwrap());
        let wav = std::fs::read(std::env::var("VOSK_WAV").unwrap()).unwrap();
        let pcm: Vec<i16> = wav[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let ps = [p("clip that", 30), p("save the last five", 300)];
        let mut rec = Recognizer::new(&dir, &ps).unwrap();
        let mut got = None;
        for chunk in pcm.chunks(800).chain(std::iter::once(&[0i16; 16000][..])) {
            if let Some(j) = rec.feed(chunk) {
                got = got.or(heard(&j, &ps));
            }
        }
        assert_eq!(got, Some(30));
    }
}
