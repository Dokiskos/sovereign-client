use super::journal::RegData;
use super::profile::{is_protected_process, Priority};
use std::io;
use std::path::{Path, PathBuf};

/// Everything the engine changes on the system; tests use a fake.
pub trait SystemOps {
    /// Active power plan GUID.
    fn active_power_plan(&self) -> io::Result<String>;
    fn set_power_plan(&self, guid: &str) -> io::Result<()>;
    fn available_power_plans(&self) -> io::Result<Vec<String>>;
    /// Power mode overlay GUID (Settings > Power mode); all zeros means Balanced.
    fn power_overlay(&self) -> io::Result<String>;
    fn set_power_overlay(&self, guid: &str) -> io::Result<()>;
    fn set_priority(&self, pid: u32, p: Priority) -> io::Result<()>;
    /// Process creation time (FILETIME ticks); None if gone or unreadable.
    fn process_start_time(&self, pid: u32) -> Option<u64>;
    fn find_processes(&self, name: &str) -> Vec<u32>;
    fn suspend(&self, pid: u32) -> io::Result<()>;
    fn resume(&self, pid: u32) -> io::Result<()>;
    /// HKCU AppCompatFlags\Layers value for this exe.
    fn get_layer(&self, exe: &Path) -> io::Result<Option<String>>;
    /// None deletes the value.
    fn set_layer(&self, exe: &Path, value: Option<&str>) -> io::Result<()>;
    /// An HKCU value; None when missing.
    fn get_reg(&self, key: &str, name: &str) -> io::Result<Option<RegData>>;
    /// None deletes the value.
    fn set_reg(&self, key: &str, name: &str, value: Option<&RegData>) -> io::Result<()>;
    /// Every display on the desktop: (device name, current Hz, highest Hz at its current resolution).
    fn display_refresh(&self) -> io::Result<Vec<(String, u32, u32)>>;
    /// Switches one display to `hz` for this session only (nothing saved).
    fn set_display_refresh(&self, device: &str, hz: u32) -> io::Result<()>;
    /// Puts one display back to its saved mode.
    fn reset_display(&self, device: &str) -> io::Result<()>;
    /// [threshold1, threshold2, acceleration]; acceleration 0 = "enhance pointer precision" off.
    fn mouse(&self) -> io::Result<[i32; 3]>;
    /// For this session only (not saved to the user's profile).
    fn set_mouse(&self, v: [i32; 3]) -> io::Result<()>;
    /// (AC, DC) value index of a setting in the active power plan.
    fn power_setting(&self, sub: &str, setting: &str) -> io::Result<(u32, u32)>;
    fn set_power_setting(&self, sub: &str, setting: &str, ac: u32, dc: u32) -> io::Result<()>;
}

/// The real system: powercfg, Win32 process APIs and the HKCU registry. Needs no admin rights.
pub struct WindowsOps;

const LAYERS: &str = r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";

fn windows_dir() -> PathBuf {
    std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into())
}

fn lower(p: &Path) -> PathBuf {
    PathBuf::from(p.to_string_lossy().to_lowercase())
}

/// GUIDs (lowercase) in the order they appear in powercfg output; the text around them is localized.
pub(crate) fn parse_guids(text: &str) -> Vec<String> {
    let is_guid = |w: &str| {
        w.len() == 36
            && w.char_indices().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
    };
    text.split(|c: char| !(c.is_ascii_hexdigit() || c == '-')).filter(|w| is_guid(w)).map(str::to_lowercase).collect()
}

/// Last line of defence before NtSuspendProcess: system pids, Doki itself and its parent,
/// protected names and anything under the Windows directory. Unknown parent or exe -> refuse.
pub(crate) fn suspend_forbidden(pid: u32, me: u32, parent: Option<u32>, exe: Option<&Path>, windir: &Path) -> bool {
    let Some(exe) = exe else { return true };
    pid == 0
        || pid == 4
        || pid == me
        || parent.is_none_or(|p| p == pid)
        || lower(exe).starts_with(lower(windir))
        || exe.file_name().is_none_or(|n| is_protected_process(&n.to_string_lossy()))
}

fn powercfg(args: &[&str]) -> io::Result<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new(windows_dir().join(r"System32\powercfg.exe"))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(text)
    } else {
        Err(io::Error::other(format!("powercfg {}: {}", args.join(" "), text.trim())))
    }
}

