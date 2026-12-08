use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::model::{Art, Game, GameId, LaunchTarget, Source};
use crate::scan::Scanner;
use crate::tune::Profile;

/// Time in a game and when it was last started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayStats {
    pub seconds: u64,
    /// Unix seconds of the last launch.
    pub last: i64,
}

/// A clip hotkey and how many seconds before it its clip keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipKey {
    /// Accelerator, e.g. "F8" or "Alt+F10".
    pub hotkey: String,
    pub seconds: u32,
}

/// A spoken phrase and how many seconds before it its clip keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipPhrase {
    pub phrase: String,
    pub seconds: u32,
}

/// Instant replay of the screen and sound, saved by hotkeys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "ClipSettingsFile")]
pub struct ClipSettings {
    pub enabled: bool,
    /// Each key saves its own length; the buffer keeps the longest.
    pub keys: Vec<ClipKey>,
    /// "low", "medium" or "high".
    pub quality: String,
    /// What is recorded: "games" (launched from Sovereign), "screen" (always) or "app" (while `app` runs).
    pub source: String,
    /// The exe recorded with source "app".
    pub app: Option<PathBuf>,
    /// None: Videos\Sovereign Client.
    pub dir: Option<PathBuf>,
    /// A chime when a clip is saved, at `volume` (0–100).
    pub sound: bool,
    pub volume: u32,
    /// Listen to the microphone (on this PC only) for `phrases` while recording.
    pub voice: bool,
    pub phrases: Vec<ClipPhrase>,
    /// Mix the default microphone into the clips' sound.
    pub mic: bool,
}

impl Default for ClipSettings {
    fn default() -> Self {
        ClipSettings {
            enabled: false,
            keys: vec![ClipKey { hotkey: "F8".into(), seconds: 30 }],
            quality: "medium".into(),
            source: "games".into(),
            app: None,
            dir: None,
            sound: true,
            volume: 70,
            voice: false,
            phrases: vec![ClipPhrase { phrase: "clip that".into(), seconds: 30 }],
            mic: false,
        }
    }
}

/// What files hold: 1.9.1 had one `hotkey` and `seconds` instead of `keys`.
#[derive(Deserialize)]
#[serde(default)]
struct ClipSettingsFile {
    enabled: bool,
    keys: Option<Vec<ClipKey>>,
    hotkey: Option<String>,
    seconds: Option<u32>,
    quality: String,
    source: String,
    app: Option<PathBuf>,
    dir: Option<PathBuf>,
    sound: bool,
    volume: u32,
    voice: bool,
    phrases: Vec<ClipPhrase>,
    mic: bool,
}

impl Default for ClipSettingsFile {
    fn default() -> Self {
        let d = ClipSettings::default();
        ClipSettingsFile { enabled: d.enabled, keys: None, hotkey: None, seconds: None, quality: d.quality, source: d.source, app: d.app, dir: d.dir, sound: d.sound, volume: d.volume, voice: d.voice, phrases: d.phrases, mic: d.mic }
    }
}

impl From<ClipSettingsFile> for ClipSettings {
    fn from(f: ClipSettingsFile) -> Self {
        let keys = f.keys.unwrap_or_else(|| {
            let d = &ClipSettings::default().keys[0];
            vec![ClipKey { hotkey: f.hotkey.unwrap_or_else(|| d.hotkey.clone()), seconds: f.seconds.unwrap_or(d.seconds) }]
        });
        ClipSettings { enabled: f.enabled, keys, quality: f.quality, source: f.source, app: f.app, dir: f.dir, sound: f.sound, volume: f.volume.min(100), voice: f.voice, phrases: f.phrases, mic: f.mic }
    }
}

/// A game the user hid; the name is kept so Settings can list it while it is out of the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HiddenGame {
    pub id: GameId,
    pub name: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryStore {
    pub manual: Vec<Game>,
    pub art_overrides: HashMap<GameId, Art>,
    pub sgdb_api_key: Option<String>,
    /// Destroy the window while a launched game runs.
    pub hide_on_launch: bool,
    /// Bring the window back when the game exits.
    pub restore_on_exit: bool,
    pub profiles: HashMap<GameId, Profile>,
    /// Process names (e.g. "Discord.exe") suspended while a RAM-saver game runs.
    pub freeze_list: Vec<String>,
    /// UI color theme: "aurora", "sunset" or "sakura"; the UI treats unknown values as "imperial".
    pub theme: String,
    /// Check GitHub for a new Doki version at startup and every 6 hours.
    pub auto_update: bool,
    /// Show the running game on the user's Discord profile (Rich Presence).
    pub discord_rpc: bool,
    /// Left out of every scan until shown again.
    pub hidden: Vec<HiddenGame>,
    pub play: HashMap<GameId, PlayStats>,
    /// Shown first in the library, in this order.
    pub favorites: Vec<GameId>,
    /// Start (in the tray) when Windows starts.
    pub start_with_windows: bool,
    /// Closing the window keeps the app in the tray; "Quit" in the tray menu ends it.
    pub close_to_tray: bool,
    pub clips: ClipSettings,
    /// The file exists but its contents could not be preserved; `save` refuses to overwrite it.
    #[serde(skip)]
    load_failed: bool,
}

