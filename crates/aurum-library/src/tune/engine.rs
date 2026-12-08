use super::journal::{Change, Journal, RegData};
use super::ops::SystemOps;
use super::profile::{is_protected_process, Priority, Profile};
use std::collections::HashSet;
use std::io;
use std::path::Path;

pub const HIGH_PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const ULTIMATE_PERFORMANCE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
/// Settings > Power mode > Best performance.
pub const BEST_PERFORMANCE_MODE: &str = "ded574b5-45a0-4f42-8737-46345c09c238";
const GPU_PREFS: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
const GAME_CONFIG: &str = r"System\GameConfigStore";
const GAME_DVR: &str = r"Software\Microsoft\Windows\CurrentVersion\GameDVR";
/// Power plan > Wireless Adapter Settings > Power Saving Mode (0 = maximum performance).
const WIFI_SUB: &str = "19cbb8fa-5279-450e-9fac-8a3d5fedd0c1";
const WIFI_POWER: &str = "12bbebe6-58d6-4636-95bb-3217ef867c1a";

/// Applies a profile around a game launch and undoes it from the journal.
pub struct Engine<'a> {
    ops: &'a dyn SystemOps,
    journal: &'a Journal,
}

impl<'a> Engine<'a> {
    pub fn new(ops: &'a dyn SystemOps, journal: &'a Journal) -> Engine<'a> {
        Engine { ops, journal }
    }
}