mod win {
    use std::io;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_SUSPEND_RESUME};

    pub struct Handle(pub HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle came from a successful OpenProcess and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub fn open(access: PROCESS_ACCESS_RIGHTS, pid: u32) -> io::Result<Handle> {
        // SAFETY: plain Win32 call; a null result is checked below.
        let h = unsafe { OpenProcess(access, 0, pid) };
        if h.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Handle(h))
        }
    }

    /// `display_mode` index of the display's current mode (ENUM_CURRENT_SETTINGS).
    pub const CURRENT: u32 = u32::MAX;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Device names (like `\\.\DISPLAY1`) of the displays that are part of the desktop.
    pub fn displays() -> Vec<String> {
        use windows_sys::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP};
        let mut out = vec![];
        for i in 0.. {
            // SAFETY: DISPLAY_DEVICEW is plain data; zeroed and sized as the API requires.
            let mut d: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
            d.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            // SAFETY: null = list adapters; `d` is a valid, sized DISPLAY_DEVICEW.
            if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut d, 0) } == 0 {
                break;
            }
            if d.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP != 0 {
                let len = d.DeviceName.iter().position(|&c| c == 0).unwrap_or(d.DeviceName.len());
                out.push(String::from_utf16_lossy(&d.DeviceName[..len]));
            }
        }
        out
    }

    /// Mode `i` of `device` (or its current one); None past the last mode.
    pub fn display_mode(device: &str, i: u32) -> io::Result<Option<windows_sys::Win32::Graphics::Gdi::DEVMODEW>> {
        use windows_sys::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW};
        // SAFETY: DEVMODEW is plain data; zeroed and sized as the API requires.
        let mut m: DEVMODEW = unsafe { std::mem::zeroed() };
        m.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        let name = wide(device);
        // SAFETY: NUL-terminated device name; `m` is a valid, sized DEVMODEW.
        let ok = unsafe { EnumDisplaySettingsW(name.as_ptr(), i, &mut m) } != 0;
        Ok(ok.then_some(m))
    }

    /// Applies `m` to `device` for this session only, or (None) restores its saved mode.
    pub fn change_display(device: &str, m: Option<&windows_sys::Win32::Graphics::Gdi::DEVMODEW>) -> io::Result<()> {
        use windows_sys::Win32::Graphics::Gdi::{ChangeDisplaySettingsExW, DISP_CHANGE_SUCCESSFUL};
        let ptr = m.map_or(std::ptr::null(), |m| m as *const _);
        let name = wide(device);
        // SAFETY: NUL-terminated device name; flags 0 = dynamic change, nothing written to the registry.
        let r = unsafe { ChangeDisplaySettingsExW(name.as_ptr(), ptr, std::ptr::null_mut(), 0, std::ptr::null()) };
        if r == DISP_CHANGE_SUCCESSFUL {
            Ok(())
        } else {
            Err(io::Error::other(format!("display change refused ({r})")))
        }
    }

    /// Reads (None) or sets the power mode overlay through powrprof's PowerGetActualOverlayScheme /
    /// PowerSetActiveOverlayScheme (not in the Win32 headers, so looked up at runtime).
    pub fn overlay(set: Option<&str>) -> io::Result<String> {
        use windows_sys::core::GUID;
        use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
        let name: Vec<u16> = "powrprof.dll\0".encode_utf16().collect();
        // SAFETY: NUL-terminated name; powrprof is a system DLL that stays loaded.
        let lib = unsafe { LoadLibraryW(name.as_ptr()) };
        if lib.is_null() {
            return Err(io::Error::last_os_error());
        }
        let find = |f: &[u8]| {
            // SAFETY: `lib` is loaded and `f` is NUL-terminated.
            unsafe { GetProcAddress(lib, f.as_ptr()) }.ok_or_else(|| io::Error::other("power mode is not available on this Windows"))
        };
        let status = match set {
            None => {
                let f = find(b"PowerGetActualOverlayScheme\0")?;
                // SAFETY: documented by its users as DWORD (GUID*).
                let f: unsafe extern "system" fn(*mut GUID) -> u32 = unsafe { std::mem::transmute(f) };
                let mut g = GUID::from_u128(0);
                // SAFETY: `g` is a valid out pointer for the call.
                let r = unsafe { f(&mut g) };
                if r == 0 {
                    return Ok(format_guid(&g));
                }
                r
            }
            Some(s) => {
                let g = parse_guid(s).ok_or_else(|| io::Error::other(format!("bad GUID {s}")))?;
                let f = find(b"PowerSetActiveOverlayScheme\0")?;
                // SAFETY: documented by its users as DWORD (GUID) — the GUID by value.
                let f: unsafe extern "system" fn(GUID) -> u32 = unsafe { std::mem::transmute(f) };
                // SAFETY: plain call with a valid GUID.
                unsafe { f(g) }
            }
        };
        if status == 0 { Ok(set.unwrap_or_default().to_string()) } else { Err(io::Error::from_raw_os_error(status as i32)) }
    }

    fn format_guid(g: &windows_sys::core::GUID) -> String {
        let d = g.data4;
        format!(
            "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            g.data1, g.data2, g.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]
        )
    }

    fn parse_guid(s: &str) -> Option<windows_sys::core::GUID> {
        let hex: String = s.chars().filter(|c| *c != '-').collect();
        (hex.len() == 32).then(|| u128::from_str_radix(&hex, 16).ok()).flatten().map(windows_sys::core::GUID::from_u128)
    }

    /// Calls ntdll's NtSuspendProcess / NtResumeProcess (not in the Win32 headers, so looked up at runtime).
    pub fn nt_process_call(func: &std::ffi::CStr, pid: u32) -> io::Result<()> {
        let h = open(PROCESS_SUSPEND_RESUME, pid)?;
        let ntdll: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
        // SAFETY: ntdll is mapped into every process; both strings are NUL-terminated.
        let f = unsafe { GetProcAddress(GetModuleHandleW(ntdll.as_ptr()), func.as_ptr().cast()) }
            .ok_or_else(|| io::Error::other(format!("{func:?} not found in ntdll")))?;
        // SAFETY: both functions take one process HANDLE and return an NTSTATUS.
        let f: unsafe extern "system" fn(HANDLE) -> i32 = unsafe { std::mem::transmute(f) };
        // SAFETY: `h` is a valid handle with PROCESS_SUSPEND_RESUME access.
        let status = unsafe { f(h.0) };
        if status < 0 {
            Err(io::Error::other(format!("NTSTATUS {status:#010x}")))
        } else {
            Ok(())
        }
    }
}

