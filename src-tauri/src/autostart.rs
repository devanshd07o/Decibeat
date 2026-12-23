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
    use windows::ApplicationModel::{StartupTask, StartupTaskState};

    pub fn is_packaged() -> bool {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentPackageFullName(length: *mut u32, name: *mut u16) -> i32;
        }
        let mut length = 0;
        // A null buffer with zero length queries the required size without reading the name.
        matches!(
            unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) },
            122
        )
    }

    // The Store package owns its startup task. Never write a versioned WindowsApps path to Run.
    fn packaged_task() -> Result<Option<StartupTask>, String> {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentPackageFullName(length: *mut u32, name: *mut u16) -> i32;
        }
        let mut length = 0;
        // A null buffer with zero length queries the required size without reading the name.
        match unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) } {
            15700 => Ok(None), // APPMODEL_ERROR_NO_PACKAGE
            122 => StartupTask::GetAsync(windows::core::h!("DecibeatStartup"))
                .and_then(|op| op.join())
                .map(Some)
                .map_err(|err| format!("Cannot access the Windows startup task: {err}")),
            code => Err(format!("Cannot determine package identity ({code})")),
        }
    }

    fn enabled_state(state: StartupTaskState) -> bool {
        matches!(
            state,
            StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy
        )
    }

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
        if let Some(task) = packaged_task()? {
            return task
                .State()
                .map(enabled_state)
                .map_err(|err| err.to_string());
        }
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
        if let Some(task) = packaged_task()? {
            let state = if enabled {
                task.RequestEnableAsync().and_then(|op| op.join())
            } else {
                task.Disable().and_then(|_| task.State())
            }
            .map_err(|err| err.to_string())?;
            return if enabled_state(state) == enabled {
                Ok(())
            } else {
                Err("Windows blocked this change. Check Settings > Apps > Startup or your device policy.".into())
            };
        }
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

#[cfg(windows)]
pub fn is_packaged() -> bool {
    platform::is_packaged()
}

#[cfg(not(windows))]
pub fn is_packaged() -> bool {
    false
}

pub fn is_enabled() -> Result<bool, String> {
    platform::is_enabled()
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    platform::set_enabled(enabled)
}