// Manual, not derived: the toggles default to on, also for files written before they existed.
impl Default for LibraryStore {
    fn default() -> Self {
        LibraryStore {
            manual: vec![],
            art_overrides: HashMap::new(),
            sgdb_api_key: None,
            hide_on_launch: true,
            restore_on_exit: true,
            profiles: HashMap::new(),
            freeze_list: vec![],
            theme: "imperial".into(),
            auto_update: true,
            discord_rpc: true,
            hidden: vec![],
            play: HashMap::new(),
            favorites: vec![],
            start_with_windows: false,
            close_to_tray: false,
            clips: ClipSettings::default(),
            load_failed: false,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AddError {
    #[error("already in the library: {0}")]
    AlreadyInLibrary(String),
    #[error("file not found")]
    NotFound,
}

fn lower(p: &Path) -> PathBuf {
    PathBuf::from(p.to_string_lossy().to_lowercase())
}

impl LibraryStore {
    /// Adds a finished session: `seconds` played, started at unix `started`.
    pub fn record_play(&mut self, id: &GameId, seconds: u64, started: i64) {
        let e = self.play.entry(id.clone()).or_default();
        e.seconds += seconds;
        e.last = e.last.max(started);
    }

    pub fn set_favorite(&mut self, id: &GameId, on: bool) {
        self.favorites.retain(|f| f != id);
        if on {
            self.favorites.push(id.clone());
        }
    }

    /// Missing file -> empty store. Unreadable or corrupt file -> empty store plus a `.bak` copy;
    /// if the file could not be read at all (or not backed up), `save` won't overwrite it.
    pub fn load(path: &Path) -> LibraryStore {
        let backup = || {
            let mut bak = path.as_os_str().to_owned();
            bak.push(".bak");
            std::fs::copy(path, bak).is_ok()
        };
        match std::fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => LibraryStore::default(),
            Err(e) => {
                log::warn!("kayıt dosyası okunamadı {}: {e}", path.display());
                backup();
                LibraryStore { load_failed: true, ..Default::default() }
            }
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                log::warn!("bozuk kayıt dosyası {}: {e}", path.display());
                LibraryStore { load_failed: !backup(), ..Default::default() }
            }),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if self.load_failed {
            return Err(io::Error::other(format!(
                "data file could not be read, not overwriting: {}",
                path.display()
            )));
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }

    pub fn add_manual(&mut self, exe: &Path, existing: &[Game]) -> Result<Game, AddError> {
        if !exe.is_file() {
            return Err(AddError::NotFound);
        }
        let exe_l = lower(exe);
        // An empty install_dir is a prefix of every path; such games own no folder.
        let owner = existing
            .iter()
            .find(|g| !g.install_dir.as_os_str().is_empty() && exe_l.starts_with(lower(&g.install_dir)));
        if let Some(g) = owner {
            return Err(AddError::AlreadyInLibrary(g.name.clone()));
        }
        let hash = format!("{:x}", Sha1::digest(exe_l.to_string_lossy().as_bytes()));
        let game = Game {
            id: GameId(format!("manual:{}", &hash[..12])),
            name: exe.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            source: Source::Manual,
            install_dir: exe.parent().map(Path::to_path_buf).unwrap_or_default(),
            launch: LaunchTarget::Exe { path: exe.to_path_buf(), args: vec![] },
            art: Art::default(),
        };
        self.manual.push(game.clone());
        Ok(game)
    }
}

pub fn scan_all(scanners: &[Box<dyn Scanner>], store: &LibraryStore) -> Vec<Game> {
    let mut games = Vec::new();
    for s in scanners {
        match s.scan() {
            Ok(g) => games.extend(g),
            Err(e) => log::warn!("{:?} taraması başarısız: {e}", s.source()),
        }
    }
    games.extend(store.manual.iter().cloned());
    let mut seen = HashSet::new();
    games.retain(|g| seen.insert(g.id.clone()) && !store.hidden.iter().any(|h| h.id == g.id));
    for g in &mut games {
        if let Some(o) = store.art_overrides.get(&g.id) {
            if o.hero.is_some() {
                g.art.hero = o.hero.clone();
            }
            if o.logo.is_some() {
                g.art.logo = o.logo.clone();
            }
        }
    }
    games.sort_by_key(|g| g.name.to_lowercase());
    games
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::ScanError;

    #[test]
    fn clip_settings_from_1_9_1_become_one_key() {
        let old: ClipSettings = serde_json::from_str(r#"{"enabled":true,"seconds":60,"hotkey":"Alt+F10","quality":"high"}"#).unwrap();
        assert_eq!(old.keys, vec![ClipKey { hotkey: "Alt+F10".into(), seconds: 60 }]);
        assert!(old.enabled);
        assert_eq!(old.source, "games");
        let none: ClipSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(none, ClipSettings::default());
        let two = ClipSettings { keys: vec![ClipKey { hotkey: "F8".into(), seconds: 30 }, ClipKey { hotkey: "F5".into(), seconds: 300 }], ..Default::default() };
        let back: ClipSettings = serde_json::from_str(&serde_json::to_string(&two).unwrap()).unwrap();
        assert_eq!(back, two);
    }

    struct Fake(Result<Vec<Game>, ()>);
    impl Scanner for Fake {
        fn source(&self) -> Source {
            Source::Steam
        }
        fn scan(&self) -> Result<Vec<Game>, ScanError> {
            self.0.clone().map_err(|_| ScanError::Parse("boom".into()))
        }
    }

    fn game(id: &str, name: &str, dir: &str) -> Game {
        Game {
            id: GameId(id.into()),
            name: name.into(),
            source: Source::Steam,
            install_dir: dir.into(),
            launch: LaunchTarget::Uri { uri: "x".into() },
            art: Art::default(),
        }
    }

    fn boxed(r: Result<Vec<Game>, ()>) -> Box<dyn Scanner> {
        Box::new(Fake(r))
    }

    #[test]
    fn scan_all_tolerates_failing_scanner() {
        let s = vec![boxed(Err(())), boxed(Ok(vec![game("steam:1", "A", "C:/a")]))];
        assert_eq!(scan_all(&s, &LibraryStore::default()).len(), 1);
    }

    #[test]
    fn scan_all_dedupes_by_id() {
        let s = vec![
            boxed(Ok(vec![game("steam:1", "A", "C:/a")])),
            boxed(Ok(vec![game("steam:1", "A2", "C:/a")])),
        ];
        let r = scan_all(&s, &LibraryStore::default());
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].name, "A");
    }

    #[test]
    fn play_time_adds_up_and_favorites_toggle_and_both_survive_a_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        let (a, b) = (GameId("steam:1".into()), GameId("steam:2".into()));
        let mut store = LibraryStore::default();
        store.record_play(&a, 600, 100);
        store.record_play(&a, 30, 50); // an older session never moves "last" back
        store.set_favorite(&a, true);
        store.set_favorite(&b, true);
        store.set_favorite(&a, false);
        store.save(&path).unwrap();
        let store = LibraryStore::load(&path);
        assert_eq!(store.play[&a], PlayStats { seconds: 630, last: 100 });
        assert_eq!(store.favorites, [b]);
    }