/// Parent pid of this process and exe path of `pid`, for `suspend_forbidden`.
fn guard_info(pid: u32) -> (Option<u32>, Option<PathBuf>) {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let me = Pid::from_u32(std::process::id());
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[Pid::from_u32(pid), me]),
        false, // true would drop the freshly listed entries (sysinfo 0.37)
        ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
    );
    let parent = sys.process(me).and_then(|p| p.parent()).map(|p| p.as_u32());
    (parent, sys.process(Pid::from_u32(pid)).and_then(|p| p.exe()).map(Path::to_path_buf))
}

impl SystemOps for WindowsOps {
    fn power_overlay(&self) -> io::Result<String> {
        win::overlay(None)
    }

    fn set_power_overlay(&self, guid: &str) -> io::Result<()> {
        win::overlay(Some(guid)).map(drop)
    }

    fn active_power_plan(&self) -> io::Result<String> {
        parse_guids(&powercfg(&["/getactivescheme"])?)
            .into_iter()
            .next()
            .ok_or_else(|| io::Error::other("could not read active power plan"))
    }

    fn set_power_plan(&self, guid: &str) -> io::Result<()> {
        powercfg(&["/setactive", guid]).map(drop)
    }

    fn available_power_plans(&self) -> io::Result<Vec<String>> {
        Ok(parse_guids(&powercfg(&["/list"])?))
    }

    fn set_priority(&self, pid: u32, p: Priority) -> io::Result<()> {
        use windows_sys::Win32::System::Threading::{
            SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
            PROCESS_SET_INFORMATION,
        };
        // No realtime class on purpose: it can starve input and audio.
        let class = match p {
            Priority::Normal => NORMAL_PRIORITY_CLASS,
            Priority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
            Priority::High => HIGH_PRIORITY_CLASS,
        };
        let h = win::open(PROCESS_SET_INFORMATION, pid)?;
        // SAFETY: valid handle with PROCESS_SET_INFORMATION access.
        if unsafe { SetPriorityClass(h.0, class) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn process_start_time(&self, pid: u32) -> Option<u64> {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{GetProcessTimes, PROCESS_QUERY_LIMITED_INFORMATION};
        let h = win::open(PROCESS_QUERY_LIMITED_INFORMATION, pid).ok()?;
        let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
        // SAFETY: valid handle; all four out-pointers are live locals.
        let ok = unsafe { GetProcessTimes(h.0, &mut created, &mut exited, &mut kernel, &mut user) };
        (ok != 0).then(|| (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }

    fn find_processes(&self, name: &str) -> Vec<u32> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
        let mut sys = System::new();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        sys.processes()
            .iter()
            .filter(|(_, p)| p.name().to_string_lossy().eq_ignore_ascii_case(name))
            .map(|(pid, _)| pid.as_u32())
            .collect()
    }

    fn suspend(&self, pid: u32) -> io::Result<()> {
        let (parent, exe) = guard_info(pid);
        if suspend_forbidden(pid, std::process::id(), parent, exe.as_deref(), &windows_dir()) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "protected process"));
        }
        win::nt_process_call(c"NtSuspendProcess", pid)
    }

