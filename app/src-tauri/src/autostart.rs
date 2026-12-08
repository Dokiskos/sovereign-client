//! "Start with Windows": a value under the user's Run key that starts the app in the tray.

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Sovereign Client";
/// Passed by the Run entry: start with the window closed, in the tray.
pub const TRAY_ARG: &str = "--tray";

/// Adds (with this exe's current path) or removes the Run value; removing a missing one is fine.
pub fn set(on: bool) -> std::io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
    if on {
        let exe = std::env::current_exe()?;
        key.set_value(NAME, &format!("\"{}\" {TRAY_ARG}", exe.display()))
    } else {
        match key.delete_value(NAME) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }
}
