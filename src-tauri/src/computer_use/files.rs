//! Sandboxed, NON-DESTRUCTIVE File Manager for Mode 3 Computer Use.
//! Hard invariants (zero exceptions):
//! - ZERO delete APIs (`remove_file`, `remove_dir`, `remove_dir_all` never called anywhere).
//! - ZERO overwrite APIs (`create_new(true)` on writes; copy/move refuse existing destinations).
//! - ZERO shell execution (pure `std::fs` + shell-free Win32 `ShellExecuteW` / `SHOpenFolderAndSelectItems`).
//! - Strict path boundary: blocks protected OS/system dirs, `..` traversal, and credential/secret files.
//! - OneDrive-aware Windows roots (`Desktop`, `Documents`, `Pictures` auto-resolve `OneDrive\*`).

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::rag::redact_sensitive_title;

const MAX_LIST_LIMIT: usize = 60;
const MAX_SEARCH_RESULTS: usize = 40;
const MAX_SEARCH_DEPTH: usize = 4;
const MAX_SEARCH_SCANNED: usize = 2_500;
const MAX_READ_BYTES: usize = 4_096;
const MAX_WRITE_BYTES: usize = 128 * 1024;

const BLOCKED_OPEN_EXTS: &[&str] = &[
    "exe", "bat", "cmd", "ps1", "psm1", "psd1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta",
    "msi", "msp", "mst", "scr", "reg", "pif", "com", "dll", "sys", "drv", "cpl", "lnk", "scf",
    "jar",
];

const TEXT_READ_EXTS: &[&str] = &[
    "txt", "md", "markdown", "csv", "tsv", "json", "log", "rs", "ts", "tsx", "js", "jsx", "py",
    "java", "kt", "go", "c", "h", "cpp", "cs", "html", "css", "scss", "toml", "yaml", "yml", "xml",
    "ini", "cfg", "sql", "sh", "gradle",
];

const PROTECTED_DIR_SEGMENTS: &[&str] = &[
    "windows",
    "system32",
    "syswow64",
    "program files",
    "program files (x86)",
    "programdata",
    "recovery",
    "$recycle.bin",
    "system volume information",
    "appdata",
    "msocache",
    "boot",
];

const SKIP_SEARCH_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    "target",
    "dist",
    "build",
    "__pycache__",
    ".venv",
    "venv",
    "appdata",
];

const SECRET_FILE_PATTERNS: &[&str] = &[
    ".env",
    ".ssh",
    ".gnupg",
    ".aws",
    ".kube",
    "id_rsa",
    "id_ed25519",
    "id_dsa",
    "credentials",
    "secrets",
    "cookie",
    "cookies",
    "login data",
    "web data",
    "local state",
    "wallet",
    "keychain",
    "netrc",
    "npmrc",
    "pypirc",
    "shadow",
    "sam",
];

const SECRET_EXTS: &[&str] = &["pem", "key", "pfx", "p12", "kdbx", "kdb", "ppk", "jks"];

#[derive(Debug, Clone)]
pub struct NamedRoot {
    pub alias: &'static str,
    pub path: PathBuf,
}

fn pick_existing(candidates: &[Option<PathBuf>]) -> Option<PathBuf> {
    candidates
        .iter()
        .flatten()
        .find(|p| p.exists() && p.is_dir())
        .cloned()
}