    fn resume(&self, pid: u32) -> io::Result<()> {
        win::nt_process_call(c"NtResumeProcess", pid)
    }

    fn get_layer(&self, exe: &Path) -> io::Result<Option<String>> {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let not_found = |r: io::Result<String>| match r {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            r => r.map(Some),
        };
        match RegKey::predef(HKEY_CURRENT_USER).open_subkey(LAYERS) {
            Ok(key) => not_found(key.get_value(exe.as_os_str())),
            Err(e) => not_found(Err(e)),
        }
    }

    fn set_layer(&self, exe: &Path, value: Option<&str>) -> io::Result<()> {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(LAYERS)?;
        match value {
            Some(v) => key.set_value(exe.as_os_str(), &v.to_string()),
            None => match key.delete_value(exe.as_os_str()) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                r => r,
            },
        }
    }

    fn get_reg(&self, key: &str, name: &str) -> io::Result<Option<RegData>> {
        use winreg::enums::{RegType, HKEY_CURRENT_USER};
        use winreg::types::FromRegValue;
        let raw = match winreg::RegKey::predef(HKEY_CURRENT_USER).open_subkey(key).and_then(|k| k.get_raw_value(name)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            r => r?,
        };
        match raw.vtype {
            RegType::REG_DWORD => u32::from_reg_value(&raw).map(|v| Some(RegData::Dword(v))),
            RegType::REG_SZ | RegType::REG_EXPAND_SZ => String::from_reg_value(&raw).map(|v| Some(RegData::Sz(v))),
            t => Err(io::Error::other(format!("{name}: unexpected registry type {t:?}"))),
        }
    }

    fn set_reg(&self, key: &str, name: &str, value: Option<&RegData>) -> io::Result<()> {
        use winreg::enums::HKEY_CURRENT_USER;
        let (k, _) = winreg::RegKey::predef(HKEY_CURRENT_USER).create_subkey(key)?;
        match value {
            Some(RegData::Sz(s)) => k.set_value(name, s),
            Some(RegData::Dword(d)) => k.set_value(name, d),
            None => match k.delete_value(name) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                r => r,
            },
        }
    }

    fn display_refresh(&self) -> io::Result<Vec<(String, u32, u32)>> {
        let mut out = vec![];
        for dev in win::displays() {
            let Some(cur) = win::display_mode(&dev, win::CURRENT)? else { continue };
            let mut best = cur.dmDisplayFrequency;
            let mut i = 0;
            while let Some(m) = win::display_mode(&dev, i)? {
                if (m.dmPelsWidth, m.dmPelsHeight, m.dmBitsPerPel) == (cur.dmPelsWidth, cur.dmPelsHeight, cur.dmBitsPerPel) {
                    best = best.max(m.dmDisplayFrequency);
                }
                i += 1;
            }
            out.push((dev, cur.dmDisplayFrequency, best));
        }
        Ok(out)
    }

    fn set_display_refresh(&self, device: &str, hz: u32) -> io::Result<()> {
        let mut m = win::display_mode(device, win::CURRENT)?.ok_or_else(|| io::Error::other("display mode not readable"))?;
        m.dmDisplayFrequency = hz;
        m.dmFields = windows_sys::Win32::Graphics::Gdi::DM_DISPLAYFREQUENCY;
        win::change_display(device, Some(&m))
    }

    fn reset_display(&self, device: &str) -> io::Result<()> {
        win::change_display(device, None)
    }

    fn mouse(&self) -> io::Result<[i32; 3]> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETMOUSE};
        let mut v = [0i32; 3];
        // SAFETY: SPI_GETMOUSE writes exactly three ints into `v`.
        if unsafe { SystemParametersInfoW(SPI_GETMOUSE, 0, v.as_mut_ptr().cast(), 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(v)
    }

    fn set_mouse(&self, mut v: [i32; 3]) -> io::Result<()> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPIF_SENDCHANGE, SPI_SETMOUSE};
        // SAFETY: SPI_SETMOUSE reads three ints; without SPIF_UPDATEINIFILE nothing is saved.
        if unsafe { SystemParametersInfoW(SPI_SETMOUSE, 0, v.as_mut_ptr().cast(), SPIF_SENDCHANGE) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn power_setting(&self, sub: &str, setting: &str) -> io::Result<(u32, u32)> {
        // The labels are localized but the two current indexes are the last "0x" numbers.
        let text = powercfg(&["/q", "SCHEME_CURRENT", sub, setting])?;
        let nums: Vec<u32> = text
            .split_whitespace()
            .filter_map(|w| w.strip_prefix("0x").and_then(|h| u32::from_str_radix(h, 16).ok()))
            .collect();
        match nums[..] {
            [.., ac, dc] => Ok((ac, dc)),
            _ => Err(io::Error::other(format!("power setting {setting} not found"))),
        }
    }

    fn set_power_setting(&self, sub: &str, setting: &str, ac: u32, dc: u32) -> io::Result<()> {
        powercfg(&["/setacvalueindex", "SCHEME_CURRENT", sub, setting, &ac.to_string()])?;
        powercfg(&["/setdcvalueindex", "SCHEME_CURRENT", sub, setting, &dc.to_string()])?;
        powercfg(&["/setactive", "SCHEME_CURRENT"]).map(drop)
    }
}

