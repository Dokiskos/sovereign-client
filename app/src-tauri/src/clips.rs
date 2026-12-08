//! Clips (instant replay): while a game launched here runs (or always, or while a chosen app
//! runs), ffmpeg keeps the screen (Desktop
//! Duplication, encoded on the GPU) and the system sound as 2-second pieces in a folder that wraps
//! around; the hotkey joins the newest pieces into an MP4 without encoding again.
//! ffmpeg is downloaded on first use (pinned version and SHA-256) and runs as its own program with its license.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use aurum_library::ClipSettings;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::commands::SharedState;

const URL: &str = "https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip";
const SHA256: &str = "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd";
/// (path in the zip, name on disk); the exe last, its presence is what "installed" means.
const FILES: [(&str, &str); 2] = [
    ("ffmpeg-9.1-essentials_build/LICENSE", "LICENSE.txt"),
    ("ffmpeg-9.1-essentials_build/bin/ffmpeg.exe", "ffmpeg.exe"),
];
/// Seconds per buffered piece; a clip is up to one piece longer than set.
const PIECE: u32 = 2;
const RATE: u64 = 48_000;
/// Bytes per audio frame: 2 channels of f32.
const FRAME: usize = 8;

/// The recorder and what the user plays now; only `supervise`'s thread starts or stops recording.
#[derive(Default)]
pub struct Clips {
    rec: Mutex<Option<Recorder>>,
    /// Name of the game launched from Sovereign that runs now.
    game: Mutex<Option<String>>,
}

struct Recorder {
    app: AppHandle,
    ffmpeg: Child,
    stop: Arc<AtomicBool>,
    pieces: PathBuf,
    /// What is recorded (the clip's name) and the settings it was started with.
    want: Want,
    hotkeys: Vec<Shortcut>,
    out_dir: PathBuf,
}

impl Drop for Recorder {
    fn drop(&mut self) {
        for k in &self.hotkeys {
            let _ = self.app.global_shortcut().unregister(*k);
        }
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.ffmpeg.kill();
        let _ = self.ffmpeg.wait();
        let _ = std::fs::remove_dir_all(&self.pieces);
    }
}

pub(crate) fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let s = app.state::<SharedState>();
    let s = s.lock().map_err(|e| e.to_string())?;
    Ok(s.data_dir.clone())
}

fn ffmpeg_exe(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("ffmpeg").join("ffmpeg.exe"))
}

fn settings(app: &AppHandle) -> Result<ClipSettings, String> {
    let s = app.state::<SharedState>();
    let s = s.lock().map_err(|e| e.to_string())?;
    Ok(s.store.clips.clone())
}

/// The clips folder: the chosen one, else Videos\Sovereign Client.
pub fn out_dir(app: &AppHandle, c: &ClipSettings) -> Result<PathBuf, String> {
    match &c.dir {
        Some(d) => Ok(d.clone()),
        None => Ok(app.path().video_dir().map_err(|e| e.to_string())?.join("Sovereign Client")),
    }
}

pub fn game_started(app: &AppHandle, name: String) {
    *app.state::<Clips>().game.lock().unwrap_or_else(|e| e.into_inner()) = Some(name);
}

