//! "Start with Windows": a per-user value in HKCU\Software\Microsoft\Windows\CurrentVersion\Run.
//! No admin rights needed, and Windows' own Settings > Apps > Startup shows and can disable it.
//! The value passes `--autostart` so the app knows Windows started it (which is when the
//! "start minimised" and "start connected" options apply).

use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteValueW,
    RegSetValueExW,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "DeKrisp";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Add or remove the startup entry. Registers the path of the running exe.
pub fn set_enabled(enabled: bool) -> crate::Result<()> {
    let key_name = wide(RUN_KEY);
    let value_name = wide(VALUE);
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            key_name.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        );
        if rc != 0 {
            return Err(format!("cannot open the startup registry key (error {rc})"));
        }
        let result = if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let data = wide(&format!("\"{}\" --autostart", exe.display()));
            let rc = RegSetValueExW(key, value_name.as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32);
            if rc != 0 { Err(format!("cannot write the startup entry (error {rc})")) } else { Ok(()) }
        } else {
            let rc = RegDeleteValueW(key, value_name.as_ptr());
            // 2 = ERROR_FILE_NOT_FOUND: it was already off.
            if rc != 0 && rc != 2 { Err(format!("cannot remove the startup entry (error {rc})")) } else { Ok(()) }
        };
        RegCloseKey(key);
        result
    }
}