pub fn user_roots() -> Vec<NamedRoot> {
    let home = dirs::home_dir();
    let onedrive = std::env::var_os("OneDrive")
        .or_else(|| std::env::var_os("OneDriveConsumer"))
        .or_else(|| std::env::var_os("OneDriveCommercial"))
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| {
            home.as_ref()
                .map(|h| h.join("OneDrive"))
                .filter(|p| p.is_dir())
        });

    let mut roots = Vec::new();
    let desktop = pick_existing(&[
        onedrive.as_ref().map(|o| o.join("Desktop")),
        dirs::desktop_dir(),
        home.as_ref().map(|h| h.join("Desktop")),
    ]);
    let documents = pick_existing(&[
        onedrive.as_ref().map(|o| o.join("Documents")),
        dirs::document_dir(),
        home.as_ref().map(|h| h.join("Documents")),
    ]);
    let downloads = pick_existing(&[
        dirs::download_dir(),
        home.as_ref().map(|h| h.join("Downloads")),
    ]);
    let pictures = pick_existing(&[
        onedrive.as_ref().map(|o| o.join("Pictures")),
        dirs::picture_dir(),
        home.as_ref().map(|h| h.join("Pictures")),
    ]);
    let music = pick_existing(&[dirs::audio_dir(), home.as_ref().map(|h| h.join("Music"))]);
    let videos = pick_existing(&[dirs::video_dir(), home.as_ref().map(|h| h.join("Videos"))]);

    if let Some(p) = desktop {
        roots.push(NamedRoot {
            alias: "desktop",
            path: p,
        });
    }
    if let Some(p) = documents {
        roots.push(NamedRoot {
            alias: "documents",
            path: p,
        });
    }
    if let Some(p) = downloads {
        roots.push(NamedRoot {
            alias: "downloads",
            path: p,
        });
    }
    if let Some(p) = pictures {
        roots.push(NamedRoot {
            alias: "pictures",
            path: p,
        });
    }
    if let Some(p) = music {
        roots.push(NamedRoot {
            alias: "music",
            path: p,
        });
    }
    if let Some(p) = videos {
        roots.push(NamedRoot {
            alias: "videos",
            path: p,
        });
    }
    if let Some(p) = onedrive {
        roots.push(NamedRoot {
            alias: "onedrive",
            path: p,
        });
    }
    if let Some(p) = home {
        roots.push(NamedRoot {
            alias: "home",
            path: p,
        });
    }
    roots
}

pub fn available_roots_summary() -> String {
    user_roots()
        .into_iter()
        .map(|r| format!("{}={}", r.alias, r.path.display()))
        .collect::<Vec<_>>()
        .join("; ")
}

fn contains_traversal(raw: &str) -> bool {
    if raw.bytes().any(|b| b == 0 || b < 0x20) {
        return true;
    }
    Path::new(raw)
        .components()
        .any(|c| matches!(c, Component::ParentDir))
}

fn is_protected_path(path: &Path) -> bool {
    for comp in path.components() {
        let s = comp.as_os_str().to_string_lossy().to_ascii_lowercase();
        if PROTECTED_DIR_SEGMENTS.iter().any(|p| s == *p) {
            return true;
        }
    }
    false
}

fn is_secret_path(path: &Path) -> bool {
    let full = path.to_string_lossy().to_ascii_lowercase();
    if full.contains("\\.git\\config") || full.contains("/.git/config") {
        return true;
    }
    for comp in path.components() {
        let s = comp.as_os_str().to_string_lossy().to_ascii_lowercase();
        if s == ".env"
            || s.starts_with(".env.")
            || SECRET_FILE_PATTERNS.iter().any(|pat| {
                s == *pat
                    || s.starts_with(&format!("{pat}."))
                    || s.starts_with(&format!("{pat}_"))
                    || s.starts_with(&format!("{pat}-"))
            })
        {
            return true;
        }
    }
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        if SECRET_EXTS.contains(&ext.to_ascii_lowercase().as_str()) {
            return true;
        }
    }
    false
}

/// Resolves aliases (`desktop`, `downloads/foo.pdf`, `OneDrive/Docs`) or safe drive paths (`D:\work\notes.txt`).
pub fn resolve_safe_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err("Invalid path.".to_string());
    }
    if contains_traversal(trimmed) {
        return Err("Path traversal ('..') or control characters are blocked.".to_string());
    }

    let roots = user_roots();
    let normalized = trimmed.replace('\\', "/");
    let low = normalized.to_ascii_lowercase();

    let candidate = if let Some((alias, rest)) = low
        .split_once('/')
        .map(|(a, _)| (a, &normalized[a.len() + 1..]))
        .or(Some((low.as_str(), "")))
        .filter(|(a, _)| roots.iter().any(|r| r.alias == *a))
    {
        let root = roots
            .iter()
            .find(|r| r.alias == alias)
            .ok_or_else(|| "Folder alias not available on this PC.".to_string())?;
        let mut p = root.path.clone();
        if !rest.trim().is_empty() {
            for seg in rest.split('/').filter(|s| !s.is_empty() && *s != ".") {
                p.push(seg);
            }
        }
        p
    } else if Path::new(trimmed).is_absolute() {
        PathBuf::from(trimmed)
    } else if let Some(rest) = normalized.strip_prefix("~/") {
        let home = roots
            .iter()
            .find(|r| r.alias == "home")
            .ok_or_else(|| "Home directory unavailable.".to_string())?;
        let mut p = home.path.clone();
        for seg in rest.split('/').filter(|s| !s.is_empty() && *s != ".") {
            p.push(seg);
        }
        p
    } else {
        return Err(
            "Use a folder alias (desktop, documents, downloads, pictures, music, videos, onedrive, home) or full path."
                .to_string(),
        );
    };

    if is_protected_path(&candidate) {
        return Err("Access to Windows/system/AppData folders is blocked.".to_string());
    }
    if is_secret_path(&candidate) {
        return Err("Access to credential/secret files is blocked for safety.".to_string());
    }

    // If the target exists, canonicalize to prevent symlink escapes into protected dirs.
    if candidate.exists() {
        let canon =
            fs::canonicalize(&candidate).map_err(|err| format!("Could not resolve path: {err}"))?;
        let clean = strip_verbatim_prefix(canon);
        if is_protected_path(&clean) || is_secret_path(&clean) {
            return Err("Resolved path points to a blocked system or secret location.".to_string());
        }
        return Ok(clean);
    }

    // For creation targets, verify the nearest existing ancestor is safe.
    let mut anc = candidate.parent();
    while let Some(a) = anc {
        if a.exists() {
            let canon =
                fs::canonicalize(a).map_err(|err| format!("Could not resolve parent: {err}"))?;
            let clean = strip_verbatim_prefix(canon);
            if is_protected_path(&clean) || is_secret_path(&clean) {
                return Err("Parent folder is in a blocked location.".to_string());
            }
            break;
        }
        anc = a.parent();
    }
    Ok(candidate)
}

