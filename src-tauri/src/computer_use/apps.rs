//! Shell-free installed app discovery & safe custom app launching for Decibeat Control panel.
//! Lets users add any app by typing its name (scans Start Menu shortcuts + Registry App Paths)
//! or specifying a local path / https URL — zero PowerShell, zero cmd.exe, zero deletion.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::schema::validate_http_url;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredApp {
    pub name: String,
    pub target: String,
    pub source: String,
}

fn should_skip_shortcut(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    [
        "uninstall",
        "readme",
        "help",
        "documentation",
        "license",
        "website",
        "release notes",
        "debug",
        "setup",
    ]
    .iter()
    .any(|bad| low.contains(bad))
}

fn collect_shortcuts(dir: &Path, depth: usize, out: &mut BTreeMap<String, DiscoveredApp>) {
    if depth > 3 || out.len() >= 180 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            collect_shortcuts(&path, depth + 1, out);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if ext != "lnk" && ext != "appref-ms" {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if stem.is_empty() || should_skip_shortcut(&stem) {
            continue;
        }
        let key = stem.to_ascii_lowercase();
        out.entry(key).or_insert_with(|| DiscoveredApp {
            name: stem,
            target: path.to_string_lossy().to_string(),
            source: "Start Menu".to_string(),
        });
    }
}

#[cfg(windows)]
fn collect_registry_app_paths(out: &mut BTreeMap<String, DiscoveredApp>) {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let sub = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let Ok(root) = RegKey::predef(hive).open_subkey(sub) else {
            continue;
        };
        for exe_name in root.enum_keys().flatten() {
            if out.len() >= 220 {
                break;
            }
            let Ok(k) = root.open_subkey(&exe_name) else {
                continue;
            };
            let Ok(raw_val) = k.get_value::<String, _>("") else {
                continue;
            };
            let cleaned = raw_val.trim().trim_matches('"').to_string();
            if cleaned.is_empty() || !Path::new(&cleaned).exists() {
                continue;
            }
            let display = exe_name
                .trim_end_matches(".exe")
                .trim_end_matches(".EXE")
                .replace(['_', '-'], " ")
                .trim()
                .to_string();
            if display.is_empty() || should_skip_shortcut(&display) {
                continue;
            }
            let key = display.to_ascii_lowercase();
            out.entry(key).or_insert_with(|| DiscoveredApp {
                name: display,
                target: cleaned,
                source: "Installed".to_string(),
            });
        }
    }
}

// Windows ships launchers that may have neither a Start Menu link nor an
// App Paths entry. Only offer existing files from known Windows directories.
#[cfg(windows)]
fn collect_windows_apps(out: &mut BTreeMap<String, DiscoveredApp>) {
    let Some(root) = std::env::var_os("SystemRoot").map(PathBuf::from) else {
        return;
    };
    for (name, relative) in [
        ("Calculator", r"System32\calc.exe"),
        ("Notepad", r"System32\notepad.exe"),
        ("Paint", r"System32\mspaint.exe"),
        ("File Explorer", "explorer.exe"),
        ("Task Manager", r"System32\taskmgr.exe"),
        ("Snipping Tool", r"System32\SnippingTool.exe"),
        ("Control Panel", r"System32\control.exe"),
        ("Character Map", r"System32\charmap.exe"),
        ("Magnifier", r"System32\Magnify.exe"),
        ("On-Screen Keyboard", r"System32\osk.exe"),
    ] {
        let path = root.join(relative);
        if path.is_absolute() && path.is_file() {
            out.insert(
                name.to_ascii_lowercase(),
                DiscoveredApp {
                    name: name.into(),
                    target: path.to_string_lossy().into_owned(),
                    source: "Windows".into(),
                },
            );
        }
    }
}