impl Engine<'_> {
    /// Power plan, fullscreen optimizations (needs `last_exe`), freezing. Returns Turkish
    /// descriptions of the steps that could not be applied; the launch goes on regardless.
    pub fn before_launch(&self, p: &Profile, freeze_list: &[String]) -> Vec<String> {
        let mut errs = Vec::new();
        if p.power_plan {
            if let Err(e) = self.raise_power_plan() {
                errs.push(not_applied("Power plan", e));
            }
        }
        if let (true, Some(exe)) = (p.fso_off, &p.last_exe) {
            if let Err(e) = self.disable_fso(exe) {
                errs.push(not_applied("Fullscreen setting", e));
            }
        }
        if p.ram_saver {
            self.freeze(freeze_list, &mut errs);
        }
        let mut step = |on: bool, name: &str, f: &dyn Fn() -> io::Result<()>| {
            if on {
                if let Err(e) = f() {
                    errs.push(not_applied(name, e));
                }
            }
        };
        if let Some(exe) = &p.last_exe {
            step(p.gpu_high || p.windowed_opt, "Graphics preference", &|| self.graphics_prefs(exe, p));
        }
        step(p.max_refresh, "Refresh rate", &|| self.raise_refresh());
        step(p.game_dvr_off, "Game DVR", &|| {
            self.reg_dword(GAME_CONFIG, "GameDVR_Enabled", 0)?;
            self.reg_dword(GAME_DVR, "AppCaptureEnabled", 0)
        });
        step(p.mouse_accel_off, "Mouse acceleration", &|| self.flat_mouse());
        step(p.wifi_power_off, "Wi-Fi power saving", &|| self.wifi_full_power());
        // The journal holds exactly what was changed; logged so a run can be checked afterwards.
        for c in self.journal.load().unwrap_or_default() {
            log::info!("applied: {c:?}");
        }
        errs
    }

    /// Per-exe graphics settings: dedicated GPU, windowed-game optimizations and VRR. Other
    /// settings the user keeps in the same value are left as they are.
    fn graphics_prefs(&self, exe: &Path, p: &Profile) -> io::Result<()> {
        let name = exe.to_string_lossy();
        let previous = self.ops.get_reg(GPU_PREFS, &name)?;
        let mut pairs: Vec<(String, String)> = match &previous {
            Some(RegData::Sz(s)) => s
                .split(';')
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                .collect(),
            _ => vec![],
        };
        let mut put = |k: &str, v: &str| match pairs.iter_mut().find(|(pk, _)| pk == k) {
            Some(slot) => slot.1 = v.to_string(),
            None => pairs.push((k.to_string(), v.to_string())),
        };
        if p.gpu_high {
            put("GpuPreference", "2");
        }
        if p.windowed_opt {
            put("SwapEffectUpgradeEnable", "1");
            put("VRROptimizeEnable", "1");
        }
        let value = RegData::Sz(pairs.iter().map(|(k, v)| format!("{k}={v};")).collect());
        if previous.as_ref() == Some(&value) {
            return Ok(());
        }
        self.journal.append(Change::Reg { key: GPU_PREFS.into(), name: name.into_owned(), previous })?;
        self.ops.set_reg(GPU_PREFS, &exe.to_string_lossy(), Some(&value))
    }

    fn reg_dword(&self, key: &str, name: &str, value: u32) -> io::Result<()> {
        let previous = self.ops.get_reg(key, name)?;
        if previous == Some(RegData::Dword(value)) {
            return Ok(());
        }
        self.journal.append(Change::Reg { key: key.into(), name: name.into(), previous })?;
        self.ops.set_reg(key, name, Some(&RegData::Dword(value)))
    }

    fn raise_refresh(&self) -> io::Result<()> {
        // Every display (a 240 Hz monitor next to a 144 Hz laptop screen gets each its own best).
        for (device, current, best) in self.ops.display_refresh()? {
            if best > current {
                self.journal.append(Change::Display { device: device.clone() })?;
                self.ops.set_display_refresh(&device, best)?;
            }
        }
        Ok(())
    }

    fn flat_mouse(&self) -> io::Result<()> {
        let previous = self.ops.mouse()?;
        if previous[2] == 0 {
            return Ok(());
        }
        self.journal.append(Change::Mouse { previous })?;
        self.ops.set_mouse([0, 0, 0])
    }

    fn wifi_full_power(&self) -> io::Result<()> {
        let (ac, dc) = self.ops.power_setting(WIFI_SUB, WIFI_POWER)?;
        if (ac, dc) == (0, 0) {
            return Ok(());
        }
        self.journal.append(Change::PowerSetting { sub: WIFI_SUB.into(), setting: WIFI_POWER.into(), ac, dc })?;
        self.ops.set_power_setting(WIFI_SUB, WIFI_POWER, 0, 0)
    }

    /// CPU priority. Not journaled: it ends with the process.
    pub fn on_game_process(&self, pid: u32, p: &Profile) -> Option<String> {
        if p.priority == Priority::Normal {
            return None;
        }
        match self.ops.set_priority(pid, p.priority) {
            Ok(()) => {
                log::info!("applied: CPU priority {:?} for pid {pid}", p.priority);
                None
            }
            Err(e) => Some(not_applied("CPU priority", e)),
        }
    }

    /// Undoes the journal newest first, then clears it, even if some steps failed.
    pub fn revert_all(&self) -> Vec<String> {
        let mut errs = Vec::new();
        let changes = self.journal.load().unwrap_or_else(|e| {
            errs.push(format!("Could not read change log: {e}"));
            vec![]
        });
        for c in changes.iter().rev() {
            match self.revert(c) {
                Ok(()) => log::info!("reverted: {c:?}"),
                Err(e) => errs.push(format!("Could not revert {}: {e}", label(c))),
            }
        }
        if let Err(e) = self.journal.clear() {
            errs.push(format!("Could not clear change log: {e}"));
        }
        for e in &errs {
            log::warn!("{e}");
        }
        errs
    }

    /// After a crash: reverts whatever the journal still holds. True if there was anything.
    pub fn recover_on_startup(&self) -> bool {
        if self.journal.load().is_ok_and(|c| c.is_empty()) {
            return false;
        }
        self.revert_all();
        true
    }

    fn raise_power_plan(&self) -> io::Result<()> {
        let current = self.ops.active_power_plan()?;
        if [HIGH_PERFORMANCE, ULTIMATE_PERFORMANCE].iter().any(|g| current.eq_ignore_ascii_case(g)) {
            return Ok(()); // the user's own choice: not changed, so nothing to revert
        }
        let plans = self.ops.available_power_plans()?;
        let has = |g: &str| plans.iter().any(|p| p.eq_ignore_ascii_case(g));
        // Newer laptops keep only Balanced: there the power mode slider does the job.
        let Some(target) = [ULTIMATE_PERFORMANCE, HIGH_PERFORMANCE].into_iter().find(|g| has(g)) else {
            return self.raise_power_mode();
        };
        self.journal.append(Change::PowerPlan { previous: current })?;
        self.ops.set_power_plan(target)
    }

    fn raise_power_mode(&self) -> io::Result<()> {
        let current = self.ops.power_overlay()?;
        if current.eq_ignore_ascii_case(BEST_PERFORMANCE_MODE) {
            return Ok(()); // already the user's own choice
        }
        self.journal.append(Change::PowerOverlay { previous: current })?;
        self.ops.set_power_overlay(BEST_PERFORMANCE_MODE)
    }

    fn disable_fso(&self, exe: &Path) -> io::Result<()> {
        let previous = self.ops.get_layer(exe)?;
        let kept = previous.as_deref().map(str::trim).filter(|v| !v.is_empty());
        if kept.is_some_and(|v| v.split_whitespace().any(|f| f.eq_ignore_ascii_case(FSO_FLAG))) {
            return Ok(());
        }
        // Keep the user's other compatibility flags (e.g. HIGHDPIAWARE) while the game runs.
        let value = match kept {
            Some(v) => format!("{v} {FSO_FLAG}"),
            None => format!("~ {FSO_FLAG}"),
        };
        self.journal.append(Change::Layer { exe: exe.to_path_buf(), previous })?;
        self.ops.set_layer(exe, Some(&value))
    }

    fn freeze(&self, names: &[String], errs: &mut Vec<String>) {
        let mut seen = HashSet::new();
        for name in names {
            if is_protected_process(name) {
                log::warn!("korumalı süreç dondurulmaz: {name}");
                continue;
            }
            for pid in self.ops.find_processes(name) {
                if pid == 0 || pid == 4 || pid == std::process::id() || !seen.insert(pid) {
                    continue;
                }
                if let Err(e) = self.freeze_one(pid, name) {
                    errs.push(not_applied(&format!("{name} dondurma"), e));
                }
            }
        }
    }

    fn freeze_one(&self, pid: u32, name: &str) -> io::Result<()> {
        let start = self.ops.process_start_time(pid).ok_or_else(|| io::Error::other("could not read process info"))?;
        self.journal.append(Change::Suspended { pid, start, name: name.into() })?;
        self.ops.suspend(pid)
    }

    fn revert(&self, c: &Change) -> io::Result<()> {
        match c {
            Change::PowerPlan { previous } => self.ops.set_power_plan(previous),
            Change::PowerOverlay { previous } => self.ops.set_power_overlay(previous),
            Change::Reg { key, name, previous } => self.ops.set_reg(key, name, previous.as_ref()),
            Change::Display { device } => self.ops.reset_display(device),
            Change::Mouse { previous } => self.ops.set_mouse(*previous),
            Change::PowerSetting { sub, setting, ac, dc } => self.ops.set_power_setting(sub, setting, *ac, *dc),
            Change::Layer { exe, previous } => self.ops.set_layer(exe, previous.as_deref()),
            // Gone, or the pid now belongs to another process: never resume a stranger.
            Change::Suspended { pid, start, .. } if self.ops.process_start_time(*pid) != Some(*start) => Ok(()),
            Change::Suspended { pid, .. } => self.ops.resume(*pid),
        }
    }
}