fn strip_verbatim_prefix(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p
    }
}

fn modified_epoch(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn format_size(bytes: u64) -> String {
    if bytes < 1_024 {
        format!("{bytes}B")
    } else if bytes < 1_048_576 {
        format!("{:.1}KB", bytes as f64 / 1_024.0)
    } else if bytes < 1_073_741_824 {
        format!("{:.1}MB", bytes as f64 / 1_048_576.0)
    } else {
        format!("{:.2}GB", bytes as f64 / 1_073_741_824.0)
    }
}

fn matches_ext(path: &Path, ext_filter: Option<&str>) -> bool {
    let Some(raw) = ext_filter.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let want = raw.trim_start_matches('.').to_ascii_lowercase();
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.to_ascii_lowercase() == want)
}

fn format_relative_or_full(path: &Path) -> String {
    let roots = user_roots();
    for r in roots {
        if r.alias == "home" {
            continue;
        }
        if let Ok(rel) = path.strip_prefix(&r.path) {
            let rel_s = rel.to_string_lossy().replace('\\', "/");
            if rel_s.is_empty() {
                return r.alias.to_string();
            }
            return format!("{}/{}", r.alias, rel_s);
        }
    }
    path.to_string_lossy().replace('\\', "/")
}

pub fn list_files(
    raw_path: &str,
    sort: Option<&str>,
    ext_filter: Option<&str>,
    limit: Option<usize>,
) -> Result<String, String> {
    let dir = resolve_safe_path(raw_path)?;
    if !dir.is_dir() {
        return Err(format!("Not a folder: {}", dir.display()));
    }
    let cap = limit.unwrap_or(20).clamp(1, MAX_LIST_LIMIT);
    let mut rows = Vec::new();
    let rd = fs::read_dir(&dir).map_err(|err| format!("Cannot read folder: {err}"))?;
    for entry in rd.flatten() {
        let path = entry.path();
        if is_secret_path(&path) || is_protected_path(&path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let is_dir = meta.is_dir();
        if !is_dir && !matches_ext(&path, ext_filter) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        rows.push((
            is_dir,
            name,
            meta.len(),
            modified_epoch(&meta),
            format_relative_or_full(&path),
        ));
    }
    match sort
        .unwrap_or("modified_desc")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "name" | "name_asc" => rows.sort_by_key(|a| a.1.to_ascii_lowercase()),
        "size_desc" => rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1))),
        _ => rows.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.1.cmp(&b.1))),
    }
    let total = rows.len();
    if total == 0 {
        return Ok(format!(
            "Folder '{}' is empty (or no matching files).",
            format_relative_or_full(&dir)
        ));
    }
    let lines: Vec<String> = rows
        .into_iter()
        .take(cap)
        .map(|(is_dir, name, size, _mtime, disp)| {
            if is_dir {
                format!("[DIR] {name} ({disp})")
            } else {
                format!("[FILE {}] {name} ({disp})", format_size(size))
            }
        })
        .collect();
    Ok(format!(
        "Listing '{}' ({} shown of {}):\n{}",
        format_relative_or_full(&dir),
        lines.len(),
        total,
        lines.join("\n")
    ))
}

