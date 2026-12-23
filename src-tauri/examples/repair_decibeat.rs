//! Developer tool for the two exact Decibeat builds. Not part of the MSIX.
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::Path};

type Result<T> = std::result::Result<T, &'static str>;
const OLD: &str = "37F4DAD5C51A041B1BB3CE682BF20CD56816CACE613DEE6112F54D2F556FD0CD";
const FIXED: &str = "A921943F5A27DA2EED1DB3E36FF0FBA9E226C3322C8D4789B591017CB96A44A2";

fn hash(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut result = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        write!(result, "{b:02X}").unwrap();
    }
    result
}

fn read_exe(path: &Path) -> Result<Vec<u8>> {
    let info = path
        .symlink_metadata()
        .map_err(|_| "Decibeat.exe is missing or inaccessible.")?;
    if !info.is_file() || info.len() > 32 * 1024 * 1024 {
        return Err("Unrecognized executable. No update performed.");
    }
    fs::read(path).map_err(|_| "Cannot read Decibeat.exe.")
}

fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|_| "Cannot create a new backup or staging file.")?;
    file.write_all(data)
        .and_then(|_| file.sync_all())
        .map_err(|_| "Cannot finish the local copy.")?;
    drop(file);
    if read_exe(path)? != data {
        return Err("Copy verification failed.");
    }
    Ok(())
}

fn install(target: &Path, backup: &Path, new: &[u8], old_hash: &str, new_hash: &str) -> Result<()> {
    if hash(new) != new_hash {
        return Err("The replacement does not match the tested build.");
    }
    let original = read_exe(target)?;
    if hash(&original) == new_hash {
        return Ok(());
    }
    if hash(&original) != old_hash {
        return Err("The Desktop copy changed. It was not replaced.");
    }
    if backup.exists() {
        if read_exe(backup)? != original {
            return Err("A different backup already exists.");
        }
    } else {
        write_new(backup, &original)?;
    }
    let temp = target.with_extension(format!("{}.updating", std::process::id()));
    write_new(&temp, new)?;
    if read_exe(target)? != original {
        let _ = fs::remove_file(&temp);
        return Err("Desktop copy changed during setup.");
    }
    if fs::rename(&temp, target).is_err() {
        let _ = fs::remove_file(&temp);
        return Err("Close Decibeat using Quit, allow OneDrive to finish syncing, then retry.");
    }
    if hash(&read_exe(target)?) != new_hash {
        return Err("Installed copy failed verification. Previous version retained in Backups.");
    }
    Ok(())
}

#[cfg(decibeat_update_payload)]
fn replacement() -> Result<Vec<u8>> {
    Ok(include_bytes!("../../packaging/out/Store-0.5.8-55858e5e/verified/Decibeat.exe").to_vec())
}

#[cfg(not(decibeat_update_payload))]
fn replacement() -> Result<Vec<u8>> {
    let exe = std::env::current_exe().map_err(|_| "Cannot locate the update folder.")?;
    read_exe(
        &exe.parent()
            .ok_or("Missing update folder.")?
            .join("Decibeat.exe"),
    )
}

#[cfg(windows)]
fn dialog(
    text: &str,
    flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE,
) -> windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_RESULT {
    use windows::{
        core::{w, PCWSTR},
        Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_SETFOREGROUND},
    };
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(wide.as_ptr()),
            w!("Decibeat Desktop update"),
            flags | MB_SETFOREGROUND,
        )
    }
}