const FSO_FLAG: &str = "DISABLEDXMAXIMIZEDWINDOWEDMODE";

fn not_applied(step: &str, e: io::Error) -> String {
    format!("Could not apply {step}: {e}")
}

fn label(c: &Change) -> String {
    match c {
        Change::PowerPlan { .. } => "Power plan".into(),
        Change::PowerOverlay { .. } => "Power mode".into(),
        Change::Reg { name, .. } => format!("setting {name}"),
        Change::Display { .. } => "Refresh rate".into(),
        Change::Mouse { .. } => "Mouse acceleration".into(),
        Change::PowerSetting { .. } => "Wi-Fi power saving".into(),
        Change::Layer { .. } => "Fullscreen setting".into(),
        Change::Suspended { name, .. } => format!("{name} devam ettirme"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tune::Priority;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::io;
    use std::path::{Path, PathBuf};

    const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
    const FSO: &str = "~ DISABLEDXMAXIMIZEDWINDOWEDMODE";

    #[derive(Default)]
    struct Fake {
        active: RefCell<String>,
        overlay: RefCell<String>,
        regs: RefCell<HashMap<(String, String), RegData>>,
        /// (device, current Hz, best Hz, saved Hz)
        hz: RefCell<Vec<(String, u32, u32, u32)>>,
        mouse: RefCell<[i32; 3]>,
        wifi: RefCell<(u32, u32)>,
        plans: Vec<&'static str>,
        layers: RefCell<HashMap<PathBuf, String>>,
        /// pid -> (name, start time)
        procs: RefCell<HashMap<u32, (String, u64)>>,
        suspended: RefCell<Vec<u32>>,
        priorities: RefCell<Vec<(u32, Priority)>>,
        /// Every mutating call, in order.
        calls: RefCell<Vec<String>>,
        fail: Vec<&'static str>,
        panic_on_change: bool,
    }

    impl Fake {
        fn new(active: &str, plans: &[&'static str]) -> Fake {
            Fake { active: RefCell::new(active.into()), plans: plans.to_vec(), ..Default::default() }
        }
        fn with_procs(self, procs: &[(u32, &str, u64)]) -> Fake {
            *self.procs.borrow_mut() = procs.iter().map(|&(pid, n, s)| (pid, (n.to_string(), s))).collect();
            self
        }
        fn change(&self, op: &'static str, detail: String) -> io::Result<()> {
            if self.panic_on_change {
                panic!("sistem çağrısı sırasında çökme");
            }
            self.calls.borrow_mut().push(format!("{op} {detail}"));
            if self.fail.contains(&op) {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            Ok(())
        }
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl SystemOps for Fake {
        fn active_power_plan(&self) -> io::Result<String> {
            Ok(self.active.borrow().clone())
        }
        fn set_power_plan(&self, guid: &str) -> io::Result<()> {
            self.change("set_power_plan", guid.into())?;
            *self.active.borrow_mut() = guid.into();
            Ok(())
        }
        fn available_power_plans(&self) -> io::Result<Vec<String>> {
            Ok(self.plans.iter().map(|s| s.to_string()).collect())
        }
        fn power_overlay(&self) -> io::Result<String> {
            Ok(self.overlay.borrow().clone())
        }
        fn get_reg(&self, key: &str, name: &str) -> io::Result<Option<RegData>> {
            Ok(self.regs.borrow().get(&(key.to_string(), name.to_string())).cloned())
        }
        fn set_reg(&self, key: &str, name: &str, value: Option<&RegData>) -> io::Result<()> {
            self.change("set_reg", format!("{name} {value:?}"))?;
            let k = (key.to_string(), name.to_string());
            match value {
                Some(v) => self.regs.borrow_mut().insert(k, v.clone()),
                None => self.regs.borrow_mut().remove(&k),
            };
            Ok(())
        }
        fn display_refresh(&self) -> io::Result<Vec<(String, u32, u32)>> {
            Ok(self.hz.borrow().iter().map(|(d, cur, best, _)| (d.clone(), *cur, *best)).collect())
        }
        fn set_display_refresh(&self, device: &str, hz: u32) -> io::Result<()> {
            self.change("set_display_refresh", format!("{device} {hz}"))?;
            self.hz.borrow_mut().iter_mut().filter(|d| d.0 == device).for_each(|d| d.1 = hz);
            Ok(())
        }
        fn reset_display(&self, device: &str) -> io::Result<()> {
            self.change("reset_display", device.into())?;
            self.hz.borrow_mut().iter_mut().filter(|d| d.0 == device).for_each(|d| d.1 = d.3);
            Ok(())
        }
        fn mouse(&self) -> io::Result<[i32; 3]> {
            Ok(*self.mouse.borrow())
        }
        fn set_mouse(&self, v: [i32; 3]) -> io::Result<()> {
            self.change("set_mouse", format!("{v:?}"))?;
            *self.mouse.borrow_mut() = v;
            Ok(())
        }
        fn power_setting(&self, _sub: &str, _setting: &str) -> io::Result<(u32, u32)> {
            Ok(*self.wifi.borrow())
        }
        fn set_power_setting(&self, _sub: &str, _setting: &str, ac: u32, dc: u32) -> io::Result<()> {
            self.change("set_power_setting", format!("{ac} {dc}"))?;
            *self.wifi.borrow_mut() = (ac, dc);
            Ok(())
        }
        fn set_power_overlay(&self, guid: &str) -> io::Result<()> {
            self.change("set_power_overlay", guid.into())?;
            *self.overlay.borrow_mut() = guid.into();
            Ok(())
        }
        fn set_priority(&self, pid: u32, p: Priority) -> io::Result<()> {
            self.change("set_priority", pid.to_string())?;
            self.priorities.borrow_mut().push((pid, p));
            Ok(())
        }
        fn process_start_time(&self, pid: u32) -> Option<u64> {
            self.procs.borrow().get(&pid).map(|p| p.1)
        }
        fn find_processes(&self, name: &str) -> Vec<u32> {
            let mut v: Vec<u32> =
                self.procs.borrow().iter().filter(|(_, p)| p.0.eq_ignore_ascii_case(name)).map(|(pid, _)| *pid).collect();
            v.sort();
            v
        }
        fn suspend(&self, pid: u32) -> io::Result<()> {
            self.change("suspend", pid.to_string())?;
            self.suspended.borrow_mut().push(pid);
            Ok(())
        }
        fn resume(&self, pid: u32) -> io::Result<()> {
            self.change("resume", pid.to_string())?;
            self.suspended.borrow_mut().retain(|&p| p != pid);
            Ok(())
        }
        fn get_layer(&self, exe: &Path) -> io::Result<Option<String>> {
            Ok(self.layers.borrow().get(exe).cloned())
        }
        fn set_layer(&self, exe: &Path, value: Option<&str>) -> io::Result<()> {
            self.change("set_layer", format!("{value:?}"))?;
            match value {
                Some(v) => self.layers.borrow_mut().insert(exe.into(), v.into()),
                None => self.layers.borrow_mut().remove(exe),
            };
            Ok(())
        }
    }

    fn journal() -> (tempfile::TempDir, Journal) {
        let dir = tempfile::tempdir().unwrap();
        let j = Journal::new(dir.path().join("tune-journal.json"));
        (dir, j)
    }

    fn power() -> Profile {
        Profile { power_plan: true, ..Default::default() }
    }

    fn fso(exe: &str) -> Profile {
        Profile { fso_off: true, last_exe: Some(exe.into()), ..Default::default() }
    }

    fn ram() -> Profile {
        Profile { ram_saver: true, ..Default::default() }
    }

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn smoothness_settings_apply_and_all_revert() {
        let (_d, j) = journal();
        let exe = "C:/g/game.exe";
        let ops = Fake::new(BALANCED, &[BALANCED, HIGH_PERFORMANCE]);
        // The user already keeps a graphics setting for this exe: it must survive.
        ops.regs.borrow_mut().insert((GPU_PREFS.into(), exe.into()), RegData::Sz("AutoHDREnable=1;".into()));
        ops.regs.borrow_mut().insert((GAME_CONFIG.into(), "GameDVR_Enabled".into()), RegData::Dword(1));
        *ops.hz.borrow_mut() = vec![("D1".into(), 144, 144, 144), ("D2".into(), 60, 240, 60)];
        *ops.mouse.borrow_mut() = [6, 10, 1];
        *ops.wifi.borrow_mut() = (0, 2);
        let p = Profile {
            gpu_high: true,
            windowed_opt: true,
            max_refresh: true,
            game_dvr_off: true,
            mouse_accel_off: true,
            wifi_power_off: true,
            last_exe: Some(exe.into()),
            ..Default::default()
        };
        assert!(p.is_active());
        let e = Engine::new(&ops, &j);
        assert!(e.before_launch(&p, &[]).is_empty());
        assert_eq!(
            ops.regs.borrow()[&(GPU_PREFS.to_string(), exe.to_string())],
            RegData::Sz("AutoHDREnable=1;GpuPreference=2;SwapEffectUpgradeEnable=1;VRROptimizeEnable=1;".into())
        );
        assert_eq!(ops.regs.borrow()[&(GAME_CONFIG.to_string(), "GameDVR_Enabled".to_string())], RegData::Dword(0));
        assert_eq!(ops.regs.borrow()[&(GAME_DVR.to_string(), "AppCaptureEnabled".to_string())], RegData::Dword(0));
        assert_eq!(ops.hz.borrow().iter().map(|d| d.1).collect::<Vec<_>>(), [144, 240]); // only the one below its best
        assert_eq!((*ops.mouse.borrow(), *ops.wifi.borrow()), ([0, 0, 0], (0, 0)));

        assert!(e.revert_all().is_empty());
        assert_eq!(ops.regs.borrow()[&(GPU_PREFS.to_string(), exe.to_string())], RegData::Sz("AutoHDREnable=1;".into()));
        assert_eq!(ops.regs.borrow()[&(GAME_CONFIG.to_string(), "GameDVR_Enabled".to_string())], RegData::Dword(1));
        assert!(!ops.regs.borrow().contains_key(&(GAME_DVR.to_string(), "AppCaptureEnabled".to_string())));
        assert_eq!(ops.hz.borrow().iter().map(|d| d.1).collect::<Vec<_>>(), [144, 60]);
        assert_eq!((*ops.mouse.borrow(), *ops.wifi.borrow()), ([6, 10, 1], (0, 2)));
        assert!(j.load().unwrap().is_empty());
    }

    #[test]
    fn settings_already_as_wanted_are_not_touched() {
        let (_d, j) = journal();
        let ops = Fake::new(BALANCED, &[BALANCED]);
        *ops.hz.borrow_mut() = vec![("D1".into(), 165, 165, 165)];
        let p = Profile { max_refresh: true, mouse_accel_off: true, wifi_power_off: true, ..Default::default() };
        assert!(Engine::new(&ops, &j).before_launch(&p, &[]).is_empty());
        assert!(ops.calls().is_empty() && j.load().unwrap().is_empty());
    }

    #[test]
    fn only_balanced_uses_the_best_performance_power_mode_and_reverts_it() {
        let (_d, j) = journal();
        let zero = "00000000-0000-0000-0000-000000000000";
        let ops = Fake::new(BALANCED, &[BALANCED]);
        *ops.overlay.borrow_mut() = zero.into();
        let e = Engine::new(&ops, &j);
        assert!(e.before_launch(&power(), &[]).is_empty());
        assert_eq!((ops.active.borrow().as_str(), ops.overlay.borrow().as_str()), (BALANCED, BEST_PERFORMANCE_MODE));
        assert_eq!(j.load().unwrap(), [Change::PowerOverlay { previous: zero.into() }]);
        assert!(e.revert_all().is_empty());
        assert_eq!(*ops.overlay.borrow(), zero);
        // Already on Best performance: the user's choice is left alone.
        let ops = Fake::new(BALANCED, &[BALANCED]);
        *ops.overlay.borrow_mut() = BEST_PERFORMANCE_MODE.into();
        assert!(Engine::new(&ops, &j).before_launch(&power(), &[]).is_empty());
        assert!(ops.calls().is_empty() && j.load().unwrap().is_empty());
    }

    #[test]
    fn applies_power_plan_and_reverts() {
        let (_d, j) = journal();
        let ops = Fake::new(BALANCED, &[BALANCED, HIGH_PERFORMANCE]);
        let e = Engine::new(&ops, &j);
        assert!(e.before_launch(&power(), &[]).is_empty());
        assert_eq!(*ops.active.borrow(), HIGH_PERFORMANCE);
        assert_eq!(j.load().unwrap(), [Change::PowerPlan { previous: BALANCED.into() }]);
        assert!(e.revert_all().is_empty());
        assert_eq!(*ops.active.borrow(), BALANCED);
        assert!(j.load().unwrap().is_empty());
        // Idempotent: nothing left to do.
        assert!(e.revert_all().is_empty());
        assert_eq!(ops.calls().len(), 2);
    }

    #[test]
    fn power_plan_noop_when_already_high() {
        let (_d, j) = journal();
        for active in [HIGH_PERFORMANCE, ULTIMATE_PERFORMANCE] {
            let ops = Fake::new(&active.to_uppercase(), &[BALANCED, HIGH_PERFORMANCE, ULTIMATE_PERFORMANCE]);
            let e = Engine::new(&ops, &j);
            assert!(e.before_launch(&power(), &[]).is_empty());
            assert!(j.load().unwrap().is_empty());
            assert!(e.revert_all().is_empty());
            assert!(ops.calls().is_empty());
        }
    }

    #[test]
    fn prefers_ultimate_when_available() {
        let (_d, j) = journal();
        let ops = Fake::new(BALANCED, &[BALANCED, HIGH_PERFORMANCE, ULTIMATE_PERFORMANCE]);
        let e = Engine::new(&ops, &j);
        assert!(e.before_launch(&power(), &[]).is_empty());
        assert_eq!(*ops.active.borrow(), ULTIMATE_PERFORMANCE);
        e.revert_all();
        assert_eq!(*ops.active.borrow(), BALANCED);
    }

    #[test]
    fn fso_sets_and_restores_previous_value() {
        let (_d, j) = journal();
        let exe = Path::new(r"C:\Games\g.exe");
        let ops = Fake::new(BALANCED, &[]);
        ops.layers.borrow_mut().insert(exe.into(), "~ HIGHDPIAWARE".into());
        let e = Engine::new(&ops, &j);
        assert!(e.before_launch(&fso(r"C:\Games\g.exe"), &[]).is_empty());
        // Existing flags are kept while the game runs.
        assert_eq!(ops.layers.borrow()[exe], "~ HIGHDPIAWARE DISABLEDXMAXIMIZEDWINDOWEDMODE");
        assert!(e.revert_all().is_empty());
        assert_eq!(ops.layers.borrow()[exe], "~ HIGHDPIAWARE");
        // Already disabled by the user: left alone.
        ops.layers.borrow_mut().insert(exe.into(), FSO.into());
        e.before_launch(&fso(r"C:\Games\g.exe"), &[]);
        assert!(j.load().unwrap().is_empty());
    }

    #[test]
    fn fso_removes_value_when_none_before() {
        let (_d, j) = journal();
        let exe = Path::new(r"C:\Games\g.exe");
        let ops = Fake::new(BALANCED, &[]);
        let e = Engine::new(&ops, &j);
        // Exe not known yet (Steam URI launch): silently skipped.
        assert!(e.before_launch(&Profile { fso_off: true, ..Default::default() }, &[]).is_empty());
        assert!(ops.calls().is_empty());
        assert!(e.before_launch(&fso(r"C:\Games\g.exe"), &[]).is_empty());
        assert_eq!(ops.layers.borrow()[exe], FSO);
        assert!(e.revert_all().is_empty());
        assert!(ops.layers.borrow().is_empty());
    }

    #[test]
    fn freezes_listed_apps_and_resumes() {
        let (_d, j) = journal();
        let ops = Fake::new(BALANCED, &[]).with_procs(&[(100, "Discord.exe", 1), (104, "discord.exe", 2), (200, "Spotify.exe", 3)]);
        let e = Engine::new(&ops, &j);
        // RAM saver off: the list is not touched.
        assert!(e.before_launch(&Profile::default(), &names(&["Discord.exe"])).is_empty());
        assert!(ops.calls().is_empty());
        // Duplicates in the list freeze once.
        assert!(e.before_launch(&ram(), &names(&["Discord.exe", "DISCORD.EXE"])).is_empty());
        assert_eq!(*ops.suspended.borrow(), [100, 104]);
        assert_eq!(j.load().unwrap().len(), 2);
        assert!(e.revert_all().is_empty());
        assert!(ops.suspended.borrow().is_empty());
        assert_eq!(ops.calls(), ["suspend 100", "suspend 104", "resume 104", "resume 100"]);
    }

    #[test]
    fn never_freezes_protected() {
        let (_d, j) = journal();
        let me = std::process::id();
        let ops = Fake::new(BALANCED, &[]).with_procs(&[
            (8, "svchost.exe", 1),
            (12, "EasyAntiCheat.exe", 1),
            (4, "Foo.exe", 1),
            (0, "Foo.exe", 1),
            (me, "Foo.exe", 1),
            (300, "Foo.exe", 1),
        ]);
        let e = Engine::new(&ops, &j);
        e.before_launch(&ram(), &names(&["svchost.exe", "EasyAntiCheat.exe", "Foo.exe"]));
        assert_eq!(*ops.suspended.borrow(), [300]);
    }

    #[test]
    fn resume_skips_reused_pid() {
        let (_d, j) = journal();
        let ops = Fake::new(BALANCED, &[]).with_procs(&[(100, "Discord.exe", 1), (104, "Discord.exe", 2)]);
        let e = Engine::new(&ops, &j);
        e.before_launch(&ram(), &names(&["Discord.exe"]));
        // 100 exited and its pid went to another process; 104 exited for good.
        *ops.procs.borrow_mut() = [(100, ("Other.exe".to_string(), 9))].into();
        assert!(e.revert_all().is_empty());
        assert!(!ops.calls().iter().any(|c| c.starts_with("resume")));
        assert!(j.load().unwrap().is_empty());
    }

    #[test]
    fn recovers_from_leftover_journal() {
        let (_d, j) = journal();
        let exe = PathBuf::from(r"C:\Games\g.exe");
        // A previous Doki applied everything, then crashed.
        j.append(Change::PowerPlan { previous: BALANCED.into() }).unwrap();
        j.append(Change::Layer { exe: exe.clone(), previous: None }).unwrap();
        j.append(Change::Suspended { pid: 100, start: 7, name: "Discord.exe".into() }).unwrap();
        let ops = Fake::new(HIGH_PERFORMANCE, &[]).with_procs(&[(100, "Discord.exe", 7)]);
        ops.layers.borrow_mut().insert(exe, FSO.into());
        ops.suspended.borrow_mut().push(100);
        let e = Engine::new(&ops, &j);
        assert!(e.recover_on_startup());
        assert_eq!(ops.calls(), ["resume 100", "set_layer None", format!("set_power_plan {BALANCED}").as_str()]);
        assert!(ops.layers.borrow().is_empty() && ops.suspended.borrow().is_empty());
        assert!(j.load().unwrap().is_empty());
        assert!(!e.recover_on_startup());
    }

    #[test]
    fn journal_written_before_change() {
        let (_d, j) = journal();
        let ops = Fake { panic_on_change: true, ..Fake::new(BALANCED, &[BALANCED, HIGH_PERFORMANCE]) };
        let e = Engine::new(&ops, &j);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| e.before_launch(&power(), &[])));
        assert!(r.is_err());
        assert_eq!(j.load().unwrap(), [Change::PowerPlan { previous: BALANCED.into() }]);
    }

    #[test]
    fn failed_step_reported_not_fatal() {
        let (_d, j) = journal();
        let exe = Path::new(r"C:\Games\g.exe");
        let ops = Fake {
            fail: vec!["set_power_plan", "suspend", "set_priority"],
            ..Fake::new(BALANCED, &[BALANCED, HIGH_PERFORMANCE])
        }
        .with_procs(&[(100, "Discord.exe", 1)]);
        let e = Engine::new(&ops, &j);
        let p = Profile { power_plan: true, fso_off: true, ram_saver: true, last_exe: Some(exe.into()), ..Default::default() };
        let errs = e.before_launch(&p, &names(&["Discord.exe"]));
        assert_eq!(errs.len(), 2, "{errs:?}");
        assert!(errs.iter().all(|m| m.contains("Could not apply")), "{errs:?}");
        assert_eq!(ops.layers.borrow()[exe], FSO);
        let msg = e.on_game_process(500, &Profile { priority: Priority::High, ..Default::default() });
        assert!(msg.is_some_and(|m| m.contains("Could not apply")));
        // Revert still runs every step and clears the journal.
        e.revert_all();
        assert!(ops.layers.borrow().is_empty());
        assert!(j.load().unwrap().is_empty());
    }

    #[test]
    fn priority_applied_to_game_process() {
        let (_d, j) = journal();
        let ops = Fake::new(BALANCED, &[]);
        let e = Engine::new(&ops, &j);
        assert_eq!(e.on_game_process(500, &Profile::default()), None);
        assert!(ops.calls().is_empty());
        assert_eq!(e.on_game_process(500, &Profile { priority: Priority::AboveNormal, ..Default::default() }), None);
        assert_eq!(*ops.priorities.borrow(), [(500, Priority::AboveNormal)]);
        assert!(j.load().unwrap().is_empty());
    }
}