pub fn search_files(
    raw_root: &str,
    query: Option<&str>,
    ext_filter: Option<&str>,
    limit: Option<usize>,
) -> Result<String, String> {
    let root = resolve_safe_path(raw_root)?;
    if !root.is_dir() {
        return Err(format!("Search root is not a folder: {}", root.display()));
    }
    let q = query.unwrap_or("").trim().to_ascii_lowercase();
    let cap = limit.unwrap_or(15).clamp(1, MAX_SEARCH_RESULTS);
    let mut queue = VecDeque::new();
    queue.push_back((root.clone(), 0usize));
    let mut scanned = 0usize;
    let mut hits: Vec<(u64, String)> = Vec::new();

    while let Some((dir, depth)) = queue.pop_front() {
        if scanned >= MAX_SEARCH_SCANNED || hits.len() >= cap * 3 {
            break;
        }
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            scanned += 1;
            if scanned > MAX_SEARCH_SCANNED {
                break;
            }
            let path = entry.path();
            if is_secret_path(&path) || is_protected_path(&path) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let low_name = name.to_ascii_lowercase();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let name_ok = q.is_empty() || low_name.contains(&q);
            if meta.is_dir() {
                if name_ok && ext_filter.is_none_or(|e| e.trim().is_empty()) {
                    hits.push((
                        modified_epoch(&meta),
                        format!("[DIR] {}", format_relative_or_full(&path)),
                    ));
                }
                if depth < MAX_SEARCH_DEPTH && !SKIP_SEARCH_DIRS.contains(&low_name.as_str()) {
                    queue.push_back((path, depth + 1));
                }
            } else if name_ok && matches_ext(&path, ext_filter) {
                hits.push((
                    modified_epoch(&meta),
                    format!(
                        "[FILE {}] {}",
                        format_size(meta.len()),
                        format_relative_or_full(&path)
                    ),
                ));
            }
        }
    }
    hits.sort_by_key(|a| std::cmp::Reverse(a.0));
    let total = hits.len();
    if total == 0 {
        return Ok(format!(
            "No matching files/folders under '{}' (scanned {scanned}).",
            format_relative_or_full(&root)
        ));
    }
    let out: Vec<String> = hits.into_iter().take(cap).map(|(_, s)| s).collect();
    Ok(format!(
        "Found {total} match(es) under '{}' (showing {}, scanned {scanned}):\n{}",
        format_relative_or_full(&root),
        out.len(),
        out.join("\n")
    ))
}

pub fn read_file_text(raw_path: &str) -> Result<String, String> {
    let path = resolve_safe_path(raw_path)?;
    if !path.is_file() {
        return Err("Target is not a readable file.".to_string());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !TEXT_READ_EXTS.contains(&ext.as_str()) {
        return Err(format!(
            "Unsupported text preview extension '.{ext}' (use open_path instead)."
        ));
    }
    let mut file = fs::File::open(&path).map_err(|err| format!("Failed to open file: {err}"))?;
    let mut buf = vec![0u8; MAX_READ_BYTES];
    let n = file
        .read(&mut buf)
        .map_err(|err| format!("Failed to read file: {err}"))?;
    buf.truncate(n);
    let text = String::from_utf8_lossy(&buf);
    let redacted: Vec<String> = text.lines().map(redact_sensitive_title).collect();
    Ok(format!(
        "Content of '{}' ({} bytes read):\n{}",
        format_relative_or_full(&path),
        n,
        redacted.join("\n")
    ))
}

pub fn create_folder(raw_path: &str) -> Result<String, String> {
    let path = resolve_safe_path(raw_path)?;
    if path.exists() {
        if path.is_dir() {
            return Ok(format!(
                "Folder already exists: {}",
                format_relative_or_full(&path)
            ));
        }
        return Err("A file with that name already exists.".to_string());
    }
    fs::create_dir_all(&path).map_err(|err| format!("Could not create folder: {err}"))?;
    Ok(format!(
        "Created folder '{}'",
        format_relative_or_full(&path)
    ))
}

fn ensure_safe_write_ext(path: &Path) -> Result<(), String> {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let low = ext.to_ascii_lowercase();
        if BLOCKED_OPEN_EXTS.contains(&low.as_str()) {
            return Err(format!(
                "Refusing to write executable/script file '.{low}'."
            ));
        }
    }
    Ok(())
}

