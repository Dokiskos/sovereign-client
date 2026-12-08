//! Stockfish for the chess move marks: downloaded on first use from the official release
//! (pinned version and SHA-256), kept as a separate program with its license, spoken to over UCI.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::SharedState;

const URL: &str = "https://github.com/official-stockfish/Stockfish/releases/download/sf_19/stockfish-windows-x86-64-universal.zip";
const SHA256: &str = "3c8bf1f9ea66a09350a40df4f632288285ac206d99f33ab5842c408fc30b48a7";
/// (path in the zip, name on disk); the license travels with the program.
const FILES: [(&str, &str); 3] = [
    ("stockfish/stockfish-windows-x86-64-universal.exe", "stockfish.exe"),
    ("stockfish/Copying.txt", "Copying.txt"),
    ("stockfish/AUTHORS", "AUTHORS"),
];

#[derive(Default)]
pub struct Engine(Mutex<Option<Proc>>);

struct Proc {
    _child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
}

/// One engine line: its first move (UCI) and score for the side to move.
#[derive(Serialize, Debug, PartialEq, Clone)]
pub struct Line {
    pub mv: String,
    pub cp: Option<i32>,
    pub mate: Option<i32>,
}

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    let s = app.state::<SharedState>();
    let s = s.lock().map_err(|e| e.to_string())?;
    Ok(s.data_dir.join("stockfish"))
}

#[tauri::command]
pub fn chess_engine_ready(app: AppHandle) -> bool {
    dir(&app).is_ok_and(|d| d.join("stockfish.exe").is_file())
}

#[derive(Serialize, Clone)]
struct Progress {
    done: u64,
    total: u64,
}

#[tauri::command]
pub async fn chess_engine_install(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || install(&app)).await.map_err(|e| e.to_string())?
}

/// One download at a time: a second caller waits, then finds the engine there.
static INSTALL: Mutex<()> = Mutex::new(());

fn install(app: &AppHandle) -> Result<(), String> {
    let _one = INSTALL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = dir(app)?;
    if dir.join("stockfish.exe").is_file() {
        return Ok(());
    }
    let client = reqwest::blocking::Client::builder().user_agent("SovereignClient").build().map_err(|e| e.to_string())?;
    let mut resp = client.get(URL).send().and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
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
            let _ = app.emit("chess-engine-progress", Progress { done: last, total });
        }
    }
    extract(&zip, &dir)
}