pub fn game_ended(app: &AppHandle) {
    *app.state::<Clips>().game.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// (clip name, settings): recording runs while this stays the same.
type Want = (String, ClipSettings);

/// What should be recorded now, by the clip source: the game launched here, the whole screen,
/// or the chosen app while it runs.
fn wanted(c: &ClipSettings, game: Option<String>, mut app_running: impl FnMut(&str) -> bool) -> Option<String> {
    if !c.enabled {
        return None;
    }
    match c.source.as_str() {
        "screen" => Some("Screen".into()),
        "app" => {
            let exe = c.app.as_ref()?.file_name()?.to_str()?;
            app_running(exe).then(|| Path::new(exe).file_stem().map_or(exe.into(), |s| s.to_string_lossy().into_owned()))
        }
        _ => game,
    }
}

/// Every 2 s: starts, restarts (settings changed) or stops the recorder to match `wanted`.
/// A start that failed is not tried again until what is wanted changes.
pub fn supervise(app: AppHandle) {
    std::thread::spawn(move || {
        let mut procs = sysinfo::System::new();
        let mut failed: Option<Want> = None;
        loop {
            let Ok(c) = settings(&app) else { return };
            let game = app.state::<Clips>().game.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let label = wanted(&c, game, |exe| {
                procs.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
                procs.processes().values().any(|p| p.name().to_string_lossy().eq_ignore_ascii_case(exe))
            });
            let want = label.map(|l| (l, c));
            let clips = app.state::<Clips>();
            let mut slot = clips.rec.lock().unwrap_or_else(|e| e.into_inner());
            // ffmpeg ended by itself (e.g. the screen mode changed): start again.
            let alive = slot.as_mut().is_some_and(|r| matches!(r.ffmpeg.try_wait(), Ok(None)));
            if !alive || slot.as_ref().map(|r| &r.want) != want.as_ref() {
                *slot = None; // frees the hotkey first
                if let Some(w) = want.filter(|w| failed.as_ref() != Some(w)) {
                    match Recorder::start(&app, w.clone()) {
                        Ok(rec) => {
                            *slot = Some(rec);
                            failed = None;
                        }
                        Err(e) => {
                            log::warn!("clips: not recording: {e}");
                            let _ = app.emit("clip-error", e);
                            failed = Some(w);
                        }
                    }
                }
            }
            drop(slot);
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

/// On quit: ffmpeg would outlive the app. Skipped if a start holds the recorder right now.
pub fn stop_on_exit(app: &AppHandle) {
    if let Ok(mut rec) = app.state::<Clips>().rec.try_lock() {
        rec.take();
    }
}

/// An H.264 encoder and the filter that hands it the captured frames.
struct Encoder {
    codec: &'static str,
    filter: Option<&'static str>,
}

/// Best first: frames stay on the GPU for NVENC and AMF; Media Foundation is the fallback.
const ENCODERS: [Encoder; 4] = [
    Encoder { codec: "h264_nvenc", filter: None },
    Encoder { codec: "h264_amf", filter: None },
    Encoder { codec: "h264_qsv", filter: Some("hwmap=derive_device=qsv,format=qsv") },
    Encoder { codec: "h264_mf", filter: Some("hwdownload,format=bgra,format=nv12") },
];

/// Index of the first encoder that works on this PC, found once per run.
static ENCODER: Mutex<Option<usize>> = Mutex::new(None);

fn command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS: the game comes first.
        cmd.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    cmd
}

fn encoder(exe: &Path) -> Result<&'static Encoder, String> {
    let mut found = ENCODER.lock().unwrap_or_else(|e| e.into_inner());
    if found.is_none() {
        *found = ENCODERS.iter().position(|e| {
            let mut cmd = command(exe);
            cmd.args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "ddagrab=framerate=30"]);
            if let Some(f) = e.filter {
                cmd.args(["-vf", f]);
            }
            cmd.args(["-c:v", e.codec, "-frames:v", "5", "-f", "null", "-"]);
            let ok = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
            log::info!("clips: {} {}", e.codec, if ok { "works" } else { "does not work" });
            ok
        });
    }
    found.map(|i| &ENCODERS[i]).ok_or_else(|| "No video encoder works on this PC".into())
}

/// Each key's shortcut and seconds (10 s to 20 min). Errs on a bad or repeated hotkey, or none.
pub fn keys(c: &ClipSettings) -> Result<Vec<(Shortcut, u32)>, String> {
    let mut out: Vec<(Shortcut, u32)> = Vec::new();
    for k in &c.keys {
        let s: Shortcut = k.hotkey.parse().map_err(|e| format!("Hotkey {}: {e}", k.hotkey))?;
        if out.iter().any(|(o, _)| o.id() == s.id()) {
            return Err(format!("{} is used twice", k.hotkey));
        }
        out.push((s, k.seconds.clamp(10, 1200)));
    }
    if out.is_empty() {
        return Err("Add a clip key".into());
    }
    Ok(out)
}

/// (frames per second, bits per second) for a quality name.
fn quality(q: &str) -> (u32, &'static str) {
    match q {
        "low" => (30, "8M"),
        "high" => (60, "30M"),
        _ => (60, "15M"),
    }
}

impl Recorder {
    fn start(app: &AppHandle, want: Want) -> Result<Recorder, String> {
        let c = &want.1.clone();
        let exe = ffmpeg_exe(app)?;
        if !exe.is_file() {
            return Err("ffmpeg is not installed".into());
        }
        let keys = keys(c)?;
        let enc = encoder(&exe)?;
        // The buffer keeps what the longest key needs.
        let seconds = keys.iter().map(|k| k.1).max().unwrap_or(30);
        let pieces = data_dir(app)?.join("clip-buffer");
        let _ = std::fs::remove_dir_all(&pieces);
        std::fs::create_dir_all(&pieces).map_err(|e| e.to_string())?;
        let (fps, bitrate) = quality(&c.quality);
        let mut cmd = command(&exe);
        cmd.args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("ddagrab=framerate={fps}"))
            .args(["-f", "f32le", "-ar", &RATE.to_string(), "-ac", "2", "-i", "pipe:0", "-map", "0:v", "-map", "1:a"]);
        if let Some(f) = enc.filter {
            cmd.args(["-vf", f]);
        }
        // A keyframe every second, so every piece starts with one.
        cmd.args(["-c:v", enc.codec, "-b:v", bitrate, "-maxrate", bitrate, "-g", &fps.to_string()])
            .args(["-c:a", "aac", "-b:a", "160k", "-f", "segment", "-segment_format", "mpegts"])
            .args(["-segment_time", &PIECE.to_string(), "-segment_wrap", &(seconds / PIECE + 4).to_string()])
            .arg(pieces.join("%03d.ts"));
        let log = std::fs::File::create(pieces.join("ffmpeg.log")).map_err(|e| e.to_string())?;
        let mut ffmpeg = cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(log).spawn().map_err(|e| e.to_string())?;
        let stdin = ffmpeg.stdin.take().ok_or("ffmpeg has no input")?;
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let mic = c.mic;
        std::thread::spawn(move || pump_audio(stdin, &s, mic));
        if c.voice && crate::voice::ready(app) {
            crate::voice::listen(app.clone(), c.phrases.clone(), stop.clone());
        }
        let out_dir = out_dir(app, c)?;
        // Built first: if a hotkey fails, dropping it unregisters the ones already taken.
        let rec = Recorder { app: app.clone(), ffmpeg, stop, pieces, want, hotkeys: keys.iter().map(|k| k.0).collect(), out_dir };
        // Each on its own: a key another program holds is skipped, the others still work.
        let mut taken = Vec::new();
        for ((shortcut, secs), k) in keys.iter().copied().zip(&c.keys) {
            let ok = app.global_shortcut().on_shortcut(shortcut, move |app, _, e| {
                if e.state == ShortcutState::Pressed {
                    save_and_tell(app, secs);
                }
            });
            if let Err(e) = ok {
                log::warn!("clips: {} not registered: {e}", k.hotkey);
                taken.push(k.hotkey.clone());
            }
        }
        if taken.len() == keys.len() {
            return Err(format!("Another program uses {}", taken.join(", ")));
        }
        if !taken.is_empty() {
            let _ = app.emit("clip-error", format!("Another program uses {}", taken.join(", ")));
        }
        log::info!("clips: recording {} for {seconds} s with {}", rec.want.0, enc.codec);
        Ok(rec)
    }
}