    #[test]
    fn hidden_games_stay_out_of_scans_and_survive_a_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        let mut store = LibraryStore::default();
        store.hidden.push(HiddenGame { id: GameId("steam:2".into()), name: "Oops".into() });
        store.save(&path).unwrap();
        let store = LibraryStore::load(&path);
        let s = vec![boxed(Ok(vec![game("steam:1", "A", "C:/a"), game("steam:2", "Oops", "C:/o")]))];
        let names: Vec<_> = scan_all(&s, &store).into_iter().map(|g| g.name).collect();
        assert_eq!(names, ["A"]);
    }

    #[test]
    fn scan_all_sorts_by_name_case_insensitive() {
        let s = vec![boxed(Ok(vec![
            game("steam:1", "banana", "C:/b"),
            game("steam:2", "Cherry", "C:/c"),
            game("steam:3", "Apple", "C:/a"),
        ]))];
        let names: Vec<_> = scan_all(&s, &LibraryStore::default()).into_iter().map(|g| g.name).collect();
        assert_eq!(names, ["Apple", "banana", "Cherry"]);
    }

    #[test]
    fn scan_all_applies_art_override() {
        let mut g = game("steam:1", "A", "C:/a");
        g.art.logo = Some("old_logo".into());
        let mut store = LibraryStore::default();
        store.art_overrides.insert(
            GameId("steam:1".into()),
            Art { hero: Some("new_hero".into()), ..Default::default() },
        );
        let r = scan_all(&[boxed(Ok(vec![g]))], &store);
        assert_eq!(r[0].art.hero, Some("new_hero".into()));
        assert_eq!(r[0].art.logo, Some("old_logo".into()));
    }

    #[test]
    fn add_manual_rejects_exe_inside_existing_game() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("sub").join("Game.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, b"").unwrap();
        let existing = [game("steam:1", "Owner", &dir.path().to_string_lossy().to_uppercase())];
        let err = LibraryStore::default().add_manual(&exe, &existing).unwrap_err();
        assert!(matches!(err, AddError::AlreadyInLibrary(n) if n == "Owner"));
    }

    #[test]
    fn add_manual_missing_file() {
        let err = LibraryStore::default().add_manual(Path::new("C:/nope/x.exe"), &[]).unwrap_err();
        assert!(matches!(err, AddError::NotFound));
    }

    #[test]
    fn store_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("My Game.exe");
        std::fs::write(&exe, b"").unwrap();
        let mut store = LibraryStore { sgdb_api_key: Some("k".into()), ..Default::default() };
        let g = store.add_manual(&exe, &[]).unwrap();
        assert!(g.id.0.starts_with("manual:") && g.id.0.len() == "manual:".len() + 12);
        assert_eq!(g.name, "My Game");
        store.art_overrides.insert(g.id.clone(), Art { hero: Some("h".into()), ..Default::default() });
        let path = dir.path().join("cfg").join("library.json");
        store.save(&path).unwrap();
        let back = LibraryStore::load(&path);
        assert_eq!(back.manual, store.manual);
        assert_eq!(back.art_overrides, store.art_overrides);
        assert_eq!(back.sgdb_api_key, Some("k".into()));
    }

    #[test]
    fn load_corrupt_file_returns_default_and_backs_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, "{ not json").unwrap();
        let s = LibraryStore::load(&path);
        assert!(s.manual.is_empty());
        assert_eq!(std::fs::read_to_string(dir.path().join("library.json.bak")).unwrap(), "{ not json");
    }

    #[test]
    fn load_invalid_utf8_backs_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, b"\xff\xfe{").unwrap();
        assert!(LibraryStore::load(&path).manual.is_empty());
        assert_eq!(std::fs::read(dir.path().join("library.json.bak")).unwrap(), b"\xff\xfe{");
    }

    #[test]
    fn save_refuses_after_unreadable_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::create_dir(&path).unwrap(); // exists but can't be read as a file
        let store = LibraryStore::load(&path);
        assert!(store.save(&path).is_err());
        // Refused up front: no temp file was written next to it.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn empty_object_loads_with_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, "{}").unwrap();
        LibraryStore::load(&path).save(&path).unwrap();
        assert!(!dir.path().join("library.json.bak").exists());
    }

    #[test]
    fn settings_toggles_default_true() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, r#"{"sgdb_api_key":"k"}"#).unwrap(); // written before the toggles existed
        let s = LibraryStore::load(&path);
        assert!(s.hide_on_launch && s.restore_on_exit);
        let d = LibraryStore::default();
        assert!(d.hide_on_launch && d.restore_on_exit);
    }

    #[test]
    fn auto_update_defaults_on_for_old_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, r#"{"theme":"sakura","hide_on_launch":false}"#).unwrap(); // written before updates existed
        let mut s = LibraryStore::load(&path);
        assert!(s.auto_update && s.discord_rpc);
        assert_eq!(s.theme, "sakura");
        s.auto_update = false;
        s.save(&path).unwrap();
        assert!(!LibraryStore::load(&path).auto_update);
    }

    #[test]
    fn theme_defaults_to_imperial_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, r#"{"sgdb_api_key":"k","hide_on_launch":false}"#).unwrap(); // written before themes existed
        let mut s = LibraryStore::load(&path);
        assert_eq!(s.theme, "imperial");
        assert!(!s.hide_on_launch);
        s.theme = "aurora".into();
        s.save(&path).unwrap();
        assert_eq!(LibraryStore::load(&path).theme, "aurora");
    }

    #[test]
    fn add_manual_ignores_games_without_install_dir() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Game.exe");
        std::fs::write(&exe, b"").unwrap();
        assert!(LibraryStore::default().add_manual(&exe, &[game("riot:x", "NoDir", "")]).is_ok());
    }

    #[test]
    fn old_library_json_loads_without_profiles() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, r#"{"manual":[],"sgdb_api_key":"k","hide_on_launch":false}"#).unwrap();
        let mut s = LibraryStore::load(&path);
        assert!(s.profiles.is_empty() && s.freeze_list.is_empty());
        assert_eq!(s.sgdb_api_key, Some("k".into()));
        assert!(!s.hide_on_launch);
        s.profiles.insert(GameId("steam:1".into()), Profile { fso_off: true, ..Default::default() });
        s.freeze_list.push("Discord.exe".into());
        s.save(&path).unwrap();
        let back = LibraryStore::load(&path);
        assert_eq!(back.profiles, s.profiles);
        assert_eq!(back.freeze_list, ["Discord.exe"]);
    }
}