/// Checks the pinned hash, then writes the files (each through a temp name, so a half file never counts).
fn extract(zip: &[u8], dir: &Path) -> Result<(), String> {
    let got = format!("{:x}", Sha256::digest(zip));
    if got != SHA256 {
        return Err("Chess engine download is damaged".into());
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // The exe last: its presence is what "installed" means.
    for (inner, name) in FILES.iter().rev() {
        let mut f = z.by_name(inner).map_err(|e| e.to_string())?;
        let mut data = Vec::new();
        f.read_to_end(&mut data).map_err(|e| e.to_string())?;
        let tmp = dir.join(format!("{name}.part"));
        std::fs::write(&tmp, &data).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, dir.join(name)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl Proc {
    fn start(exe: &Path) -> std::io::Result<Proc> {
        let mut cmd = Command::new(exe);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        // It quits by itself when its input closes, so it never outlives the app.
        let mut child = cmd.spawn()?;
        let stdin = child.stdin.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
        let out = BufReader::new(child.stdout.take().ok_or(std::io::ErrorKind::BrokenPipe)?);
        let mut p = Proc { _child: child, stdin, out };
        p.send("uci")?;
        p.until("uciok")?;
        Ok(p)
    }

    fn send(&mut self, cmd: &str) -> std::io::Result<()> {
        writeln!(self.stdin, "{cmd}")?;
        self.stdin.flush()
    }

    /// Reads lines until one starts with `prefix`; returns the lines before it and that one.
    fn until(&mut self, prefix: &str) -> std::io::Result<Vec<String>> {
        let mut lines = Vec::new();
        loop {
            let mut l = String::new();
            if self.out.read_line(&mut l)? == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            let done = l.starts_with(prefix);
            lines.push(l.trim_end().to_string());
            if done {
                return Ok(lines);
            }
        }
    }

    /// Full strength, `multipv` lines to `depth` (the marks).
    fn eval(&mut self, fen: &str, multipv: u8, depth: u8) -> std::io::Result<Vec<String>> {
        self.ask(fen, &[("UCI_LimitStrength", "false".into()), ("MultiPV", multipv.to_string())], &format!("go depth {depth}"))
    }

    /// One move for the bot: held to `elo` when given (Stockfish's own strength limit), else full strength.
    fn play(&mut self, fen: &str, elo: Option<u16>, ms: u32) -> std::io::Result<Vec<String>> {
        let mut opts = vec![("MultiPV", "1".to_string()), ("UCI_LimitStrength", elo.is_some().to_string())];
        if let Some(e) = elo {
            opts.push(("UCI_Elo", e.to_string()));
        }
        self.ask(fen, &opts, &format!("go movetime {ms}"))
    }

    fn ask(&mut self, fen: &str, opts: &[(&str, String)], go: &str) -> std::io::Result<Vec<String>> {
        for (name, value) in opts {
            self.send(&format!("setoption name {name} value {value}"))?;
        }
        self.send(&format!("position fen {fen}"))?;
        self.send("isready")?;
        self.until("readyok")?;
        self.send(go)?;
        self.until("bestmove")
    }
}

/// The move from the closing `bestmove e2e4 ponder …` line.
pub fn parse_bestmove(out: &[String]) -> Option<String> {
    let mv = out.last()?.strip_prefix("bestmove ")?.split_whitespace().next()?;
    (mv != "(none)").then(|| mv.to_string())
}

/// The deepest exact score for each line (bounds are skipped), best line first.
pub fn parse_lines(out: &[String]) -> Vec<Line> {
    let mut best: Vec<(u32, Line)> = Vec::new();
    for l in out.iter().filter(|l| l.starts_with("info ") && l.contains(" pv ") && !l.contains("bound")) {
        let w: Vec<&str> = l.split_whitespace().collect();
        let after = |k: &str| w.iter().position(|x| *x == k).and_then(|i| w.get(i + 1)).copied();
        let (Some(depth), Some(mv)) = (after("depth").and_then(|d| d.parse().ok()), after("pv")) else { continue };
        let pv: usize = after("multipv").and_then(|m| m.parse().ok()).unwrap_or(1);
        let line = Line {
            mv: mv.to_string(),
            cp: if after("score") == Some("cp") { after("cp").and_then(|v| v.parse().ok()) } else { None },
            mate: if after("score") == Some("mate") { after("mate").and_then(|v| v.parse().ok()) } else { None },
        };
        if best.len() < pv {
            best.resize(pv, (0, line.clone()));
        }
        if depth >= best[pv - 1].0 {
            best[pv - 1] = (depth, line);
        }
    }
    best.into_iter().filter(|(d, _)| *d > 0).map(|(_, l)| l).collect()
}

fn valid_fen(fen: &str) -> Result<(), String> {
    if fen.len() > 100 || !fen.chars().all(|c| c.is_ascii_alphanumeric() || " /-".contains(c)) {
        return Err("Invalid position".into());
    }
    Ok(())
}

/// Runs `f` on the engine, starting it if needed; a crashed or closed engine is started again once.
async fn with_engine<T: Send + 'static>(
    app: AppHandle,
    f: impl Fn(&mut Proc) -> std::io::Result<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let exe = dir(&app)?.join("stockfish.exe");
        let engine = app.state::<Engine>();
        let mut g = engine.0.lock().map_err(|e| e.to_string())?;
        for _ in 0..2 {
            if g.is_none() {
                *g = Some(Proc::start(&exe).map_err(|e| format!("Chess engine could not start: {e}"))?);
            }
            match f(g.as_mut().unwrap()) {
                Ok(v) => return Ok(v),
                Err(_) => *g = None,
            }
        }
        Err("Chess engine stopped".into())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn chess_eval(fen: String, multipv: u8, depth: u8, app: AppHandle) -> Result<Vec<Line>, String> {
    valid_fen(&fen)?;
    let (multipv, depth) = (multipv.clamp(1, 5), depth.clamp(1, 22));
    with_engine(app, move |p| p.eval(&fen, multipv, depth).map(|out| parse_lines(&out))).await
}

/// The bot's move (UCI), or None when there is none. `elo` None = full strength.
#[tauri::command]
pub async fn chess_bestmove(fen: String, elo: Option<u16>, ms: u32, app: AppHandle) -> Result<Option<String>, String> {
    valid_fen(&fen)?;
    let (elo, ms) = (elo.map(|e| e.clamp(1320, 3190)), ms.clamp(50, 10_000));
    with_engine(app, move |p| p.play(&fen, elo, ms).map(|out| parse_bestmove(&out))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deepest_exact_line_per_multipv() {
        let out: Vec<String> = [
            "info depth 1 seldepth 1 multipv 1 score cp 20 nodes 5 pv e2e4",
            "info depth 14 seldepth 20 multipv 1 score cp -34 nodes 1 pv e7e5 g1f3",
            "info depth 14 seldepth 20 multipv 2 score cp -35 nodes 1 pv c7c5 g1f3",
            "info depth 15 seldepth 28 multipv 1 score cp -29 upperbound nodes 1 pv d7d5",
            "info depth 15 seldepth 28 multipv 1 score mate 3 nodes 1 pv c7c5 g1f3",
            "bestmove c7c5 ponder g1f3",
        ]
        .map(String::from)
        .into();
        assert_eq!(
            parse_lines(&out),
            [
                Line { mv: "c7c5".into(), cp: None, mate: Some(3) },
                Line { mv: "c7c5".into(), cp: Some(-35), mate: None },
            ]
        );
    }

    /// Needs a real engine: `SF_EXE=<path to stockfish.exe> cargo test -p aurum-app live_engine -- --ignored`
    #[test]
    #[ignore]
    fn live_engine_answers() {
        let exe = std::env::var("SF_EXE").expect("SF_EXE");
        let mut p = Proc::start(Path::new(&exe)).unwrap();
        let lines = parse_lines(&p.eval("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1", 2, 12).unwrap());
        assert_eq!(lines.len(), 2);
        assert!(lines[0].cp.is_some_and(|v| v.abs() < 100), "{lines:?}");
        // Held to 1500 Elo it still answers with a legal move; then full strength again for the marks.
        let mv = parse_bestmove(&p.play("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1", Some(1500), 200).unwrap());
        assert!(mv.is_some_and(|m| m.len() >= 4));
        // Mate in one for White: Ra8#.
        let mate = parse_lines(&p.eval("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", 1, 10).unwrap());
        assert_eq!((mate[0].mv.as_str(), mate[0].mate), ("a1a8", Some(1)));
    }

    #[test]
    fn bestmove_line() {
        assert_eq!(parse_bestmove(&["info x".into(), "bestmove e7e5 ponder g1f3".into()]).as_deref(), Some("e7e5"));
        assert_eq!(parse_bestmove(&["bestmove (none)".into()]), None);
    }

    #[test]
    fn damaged_download_is_refused() {
        let t = std::env::temp_dir().join("sovereign-sf-test");
        assert_eq!(extract(b"not a zip", &t).unwrap_err(), "Chess engine download is damaged");
        assert!(!t.join("stockfish.exe").exists());
    }
}