/// Saves the last `secs` seconds off the caller's thread, then chimes, shows the toast and tells the app.
pub fn save_and_tell(app: &AppHandle, secs: u32) {
    let app = app.clone();
    std::thread::spawn(move || match save(&app, secs) {
        Ok(p) => {
            chime_if_on(&app);
            toast(&app, &p);
            let _ = app.emit("clip-saved", p);
        }
        Err(e) => {
            log::warn!("clips: not saved: {e}");
            let _ = app.emit("clip-error", e);
        }
    });
}

/// Feeds the default output device's sound (loopback) to ffmpeg, paced to the clock: silence
/// fills the gaps (Windows sends nothing while nothing plays) and a lead over 100 ms is dropped,
/// so the sound stays in step with the screen. With no device it sends silence.
/// With `mic`, the default microphone is mixed in.
fn pump_audio(mut out: ChildStdin, stop: &AtomicBool, mic: bool) {
    use wasapi::Direction;
    let capture = open(Direction::Render).map_err(|e| log::warn!("clips: no sound: {e}")).ok();
    let mic = if mic { open(Direction::Capture).map_err(|e| log::warn!("clips: no microphone: {e}")).ok() } else { None };
    let start = Instant::now();
    let mut sent: u64 = 0;
    let mut q: VecDeque<u8> = VecDeque::new();
    let mut mq: VecDeque<u8> = VecDeque::new();
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(10));
        for ((_, cap), q) in [(&capture, &mut q), (&mic, &mut mq)].into_iter().filter_map(|(c, q)| Some((c.as_ref()?, q))) {
            while let Ok(Some(n)) = cap.get_next_packet_size() {
                if n == 0 || cap.read_from_device_to_deque(q).is_err() {
                    break;
                }
            }
        }
        let due = start.elapsed().as_millis() as u64 * RATE / 1000;
        let have = sent + (q.len() / FRAME) as u64;
        if have + RATE / 20 < due {
            q.resize(q.len() + (due - have - RATE / 100) as usize * FRAME, 0);
        } else if have > due + RATE / 10 {
            q.drain(..((have - due) as usize * FRAME).min(q.len()));
        }
        let mixed = mix(q.make_contiguous(), &mut mq);
        if out.write_all(&mixed).is_err() {
            return; // ffmpeg ended
        }
        sent += (q.len() / FRAME) as u64;
        q.clear();
    }
}

