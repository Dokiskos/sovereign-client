pub mod art;
pub mod icon;
pub mod launch;
pub mod model;
pub mod profile;
pub mod scan;
pub mod store;
pub mod thumb;
pub mod tune;
pub mod watch;

pub use art::ArtResolver;
pub use launch::{build_command, launch};
pub use model::{Art, Game, GameId, LaunchTarget, Source};
pub use thumb::{accent_color, cached_card, make_card_thumbnail};
pub use watch::{exit_grace, is_game, matches_game, watch_game, ProcInfo, ProcessList, SysProcesses, WatchEnd};
pub use profile::{steam_profile, SteamProfile};
pub use store::{scan_all, AddError, ClipKey, ClipPhrase, ClipSettings, HiddenGame, LibraryStore, PlayStats};

use scan::Scanner;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// Writes through a unique temp file + rename, so readers never see a half-written file
/// and overlapping writers never share a temp name.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static N: AtomicU64 = AtomicU64::new(0);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}-{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    // Flushed before the rename so a power cut can't leave an empty file in its place.
    let mut f = std::fs::File::create(&tmp)?;
    std::io::Write::write_all(&mut f, bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Builds scanners from the real machine; skips those whose inputs are missing.
pub fn default_scanners() -> Vec<Box<dyn Scanner>> {
    let mut v: Vec<Box<dyn Scanner>> = Vec::new();
    if let Some(s) = scan::steam::SteamScanner::detect() {
        v.push(Box::new(s));
    }
    v.push(Box::new(scan::epic::EpicScanner::default()));
    v.push(Box::new(scan::gog::GogScanner { entries: scan::gog::gog_entries_from_registry() }));
    if let Some(pd) = std::env::var_os("ProgramData") {
        v.push(Box::new(scan::riot::RiotScanner { programdata: pd.into() }));
    }
    let packages = scan::xbox::package_full_names_from_registry();
    if let (Some(a), Some(p)) = (std::env::var_os("APPDATA"), std::env::var_os("ProgramFiles(x86)")) {
        v.push(Box::new(scan::minecraft::MinecraftScanner { appdata: a.into(), program_files_x86: p.into(), package_full_names: packages.clone() }));
    }
    v.push(Box::new(scan::ubisoft::UbisoftScanner { entries: scan::ubisoft::ubisoft_entries_from_registry() }));
    let uninstall = scan::uninstall_entries_from_registry();
    v.push(Box::new(scan::ea::EaScanner { entries: uninstall.clone() }));
    v.push(Box::new(scan::battlenet::BattlenetScanner { entries: uninstall }));
    v.push(Box::new(scan::xbox::XboxScanner { roots: scan::xbox::xbox_roots(), package_full_names: packages }));
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        v.push(Box::new(scan::roblox::RobloxScanner { localappdata: l.into() }));
    }
    v
}