#[cfg(test)]
mod tests {
    /// Reads the real power mode only: `cargo test -p aurum-library live_power_mode -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_power_mode() {
        let g = super::SystemOps::power_overlay(&super::WindowsOps).unwrap();
        println!("power mode: {g}");
        assert_eq!(g.len(), 36);
        let w = super::WindowsOps;
        println!("displays (device, current Hz, best Hz): {:?}", super::SystemOps::display_refresh(&w).unwrap());
        println!("mouse: {:?}", super::SystemOps::mouse(&w).unwrap());
        println!(
            "wifi power (ac, dc): {:?}",
            super::SystemOps::power_setting(&w, "19cbb8fa-5279-450e-9fac-8a3d5fedd0c1", "12bbebe6-58d6-4636-95bb-3217ef867c1a").unwrap()
        );
        println!("gpu prefs key readable: {:?}", super::SystemOps::get_reg(&w, r"Software\Microsoft\DirectX\UserGpuPreferences", "DirectXUserGlobalSettings").unwrap());
    }

    use super::*;

    const HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";

    #[test]
    fn parses_powercfg_guids() {
        let list = "Varolan Güç Düzenleri (* Etkin)\r\n-----\r\n\
            Güç Düzeni GUID'si: 381B4222-F694-41F0-9685-FF5BB260DF2E  (Dengeli) *\r\n\
            Güç Düzeni GUID'si: 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (Yüksek performans)\r\n\
            not a guid: 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635\r\n";
        assert_eq!(parse_guids(list), ["381b4222-f694-41f0-9685-ff5bb260df2e", HIGH]);
        assert!(parse_guids("").is_empty());
    }

    #[test]
    fn suspend_guard_refuses_system_and_self() {
        let windir = Path::new(r"C:\Windows");
        let app = Path::new(r"C:\Program Files\Discord\Discord.exe");
        assert!(!suspend_forbidden(500, 100, Some(50), Some(app), windir));
        assert!(suspend_forbidden(0, 100, Some(50), Some(app), windir));
        assert!(suspend_forbidden(4, 100, Some(50), Some(app), windir));
        assert!(suspend_forbidden(100, 100, Some(50), Some(app), windir));
        assert!(suspend_forbidden(50, 100, Some(50), Some(app), windir));
        assert!(suspend_forbidden(500, 100, None, Some(app), windir));
        assert!(suspend_forbidden(500, 100, Some(50), None, windir));
        assert!(suspend_forbidden(500, 100, Some(50), Some(Path::new(r"c:\WINDOWS\System32\notepad.exe")), windir));
        assert!(suspend_forbidden(500, 100, Some(50), Some(Path::new(r"D:\Riot\vgc.exe")), windir));
    }

    /// Reads only: never changes the plan. Run with `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn smoke_reads_power_plans_and_process_info() {
        let ops = WindowsOps;
        let active = ops.active_power_plan().unwrap();
        let plans = ops.available_power_plans().unwrap();
        println!("active {active}, plans {plans:?}");
        assert!(plans.contains(&active));
        let me = std::process::id();
        assert!(ops.process_start_time(me).is_some());
        let exe = std::env::current_exe().unwrap();
        assert!(ops.find_processes(&exe.file_name().unwrap().to_string_lossy()).contains(&me));
        let (parent, own_exe) = guard_info(me);
        println!("parent {parent:?} exe {own_exe:?}");
        assert!(parent.is_some() && own_exe.is_some());
    }
}