/// Searches installed Windows apps by name (zero shell spawning).
pub fn search_installed_apps(query: &str, limit: usize) -> Vec<DiscoveredApp> {
    let mut map = BTreeMap::new();
    let mut dirs_to_scan: Vec<PathBuf> = Vec::new();
    if let Some(pd) = std::env::var_os("ProgramData") {
        dirs_to_scan.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(ad) = std::env::var_os("APPDATA") {
        dirs_to_scan.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    for d in &dirs_to_scan {
        collect_shortcuts(d, 0, &mut map);
    }
    #[cfg(windows)]
    collect_registry_app_paths(&mut map);
    #[cfg(windows)]
    collect_windows_apps(&mut map);

    let query = query.trim().to_ascii_lowercase();
    let q = query.strip_suffix(".exe").unwrap_or(&query);
    let rank = |a: &DiscoveredApp| {
        let name = a.name.to_ascii_lowercase();
        let launcher = Path::new(&a.target)
            .file_stem()
            .is_some_and(|stem| stem.eq_ignore_ascii_case(q));
        if name == q || (launcher && a.source == "Windows") {
            0
        } else if name.starts_with(q) {
            1
        } else if name.contains(q) || launcher {
            2
        } else {
            3
        }
    };
    let mut matches: Vec<DiscoveredApp> = map.into_values().filter(|a| rank(a) < 3).collect();
    matches.sort_by_key(|a| (rank(a), a.source != "Windows"));
    matches.truncate(limit.clamp(1, 50));
    matches
}

/// Validates a user-configured custom app target: allows existing local `.exe`/`.lnk`/`.appref-ms`/folder
/// or validated `http://`/`https://` URLs. Rejects shell control chars and script files.
pub fn validate_custom_target(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err("Enter a valid app path or https:// URL.".to_string());
    }
    if trimmed.bytes().any(|b| b == 0 || b < 0x20) {
        return Err("Target contains invalid control characters.".to_string());
    }
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("https://") || low.starts_with("http://") {
        return validate_http_url(trimmed);
    }
    let p = Path::new(trimmed);
    if !p.exists() {
        return Err("App path does not exist on this PC.".to_string());
    }
    if p.is_file() {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "exe" | "lnk" | "appref-ms" | "msc" | "cpl") {
            return Err(
                "Only app executables (.exe, .lnk) or folders can be added here.".to_string(),
            );
        }
    }
    Ok(trimmed.to_string())
}

#[cfg(windows)]
pub fn launch_custom_target(target: &str) -> Result<String, String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let clean = validate_custom_target(target)?;
    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = clean.encode_utf16().chain(std::iter::once(0)).collect();
    let res = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        return Err("Windows could not launch that app.".to_string());
    }
    Ok(format!("Launched {clean}"))
}

#[cfg(not(windows))]
pub fn launch_custom_target(_target: &str) -> Result<String, String> {
    Err("Custom app launching is currently implemented on Windows only.".to_string())
}

/// Looks up a user-saved custom app matching an `app_id` or display name.
pub fn find_custom_app_target(app_id: &str) -> Option<(String, String)> {
    let want = app_id.trim().to_ascii_lowercase();
    if want.is_empty() {
        return None;
    }
    let ws = crate::storage::load_workspace();
    ws.custom_apps
        .into_iter()
        .find(|a| {
            a.name.trim().to_ascii_lowercase() == want
                || a.alias.trim().to_ascii_lowercase() == want
        })
        .map(|a| (a.name, a.target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_launchers_are_searchable_without_start_menu_links() {
        for (query, display) in [
            (" Calculator ", "Calculator"),
            ("calc.exe", "Calculator"),
            ("NOTEPAD", "Notepad"),
            ("taskmgr", "Task Manager"),
            ("explorer", "File Explorer"),
        ] {
            let entries = search_installed_apps(query, 1);
            let app = entries.first().expect("missing Windows launcher");
            assert_eq!(app.name, display);
            assert_eq!(app.source, "Windows");
            assert!(validate_custom_target(&app.target).is_ok());
        }
        assert!(search_installed_apps("absent-decibeat-fixture-337", 5).is_empty());
    }

    #[test]
    fn validates_custom_targets_and_blocks_bad_schemes_and_scripts() {
        assert!(validate_custom_target("https://example.com").is_ok());
        assert!(validate_custom_target("javascript:alert(1)").is_err());
        assert!(validate_custom_target("file:///C:/Windows/cmd.exe").is_err());
        assert!(validate_custom_target("").is_err());
        assert!(validate_custom_target("C:/nope/missing_app.exe").is_err());
    }
}
