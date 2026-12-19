pub const BACKGROUND_ARG: &str = "--background";

pub fn started_in_background() -> bool {
    std::env::args().any(|arg| arg == BACKGROUND_ARG)
}

#[cfg(windows)]
mod platform {
    use std::io;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
    use winreg::RegKey;

    use super::BACKGROUND_ARG;

    const RUN_KEY_PATH: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
    const APP_VALUE_NAME: &str = "Decibeat";

    fn launch_command() -> Result<String, String> {
        let exe = std::env::current_exe()
            .map_err(|err| format!("Failed to resolve executable path: {err}"))?;
        let exe_str = exe
            .to_str()
            .ok_or_else(|| "Executable path contains non-UTF-8 characters".to_string())?;
        Ok(format!("\"{exe_str}\" {BACKGROUND_ARG}"))
    }

    pub fn is_enabled() -> Result<bool, String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let run_key = match hkcu.open_subkey_with_flags(RUN_KEY_PATH, KEY_READ) {
            Ok(key) => key,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(err) => return Err(format!("Failed to read Windows Run key: {err}")),
        };
        match run_key.get_value::<String, _>(APP_VALUE_NAME) {
            Ok(val) => Ok(!val.trim().is_empty()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(format!("Failed to read Decibeat auto-start value: {err}")),
        }
    }

    pub fn set_enabled(enabled: bool) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (run_key, _) = hkcu
            .create_subkey_with_flags(RUN_KEY_PATH, KEY_SET_VALUE)
            .map_err(|err| format!("Failed to open Windows Run key for writing: {err}"))?;
        if enabled {
            let cmd = launch_command()?;
            run_key
                .set_value(APP_VALUE_NAME, &cmd)
                .map_err(|err| format!("Failed to enable auto-start: {err}"))?;
        } else {
            match run_key.delete_value(APP_VALUE_NAME) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => return Err(format!("Failed to disable auto-start: {err}")),
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn is_enabled() -> Result<bool, String> {
        Ok(false)
    }

    pub fn set_enabled(_enabled: bool) -> Result<(), String> {
        Err("Auto-start is currently implemented only on Windows".to_string())
    }
}

pub fn is_enabled() -> Result<bool, String> {
    platform::is_enabled()
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    platform::set_enabled(enabled)
}