/// Adds the microphone's oldest samples onto the system sound (both f32 stereo), clipped to ±1.
/// shortcut: the mic's own clock is not matched; a lead over 200 ms is dropped and a lag is a
/// moment of no mic, which is fine for voice, revisit if music through a mic needs to be exact.
fn mix(sys: &[u8], mic: &mut VecDeque<u8>) -> Vec<u8> {
    let keep = RATE as usize / 5 * FRAME;
    if mic.len() > sys.len() + keep {
        mic.drain(..mic.len() - sys.len() - keep);
    }
    let take = (sys.len().min(mic.len()) / 4) * 4;
    let m: Vec<u8> = mic.drain(..take).collect();
    let mut out = sys.to_vec();
    for (o, m) in out.chunks_exact_mut(4).zip(m.chunks_exact(4)) {
        let v = f32::from_le_bytes([o[0], o[1], o[2], o[3]]) + f32::from_le_bytes([m[0], m[1], m[2], m[3]]);
        o.copy_from_slice(&v.clamp(-1.0, 1.0).to_le_bytes());
    }
    out
}

/// A shared 48 kHz f32 stereo capture: of what plays (Render, as loopback) or of the microphone.
fn open(device: wasapi::Direction) -> Result<(wasapi::AudioClient, wasapi::AudioCaptureClient), String> {
    use wasapi::*;
    let _ = initialize_mta();
    let device = DeviceEnumerator::new().and_then(|d| d.get_default_device(device)).map_err(|e| e.to_string())?;
    let mut client = device.get_iaudioclient().map_err(|e| e.to_string())?;
    let format = WaveFormat::new(32, 32, SampleType::Float, RATE as usize, 2, None);
    let mode = StreamMode::PollingShared { autoconvert: true, buffer_duration_hns: 2_000_000 };
    client.initialize_client(&format, Direction::Capture, mode, None).map_err(|e| e.to_string())?;
    let cap = client.get_audiocaptureclient().map_err(|e| e.to_string())?;
    client.start_stream().map_err(|e| e.to_string())?;
    Ok((client, cap))
}

/// The newest `count` pieces (oldest first); the newest is the one still being written.
fn newest(mut pieces: Vec<(SystemTime, PathBuf)>, count: usize) -> Vec<PathBuf> {
    pieces.sort();
    let skip = pieces.len().saturating_sub(count);
    pieces.into_iter().skip(skip).map(|(_, p)| p).collect()
}

/// A concat list line; the demuxer reads quotes with `'\''`.
fn concat_line(p: &Path) -> String {
    format!("file '{}'\n", p.to_string_lossy().replace('\\', "/").replace('\'', "'\\''"))
}

/// A file name from a game name: Windows' reserved characters go.
pub fn file_name(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c)).collect();
    let s = s.trim().trim_end_matches('.').trim();
    if s.is_empty() { "Clip".into() } else { s.into() }
}

