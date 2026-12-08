use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    #[default]
    Normal,
    AboveNormal,
    High,
}

/// Per-game settings; everything defaults to off / normal.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub power_plan: bool,
    pub priority: Priority,
    pub fso_off: bool,
    pub ram_saver: bool,
    /// Run on the dedicated GPU (Windows graphics preference for the exe).
    pub gpu_high: bool,
    /// Windows' optimizations for windowed games and variable refresh rate, for the exe.
    pub windowed_opt: bool,
    /// The display at its highest refresh rate while playing.
    pub max_refresh: bool,
    /// Xbox Game Bar background recording off while playing.
    pub game_dvr_off: bool,
    /// "Enhance pointer precision" off while playing.
    pub mouse_accel_off: bool,
    /// Wi-Fi adapter at full power while playing.
    pub wifi_power_off: bool,
    /// Game exe seen by the watcher last time (Steam/URI launches don't know it up front).
    pub last_exe: Option<PathBuf>,
}

impl Profile {
    pub fn is_active(&self) -> bool {
        self.power_plan
            || self.priority != Priority::Normal
            || self.fso_off
            || self.ram_saver
            || self.gpu_high
            || self.windowed_opt
            || self.max_refresh
            || self.game_dvr_off
            || self.mouse_accel_off
            || self.wifi_power_off
    }
}

// Windows core / shell processes: suspending any of them can hang the desktop.
const SYSTEM: [&str; 31] = [
    "system", "idle", "registry", "memory compression", "secure system", "smss.exe", "csrss.exe",
    "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "lsaiso.exe", "svchost.exe",
    "explorer.exe", "dwm.exe", "fontdrvhost.exe", "sihost.exe", "ctfmon.exe", "taskhostw.exe",
    "runtimebroker.exe", "searchhost.exe", "searchindexer.exe", "startmenuexperiencehost.exe",
    "shellexperiencehost.exe", "textinputhost.exe", "conhost.exe", "audiodg.exe", "spoolsv.exe",
    "msmpeng.exe", "securityhealthservice.exe", "taskmgr.exe",
];
// Substrings: Doki itself and anti-cheat (suspending those gets players kicked or banned).
const FRAGMENTS: [&str; 9] = ["doki", "aurum", "anticheat", "battleye", "beservice", "vgc", "vgk", "faceit", "eac_"];

/// System, Doki and anti-cheat processes: never frozen, can't be put on the freeze list.
pub fn is_protected_process(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n.is_empty() || SYSTEM.contains(&n.as_str()) || FRAGMENTS.iter().any(|f| n.contains(f))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_defaults_off() {
        let p = Profile::default();
        assert!(!p.power_plan && !p.fso_off && !p.ram_saver);
        assert_eq!(p.priority, Priority::Normal);
        assert!(!p.is_active());
        let back: Profile = serde_json::from_str("{}").unwrap();
        assert_eq!(back, p);
        assert_eq!(serde_json::to_string(&Priority::AboveNormal).unwrap(), "\"above_normal\"");
    }

    #[test]
    fn is_active_ignores_last_exe() {
        let p = Profile { last_exe: Some("C:/g/game.exe".into()), ..Default::default() };
        assert!(!p.is_active());
        assert!(Profile { power_plan: true, ..Default::default() }.is_active());
        assert!(Profile { priority: Priority::High, ..Default::default() }.is_active());
        assert!(Profile { fso_off: true, ..Default::default() }.is_active());
        assert!(Profile { ram_saver: true, ..Default::default() }.is_active());
    }

    #[test]
    fn protected_processes_rejected() {
        for n in ["svchost.exe", "explorer.exe", "csrss.exe", "aurum-app.exe", "EasyAntiCheat.exe", "vgc.exe", "BEService.exe"] {
            assert!(is_protected_process(n), "{n}");
        }
        assert!(is_protected_process("Doki Launcher.exe"));
        assert!(is_protected_process("BattlEye_Launcher.exe"));
        assert!(is_protected_process("  SVCHOST.EXE "));
        assert!(is_protected_process(""));
        assert!(!is_protected_process("Discord.exe"));
    }
}