#[cfg(windows)]
fn run(check: bool) -> Result<()> {
    use decibeat_lib::{auth::setup_local_desktop, win32_ops::acquire_single_instance};
    use std::{
        process::{Command, Stdio},
        thread,
        time::Duration,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        IDOK, IDRETRY, MB_ICONINFORMATION, MB_ICONWARNING, MB_OKCANCEL, MB_RETRYCANCEL,
    };
    let target = dirs::desktop_dir()
        .ok_or("Cannot locate the Windows Desktop.")?
        .join("Decibeat.exe");
    let new = replacement()?;
    if hash(&new) != FIXED {
        return Err("Keep the repair utility next to the tested Decibeat.exe.");
    }
    let before = hash(&read_exe(&target)?);
    if before != OLD && before != FIXED {
        return Err("Unrecognized Desktop build. Nothing was changed.");
    }
    println!(
        "Desktop Decibeat build: {}",
        if before == OLD {
            "older, needs update"
        } else {
            "current"
        }
    );
    if check {
        println!("Checked Desktop target and replacement. No changes.");
        return Ok(());
    }
    let google_setup = std::env::args_os()
        .nth(1)
        .is_some_and(|v| v == "--setup-google");
    let notice = if google_setup {
        "Check the Google Desktop JSON and set up sign-in for this Windows account."
    } else {
        "Improves cursor insertion, Control and Quick Notes. The new recording default is Ctrl+Alt+Space. Saved keys are unchanged."
    };
    if dialog(&format!("Update this app?\n\n{}\n\nDecibeat will back up the old version and install the verified build.\n\n{notice}\n\nQuit Decibeat from the tray first. Click OK to update and reopen it.",target.display()),MB_OKCANCEL|MB_ICONINFORMATION)!=IDOK {
        return Ok(());
    }
    let guard = loop {
        if let Some(guard) = acquire_single_instance() {
            break guard;
        }
        if dialog("Decibeat is still open or its session is unavailable.\n\nChoose Quit in Decibeat or its tray menu, then click Retry. Closing the window may keep the app running.",MB_RETRYCANCEL|MB_ICONWARNING)!=IDRETRY {
            return Ok(());
        }
    };
    let dir = dirs::data_local_dir()
        .ok_or("Local application folder unavailable.")?
        .join("Decibeat")
        .join("Backups");
    fs::create_dir_all(&dir).map_err(|_| "Backup folder unavailable.")?;
    install(
        &target,
        &dir.join("Decibeat-37F4DAD5.exe.bak"),
        &new,
        OLD,
        FIXED,
    )?;
    println!("Desktop executable verified.");
    if google_setup {
        setup_local_desktop(false)?;
    }
    drop(guard);
    let mut child = Command::new(&target)
        .current_dir(target.parent().ok_or("Desktop unavailable.")?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Open the updated Desktop app manually.")?;
    let registry = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let expected = format!("\"{}\" \"%1\"", target.display());
    for _ in 0..40 {
        thread::sleep(Duration::from_millis(250));
        if child
            .try_wait()
            .map_err(|_| "Cannot verify startup.")?
            .is_some()
        {
            return Err("Decibeat exited. Quit any other copy, then open Desktop Decibeat.");
        }
        let command: std::io::Result<String> = registry
            .open_subkey(r"Software\Classes\decibeat\shell\open\command")
            .and_then(|k| k.get_value(""));
        if command.is_ok_and(|v| v.eq_ignore_ascii_case(&expected)) {
            dialog("Decibeat updated. Choose AI Action, click in Notepad and use your recording shortcut to start and stop.",MB_ICONINFORMATION);
            return Ok(());
        }
    }
    Err("Could not verify the browser return link. Keep the app open and check Control manually.")
}

#[cfg(windows)]
fn main() {
    let check = std::env::args_os().nth(1).is_some_and(|v| v == "--check");
    if let Err(message) = run(check) {
        eprintln!("Decibeat setup stopped. {message}");
        if !check {
            dialog(
                message,
                windows::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
            );
        }
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(decibeat_update_payload)]
    #[test]
    fn payload_matches_the_pinned_release() {
        let bytes = replacement().unwrap();
        assert_eq!(hash(&bytes), FIXED);
        assert!(bytes.starts_with(b"MZ"));
    }

    #[test]
    fn preserves_backup_and_rejects_unknown_builds() {
        let dir = std::env::temp_dir().join(format!("Decibeat-repair-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("fixture.exe");
        let backup = dir.join("backup");
        let update = || install(&file, &backup, b"new", &hash(b"old"), &hash(b"new"));
        fs::write(&file, b"other").unwrap();
        assert!(update().is_err());
        assert_eq!(read_exe(&file).unwrap(), b"other");
        assert!(!backup.exists());
        fs::write(&file, b"old").unwrap();
        assert!(install(&file, &backup, b"wrong", &hash(b"old"), &hash(b"new")).is_err());
        update().unwrap();
        update().unwrap();
        assert_eq!(read_exe(&file).unwrap(), b"new");
        assert_eq!(read_exe(&backup).unwrap(), b"old");
        fs::remove_file(file).unwrap();
        fs::remove_file(backup).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