fn save(app: &AppHandle, seconds: u32) -> Result<String, String> {
    let (exe, pieces, game, out_dir) = {
        let clips = app.state::<Clips>();
        let rec = clips.rec.lock().unwrap_or_else(|e| e.into_inner());
        let r = rec.as_ref().ok_or("Not recording")?;
        (ffmpeg_exe(app)?, r.pieces.clone(), r.want.0.clone(), r.out_dir.clone())
    };
    let all = std::fs::read_dir(&pieces)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "ts"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    let list = newest(all, (seconds / PIECE + 1) as usize);
    if list.is_empty() {
        return Err("Nothing recorded yet".into());
    }
    let list_file = pieces.join("clip.txt");
    std::fs::write(&list_file, list.iter().map(|p| concat_line(p)).collect::<String>()).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let out = out_dir.join(format!("{} {}.mp4", file_name(&game), stamp()));
    let status = command(&exe)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i"])
        .arg(&list_file)
        .args(["-c", "copy", "-movflags", "+faststart"])
        .arg(&out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        let _ = std::fs::remove_file(&out);
        return Err("Clip could not be saved".into());
    }
    Ok(out.to_string_lossy().into_owned())
}

#[repr(C)]
#[derive(Default)]
struct LocalTime {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    ms: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(t: *mut LocalTime);
}
#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(sound: *const u16, module: isize, flags: u32) -> i32;
}

/// "2026-12-07 22-14-40", local time.
fn stamp() -> String {
    let mut t = LocalTime::default();
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second)
}

const SR: u32 = 44_100;
/// Peak of the chime at full volume: −18 dBFS.
const PEAK: f32 = 0.126;

/// A soft two-note chime (G5 then C6, 280 ms) as 16-bit mono samples, peaking at `PEAK × volume/100`.
/// Each note rises over 12 ms and dies away; the end fades to silence, so nothing clicks.
fn chime_samples(volume: u32) -> Vec<i16> {
    let len = (SR as f32 * 0.28) as usize;
    let mut s = vec![0f32; len];
    for (hz, start) in [(784.0_f32, 0.0_f32), (1046.5, 0.07)] {
        for (i, v) in s.iter_mut().enumerate().skip((start * SR as f32) as usize) {
            let t = i as f32 / SR as f32 - start;
            let rise = if t < 0.012 { 0.5 - 0.5 * (std::f32::consts::PI * t / 0.012).cos() } else { 1.0 };
            let w = std::f32::consts::TAU * hz * t;
            *v += rise * (-t * 11.0).exp() * (w.sin() + 0.12 * (2.0 * w).sin());
        }
    }
    let fade = (SR as f32 * 0.06) as usize;
    for (k, v) in s.iter_mut().rev().take(fade).enumerate() {
        *v *= k as f32 / fade as f32;
    }
    let max = s.iter().fold(0f32, |m, v| m.max(v.abs()));
    let gain = PEAK * volume.min(100) as f32 / 100.0 / max;
    s.iter().map(|v| (v * gain * i16::MAX as f32) as i16).collect()
}

fn wav(pcm: &[i16]) -> Vec<u8> {
    let data = (pcm.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    for v in [16u32, 1 | (1 << 16), SR, SR * 2, 2 | (16 << 16)] {
        w.extend_from_slice(&v.to_le_bytes()); // size; PCM, mono; rate; bytes/s; align, bits
    }
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    pcm.iter().for_each(|s| w.extend_from_slice(&s.to_le_bytes()));
    w
}

/// Played from memory without waiting. The bytes must outlive the sound, so each volume's
/// chime is made once and kept (at most 101 of ~25 KB).
fn chime(volume: u32) {
    static MADE: Mutex<Vec<(u32, &'static [u8])>> = Mutex::new(Vec::new());
    let volume = volume.min(100);
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let bytes = match made.iter().find(|(v, _)| *v == volume) {
        Some((_, b)) => *b,
        None => {
            let b: &'static [u8] = Box::leak(wav(&chime_samples(volume)).into_boxed_slice());
            made.push((volume, b));
            b
        }
    };
    // SND_ASYNC | SND_NODEFAULT | SND_MEMORY
    unsafe { PlaySoundW(bytes.as_ptr().cast(), 0, 0x1 | 0x2 | 0x4) };
}

/// The clip chime, if it is on.
fn chime_if_on(app: &AppHandle) {
    if let Some(c) = settings(app).ok().filter(|c| c.sound) {
        chime(c.volume);
    }
}

/// Settings' preview of the chime at `volume`.
#[tauri::command]
pub fn clips_test_sound(volume: u32) {
    chime(volume);
}

/// "Clip saved" at the bottom right of the main screen for a few seconds: a small window on top
/// that never takes focus, so a game keeps the keyboard and stays fullscreen.
fn toast(app: &AppHandle, path: &str) {
    const LABEL: &str = "clip-toast";
    const W: f64 = 300.0;
    const H: f64 = 72.0;
    if let Some(old) = app.get_webview_window(LABEL) {
        let _ = old.destroy();
    }
    let name = Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let url = format!("index.html#clip-toast={}", urlencode(&name));
    let built = tauri::WebviewWindowBuilder::new(app, LABEL, tauri::WebviewUrl::App(url.into()))
        .title("Clip saved")
        .inner_size(W, H)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build();
    let w = match built {
        Ok(w) => w,
        Err(e) => return log::warn!("clips: no toast: {e}"),
    };
    if let Ok(Some(m)) = app.primary_monitor() {
        let area = m.work_area();
        let scale = m.scale_factor();
        let (w_px, h_px, gap) = ((W * scale) as i32, (H * scale) as i32, (16.0 * scale) as i32);
        let x = area.position.x + area.size.width as i32 - w_px - gap;
        let y = area.position.y + area.size.height as i32 - h_px - gap;
        let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    }
    let _ = w.set_ignore_cursor_events(true);
    let _ = w.show();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(3500));
        let _ = w.destroy();
    });
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