/// Strictly non-clobbering: uses `create_new(true)` so existing files are never overwritten.
pub fn create_file(raw_path: &str, content: &str) -> Result<String, String> {
    if content.len() > MAX_WRITE_BYTES {
        return Err("File content exceeds safe size limit.".to_string());
    }
    let path = resolve_safe_path(raw_path)?;
    ensure_safe_write_ext(&path)?;
    if let Some(parent) = path.parent() {
        if !parent.exists() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Could not create parent folder: {err}"))?;
        }
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::AlreadyExists {
                "File already exists — overwrite is disabled (use append_file or a new name)."
                    .to_string()
            } else {
                format!("Could not create file: {err}")
            }
        })?;
    file.write_all(content.as_bytes())
        .map_err(|err| format!("Failed to write file: {err}"))?;
    Ok(format!(
        "Created '{}' ({} bytes)",
        format_relative_or_full(&path),
        content.len()
    ))
}

/// Appends strictly without erasing or truncating existing content.
pub fn append_file(raw_path: &str, content: &str) -> Result<String, String> {
    if content.len() > MAX_WRITE_BYTES {
        return Err("Append content exceeds safe size limit.".to_string());
    }
    let path = resolve_safe_path(raw_path)?;
    ensure_safe_write_ext(&path)?;
    if !path.is_file() {
        return Err("File does not exist — use create_file first.".to_string());
    }
    let mut file = OpenOptions::new()
        .append(true)
        .open(&path)
        .map_err(|err| format!("Could not open file for append: {err}"))?;
    file.write_all(content.as_bytes())
        .map_err(|err| format!("Failed to append file: {err}"))?;
    Ok(format!(
        "Appended {} bytes to '{}'",
        content.len(),
        format_relative_or_full(&path)
    ))
}

/// Copies a single file only if destination does NOT already exist (zero overwrite, zero delete).
pub fn copy_path(raw_from: &str, raw_to: &str) -> Result<String, String> {
    let from = resolve_safe_path(raw_from)?;
    let to = resolve_safe_path(raw_to)?;
    if !from.is_file() {
        return Err("Source must be an existing file.".to_string());
    }
    ensure_safe_write_ext(&to)?;
    let dst = if to.is_dir() {
        let name = from
            .file_name()
            .ok_or_else(|| "Invalid source filename.".to_string())?;
        to.join(name)
    } else {
        to
    };
    if is_protected_path(&dst) || is_secret_path(&dst) {
        return Err("Destination is in a blocked location.".to_string());
    }
    if dst.exists() {
        return Err("Destination already exists — overwrite is disabled.".to_string());
    }
    if let Some(parent) = dst.parent() {
        if !parent.exists() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Could not create destination folder: {err}"))?;
        }
    }
    let bytes = fs::copy(&from, &dst).map_err(|err| format!("Copy failed: {err}"))?;
    Ok(format!(
        "Copied '{}' -> '{}' ({})",
        format_relative_or_full(&from),
        format_relative_or_full(&dst),
        format_size(bytes)
    ))
}

/// Same-drive non-clobbering move/rename only (ZERO deletion fallback).
pub fn move_path(raw_from: &str, raw_to: &str) -> Result<String, String> {
    let from = resolve_safe_path(raw_from)?;
    let to = resolve_safe_path(raw_to)?;
    if !from.exists() {
        return Err("Source path does not exist.".to_string());
    }
    let dst = if to.is_dir() {
        let name = from
            .file_name()
            .ok_or_else(|| "Invalid source name.".to_string())?;
        to.join(name)
    } else {
        to
    };
    if is_protected_path(&dst) || is_secret_path(&dst) {
        return Err("Destination is in a blocked location.".to_string());
    }
    if dst.exists() {
        return Err("Destination already exists — overwrite is disabled.".to_string());
    }
    if let Some(parent) = dst.parent() {
        if !parent.exists() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Could not create destination folder: {err}"))?;
        }
    }
    fs::rename(&from, &dst).map_err(|_| {
        "Move requires the same drive (cross-drive delete is disabled). Use copy_path instead."
            .to_string()
    })?;
    Ok(format!(
        "Moved '{}' -> '{}'",
        format_relative_or_full(&from),
        format_relative_or_full(&dst)
    ))
}

pub fn check_openable(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("File or folder does not exist.".to_string());
    }
    if path.is_file() {
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            let low = ext.to_ascii_lowercase();
            if BLOCKED_OPEN_EXTS.contains(&low.as_str()) {
                return Err(format!(
                    "Opening executable/script file '.{low}' is blocked for safety."
                ));
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
pub fn open_path(raw_path: &str) -> Result<(String, Option<isize>), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let path = resolve_safe_path(raw_path)?;
    check_openable(&path)?;
    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let target: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let res = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        return Err("Could not open that file or folder.".to_string());
    }
    Ok((format!("Opened '{}'", format_relative_or_full(&path)), None))
}