// ---- install ----

#[tauri::command]
pub fn clips_ready(app: AppHandle) -> bool {
    ffmpeg_exe(&app).is_ok_and(|p| p.is_file())
}

#[derive(Serialize, Clone)]
struct Progress {
    done: u64,
    total: u64,
}

#[tauri::command]
pub async fn clips_install(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || install(&app)).await.map_err(|e| e.to_string())?
}

/// One download at a time: a second caller waits, then finds ffmpeg there.
static INSTALL: Mutex<()> = Mutex::new(());

fn install(app: &AppHandle) -> Result<(), String> {
    let _one = INSTALL.lock().unwrap_or_else(|e| e.into_inner());
    let exe = ffmpeg_exe(app)?;
    if exe.is_file() {
        return Ok(());
    }
    let zip = fetch(app, URL, "clips-progress")?;
    extract(&zip, exe.parent().ok_or("bad path")?)
}

/// Downloads `url` whole, emitting `event` with progress every MB.
pub(crate) fn fetch(app: &AppHandle, url: &str, event: &str) -> Result<Vec<u8>, String> {
    let client = reqwest::blocking::Client::builder().user_agent("SovereignClient").build().map_err(|e| e.to_string())?;
    let mut resp = client.get(url).send().and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
    let total = resp.content_length().unwrap_or(0);
    let mut zip = Vec::with_capacity(total as usize);
    let mut buf = vec![0; 1 << 16];
    let mut last = 0;
    loop {
        let n = resp.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        zip.extend_from_slice(&buf[..n]);
        if zip.len() as u64 - last >= 1 << 20 {
            last = zip.len() as u64;
            let _ = app.emit(event, Progress { done: last, total });
        }
    }
    Ok(zip)
}

/// Checks the pinned hash, then writes the files (each through a temp name, so a half file never counts).
fn extract(zip: &[u8], dir: &Path) -> Result<(), String> {
    if format!("{:x}", Sha256::digest(zip)) != SHA256 {
        return Err("ffmpeg download is damaged".into());
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for (inner, name) in FILES {
        let mut f = z.by_name(inner).map_err(|e| e.to_string())?;
        let mut data = Vec::new();
        f.read_to_end(&mut data).map_err(|e| e.to_string())?;
        let tmp = dir.join(format!("{name}.part"));
        std::fs::write(&tmp, &data).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, dir.join(name)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---- the Clips page ----

#[derive(Serialize)]
pub struct ClipFile {
    path: String,
    name: String,
    size: u64,
    /// Unix seconds.
    modified: u64,
}

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    out_dir(app, &settings(app)?)
}

/// Newest first; the folder is opened to the player here.
#[tauri::command]
pub fn clips_list(app: AppHandle) -> Result<Vec<ClipFile>, String> {
    let dir = folder(&app)?;
    let _ = app.asset_protocol_scope().allow_directory(&dir, false);
    let Ok(rd) = std::fs::read_dir(&dir) else { return Ok(vec![]) };
    let mut v: Vec<ClipFile> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mp4")) {
                return None;
            }
            let m = e.metadata().ok()?;
            Some(ClipFile {
                name: p.file_stem()?.to_string_lossy().into_owned(),
                path: p.to_string_lossy().into_owned(),
                size: m.len(),
                modified: m.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs(),
            })
        })
        .collect();
    v.sort_by(|a, b| b.modified.cmp(&a.modified));
    Ok(v)
}