#[cfg(not(windows))]
pub fn open_path(_raw_path: &str) -> Result<(String, Option<isize>), String> {
    Err("open_path is currently implemented on Windows only.".to_string())
}

#[cfg(windows)]
pub fn reveal_path(raw_path: &str) -> Result<String, String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};

    let path = resolve_safe_path(raw_path)?;
    if !path.exists() {
        return Err("File or folder does not exist.".to_string());
    }
    if path.is_dir() {
        return open_path(raw_path).map(|(msg, _)| msg);
    }
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: Valid NUL-terminated UTF-16 path; PIDL freed with ILFree on every exit path.
    let pidl = unsafe { ILCreateFromPathW(PCWSTR(wide.as_ptr())) };
    if pidl.is_null() {
        return Err("Could not locate file in Explorer.".to_string());
    }
    let res = unsafe { SHOpenFolderAndSelectItems(pidl, None, 0) };
    unsafe {
        ILFree(Some(pidl));
    }
    if res.is_err() {
        // Fallback: open parent folder cleanly without shell string args.
        if let Some(parent) = path.parent() {
            let _ = open_path(&parent.to_string_lossy());
        }
    }
    Ok(format!(
        "Revealed '{}' in Explorer",
        format_relative_or_full(&path)
    ))
}

#[cfg(not(windows))]
pub fn reveal_path(_raw_path: &str) -> Result<String, String> {
    Err("reveal_path is currently implemented on Windows only.".to_string())
}

pub fn system_info_summary() -> String {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let ts = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute()
    );
    format!(
        "Local time: {ts} | OS: {} {} | Roots: {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        available_roots_summary()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("decibeat_fm_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn blocks_traversal_system_dirs_secrets_and_executables() {
        assert!(resolve_safe_path("desktop/../secrets.txt").is_err());
        assert!(resolve_safe_path(r"C:\Windows\System32\drivers").is_err());
        assert!(resolve_safe_path(r"C:\Program Files\Git").is_err());
        assert!(resolve_safe_path("home/.ssh/id_rsa").is_err());
        assert!(resolve_safe_path("documents/.env").is_err());
        assert!(resolve_safe_path("downloads/credentials.json").is_err());
        assert!(resolve_safe_path("documents/keys.pem").is_err());
        assert!(resolve_safe_path("home/AppData/Local/Google/Chrome/User Data").is_err());

        let tmp = temp_test_dir("exec");
        let bat = tmp.join("evil.bat");
        fs::write(&bat, "echo hi").unwrap();
        assert!(check_openable(&bat).is_err());
        assert!(ensure_safe_write_ext(&bat).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn non_destructive_create_append_copy_move_and_search() {
        let tmp = temp_test_dir("ops");
        let sub = tmp.join("notes");
        let created_dir = create_folder(&sub.to_string_lossy()).unwrap();
        assert!(created_dir.contains("Created folder"));

        let f1 = sub.join("todo.md");
        create_file(&f1.to_string_lossy(), "line1\n").unwrap();
        // Overwrite MUST fail.
        assert!(create_file(&f1.to_string_lossy(), "clobber").is_err());

        // Append keeps existing data.
        append_file(&f1.to_string_lossy(), "line2\n").unwrap();
        let read = read_file_text(&f1.to_string_lossy()).unwrap();
        assert!(read.contains("line1") && read.contains("line2"));

        // Copy refuses existing target.
        let f2 = sub.join("todo_copy.md");
        copy_path(&f1.to_string_lossy(), &f2.to_string_lossy()).unwrap();
        assert!(copy_path(&f1.to_string_lossy(), &f2.to_string_lossy()).is_err());

        // Move/rename refuses existing target, works for new name.
        let f3 = sub.join("todo_renamed.md");
        assert!(move_path(&f2.to_string_lossy(), &f1.to_string_lossy()).is_err());
        move_path(&f2.to_string_lossy(), &f3.to_string_lossy()).unwrap();
        assert!(f3.exists());

        // Search finds .md files.
        let found =
            search_files(&tmp.to_string_lossy(), Some("todo"), Some("md"), Some(10)).unwrap();
        assert!(found.contains("todo.md") && found.contains("todo_renamed.md"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