/// `path` only when it is an MP4 right inside the clips folder: the page never reaches other files.
fn clip_path(app: &AppHandle, path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    let inside = p.parent().zip(std::fs::canonicalize(folder(app)?).ok()).is_some_and(|(a, b)| std::fs::canonicalize(a).is_ok_and(|a| a == b));
    if !inside || !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mp4")) || !p.is_file() {
        return Err("Not a clip".into());
    }
    Ok(p)
}

#[tauri::command]
pub fn clip_rename(path: String, name: String, app: AppHandle) -> Result<String, String> {
    let p = clip_path(&app, &path)?;
    let clean = file_name(&name);
    if clean != name.trim() {
        return Err("A name can't contain < > : \" / \\ | ? *".into());
    }
    let to = p.with_file_name(format!("{clean}.mp4"));
    if to.exists() {
        return Err("A clip with that name exists".into());
    }
    std::fs::rename(&p, &to).map_err(|e| e.to_string())?;
    Ok(to.to_string_lossy().into_owned())
}

#[repr(C)]
struct FileOp {
    hwnd: isize,
    func: u32,
    from: *const u16,
    to: *const u16,
    flags: u16,
    aborted: i32,
    mappings: *mut std::ffi::c_void,
    title: *const u16,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHFileOperationW(op: *mut FileOp) -> i32;
}

/// To the Recycle Bin, so a deleted clip can come back.
#[tauri::command]
pub fn clip_delete(path: String, app: AppHandle) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    let p = clip_path(&app, &path)?;
    let from: Vec<u16> = p.as_os_str().encode_wide().chain([0, 0]).collect();
    // FO_DELETE; FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI
    let mut op = FileOp {
        hwnd: 0,
        func: 3,
        from: from.as_ptr(),
        to: std::ptr::null(),
        flags: 0x40 | 0x10 | 0x4 | 0x400,
        aborted: 0,
        mappings: std::ptr::null_mut(),
        title: std::ptr::null(),
    };
    match unsafe { SHFileOperationW(&mut op) } {
        0 if !p.exists() => Ok(()),
        _ => Err("Clip could not be deleted".into()),
    }
}

/// Shows a clip in Explorer, or the clips folder when `path` is None.
#[tauri::command]
pub fn clips_open_folder(path: Option<String>, app: AppHandle) -> Result<(), String> {
    let mut cmd = Command::new("explorer.exe");
    match path {
        Some(p) => cmd.arg(format!("/select,{}", clip_path(&app, &p)?.display())),
        None => {
            let dir = folder(&app)?;
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            cmd.arg(dir)
        }
    };
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clips_folder(app: AppHandle) -> Result<String, String> {
    Ok(folder(&app)?.to_string_lossy().into_owned())
}

/// Checks the clip keys before they are saved.
pub fn valid_keys(c: &ClipSettings) -> Result<(), String> {
    keys(c).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_takes_the_last_pieces_in_time_order() {
        let t = |s| SystemTime::UNIX_EPOCH + Duration::from_secs(s);
        let v = vec![(t(5), "c".into()), (t(1), "a".into()), (t(9), "d".into()), (t(3), "b".into())];
        assert_eq!(newest(v.clone(), 2), vec![PathBuf::from("c"), PathBuf::from("d")]);
        assert_eq!(newest(v, 10).len(), 4);
    }

    #[test]
    fn wanted_follows_the_source() {
        let c = |source: &str| ClipSettings { enabled: true, source: source.into(), app: Some(r"C:\x\Discord.exe".into()), ..Default::default() };
        assert_eq!(wanted(&c("games"), Some("Apex".into()), |_| true), Some("Apex".into()));
        assert_eq!(wanted(&c("games"), None, |_| true), None);
        assert_eq!(wanted(&c("screen"), None, |_| false), Some("Screen".into()));
        assert_eq!(wanted(&c("app"), Some("Apex".into()), |e| e == "Discord.exe"), Some("Discord".into()));
        assert_eq!(wanted(&c("app"), None, |_| false), None);
        assert_eq!(wanted(&ClipSettings { enabled: false, ..c("screen") }, None, |_| true), None);
        assert_eq!(wanted(&ClipSettings { app: None, ..c("app") }, None, |_| true), None);
    }

    #[test]
    fn chime_is_soft_short_and_clickless() {
        let s = chime_samples(100);
        assert!(s.len() < (SR as usize * 3 / 10), "under 300 ms");
        let peak = s.iter().map(|v| v.unsigned_abs()).max().unwrap() as f32 / i16::MAX as f32;
        let db = 20.0 * peak.log10();
        assert!((-18.5..=-17.5).contains(&db), "peak {db} dBFS");
        // No click: it starts and ends at (near) zero.
        assert!(s[..10].iter().all(|v| v.abs() < 50) && s[s.len() - 10..].iter().all(|v| v.abs() < 50));
        let half = chime_samples(50).iter().map(|v| v.unsigned_abs()).max().unwrap() as f32 / i16::MAX as f32;
        assert!((half / peak - 0.5).abs() < 0.01);
        assert!(chime_samples(0).iter().all(|v| *v == 0));
        let w = wav(&s);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize, w.len() - 44);
        assert_eq!(urlencode("Clip Test 2026-12-07"), "Clip%20Test%202026-12-07");
    }

    #[test]
    fn mic_is_mixed_in_clipped_and_kept_short() {
        let f = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        let back = |b: &[u8]| b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<f32>>();
        let mut mic: VecDeque<u8> = f(&[0.25, 0.5, 0.9]).into();
        assert_eq!(back(&mix(&f(&[0.5, 0.0, 0.5, -1.0]), &mut mic)), [0.75, 0.5, 1.0, -1.0]);
        assert!(mic.is_empty());
        // More than 200 ms ahead: the oldest goes.
        let mut long: VecDeque<u8> = vec![0u8; FRAME * RATE as usize].into();
        mix(&f(&[0.0; 2]), &mut long);
        assert_eq!(long.len(), RATE as usize / 5 * FRAME);
    }

    /// Real hardware: the default microphone opens and hands over about a second of sound.
    #[test]
    #[ignore]
    fn microphone_delivers_sound() {
        let (_c, cap) = open(wasapi::Direction::Capture).unwrap();
        let mut q = VecDeque::new();
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(1000) {
            std::thread::sleep(Duration::from_millis(10));
            while let Ok(Some(n)) = cap.get_next_packet_size() {
                if n == 0 || cap.read_from_device_to_deque(&mut q).is_err() {
                    break;
                }
            }
        }
        let peak = q.make_contiguous().chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]).abs()).fold(0f32, f32::max);
        let name = wasapi::DeviceEnumerator::new().and_then(|d| d.get_default_device(wasapi::Direction::Capture)).and_then(|d| d.get_friendlyname());
        println!("mic {name:?}: {} ms of sound, peak {:.1} dBFS", q.len() / FRAME * 1000 / RATE as usize, 20.0 * peak.max(1e-9).log10());
        assert!(q.len() / FRAME > RATE as usize / 2);
    }

    #[test]
    fn concat_line_escapes_quotes() {
        assert_eq!(concat_line(Path::new(r"C:\a\it's\0.ts")), "file 'C:/a/it'\\''s/0.ts'\n");
    }

    #[test]
    fn file_name_drops_reserved_characters() {
        assert_eq!(file_name("Half-Life: Alyx?"), "Half-Life Alyx");
        assert_eq!(file_name(" ..."), "Clip");
        assert_eq!(file_name("a/b\\c"), "abc");
    }

    #[test]
    fn keys_parse_and_refuse_repeats() {
        use aurum_library::ClipKey;
        let with = |keys: &[(&str, u32)]| ClipSettings {
            keys: keys.iter().map(|(h, s)| ClipKey { hotkey: (*h).into(), seconds: *s }).collect(),
            ..Default::default()
        };
        let k = keys(&with(&[("F8", 30), ("F5", 300), ("Alt+F10", 5), ("Ctrl+Shift+C", 9999), ("Alt+1", 60)])).unwrap();
        assert_eq!(k.iter().map(|k| k.1).collect::<Vec<_>>(), [30, 300, 10, 1200, 60]);
        assert!(keys(&with(&[("Ctrl+Shift+KeyC", 30)])).is_ok());
        assert!(keys(&with(&[("F8", 30), ("f8", 60)])).is_err());
        assert!(keys(&with(&[("Alt+F8", 30), ("alt+F8", 60)])).is_err());
        assert!(keys(&with(&[("Banana+", 30)])).is_err());
        assert!(keys(&with(&[])).is_err());
    }
}
