//! Strict schema, allowlists, URL validation, and two-tier permission gate for Mode 3.
//! Zero free-form shell commands or AI-supplied executable paths are ever accepted.

use serde::{Deserialize, Serialize};

pub const MAX_PLAN_STEPS: usize = 24;
pub const MAX_AGENT_TURNS: usize = 8;
pub const MAX_TOTAL_AGENT_STEPS: usize = 32;
pub const MAX_TOTAL_WAIT_MS: u64 = 12_000;
const MAX_TEXT_LEN: usize = 4_000;
const MAX_QUERY_LEN: usize = 240;
const MAX_REPEAT_COUNT: u8 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Continue,
    Done,
    AskUser,
    Unsupported,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTurn {
    #[serde(default = "default_status_done")]
    pub status: AgentStatus,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub steps: Vec<ControlAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writing: Option<super::writing::Writing>,
}

fn default_status_done() -> AgentStatus {
    AgentStatus::Done
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionTier {
    Direct,
    ConfirmRequired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlPlan {
    #[serde(default)]
    pub summary: String,
    pub steps: Vec<ControlAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum ControlAction {
    OpenApp {
        app_id: String,
    },
    OpenUrl {
        target: String,
    },
    WebSearch {
        engine: String,
        query: String,
    },
    TypeText {
        text: String,
    },
    SendShortcut {
        keys: Vec<String>,
        #[serde(default)]
        count: Option<u8>,
    },
    WindowControl {
        operation: String,
        #[serde(default)]
        target_title: Option<String>,
    },
    MediaKey {
        operation: String,
        #[serde(default)]
        count: Option<u8>,
    },
    OpenSettings {
        page: String,
    },
    SystemAction {
        operation: String,
    },
    Power {
        operation: String,
    },
    WaitMs {
        ms: u64,
    },
    // --- Non-destructive File Manager ---
    ListFiles {
        path: String,
        #[serde(default)]
        sort: Option<String>,
        #[serde(default)]
        extension: Option<String>,
        #[serde(default)]
        limit: Option<usize>,
    },
    SearchFiles {
        root: String,
        #[serde(default)]
        query: Option<String>,
        #[serde(default)]
        extension: Option<String>,
        #[serde(default)]
        limit: Option<usize>,
    },
    ReadFile {
        path: String,
    },
    CreateFolder {
        path: String,
    },
    CreateFile {
        path: String,
        content: String,
    },
    AppendFile {
        path: String,
        content: String,
    },
    SaveClipboardToFile {
        path: String,
        #[serde(default)]
        append: bool,
    },
    CopyPath {
        from: String,
        to: String,
    },
    MovePath {
        from: String,
        to: String,
    },
    OpenPath {
        path: String,
    },
    RevealPath {
        path: String,
    },
    // --- Awareness, Clipboard & Safe UI Automation ---
    ListWindows,
    GetClipboard,
    SetClipboard {
        text: String,
    },
    InspectUi,
    ClickUiElement {
        name: String,
    },
    SystemInfo,
}

/// Allowlisted desktop apps mapped to fixed shell-free ShellExecuteW targets.
pub const ALLOWED_APPS: &[(&str, &str)] = &[
    ("calculator", "calc.exe"),
    ("notepad", "notepad.exe"),
    ("paint", "mspaint.exe"),
    ("explorer", "explorer.exe"),
    ("settings", "ms-settings:"),
    ("task_manager", "taskmgr.exe"),
    ("cmd", "cmd.exe"),
    ("powershell", "powershell.exe"),
    ("terminal", "wt.exe"),
    ("vscode", "vscode:"),
    ("chrome", "chrome.exe"),
    ("edge", "msedge.exe"),
    ("firefox", "firefox.exe"),
    ("brave", "brave.exe"),
    ("spotify", "spotify:"),
    ("discord", "discord:"),
    ("whatsapp", "whatsapp:"),
    ("telegram", "tg:"),
    ("slack", "slack:"),
    ("word", "winword.exe"),
    ("excel", "excel.exe"),
    ("powerpoint", "powerpnt.exe"),
    ("snipping_tool", "ms-screenclip:"),
    ("clock", "ms-clock:"),
    ("store", "ms-windows-store:"),
    ("control_panel", "control.exe"),
    ("device_manager", "devmgmt.msc"),
    ("sound_mixer", "sndvol.exe"),
    ("calendar", "outlookcal:"),
    ("mail", "mailto:"),
    ("photos", "ms-photos:"),
    ("camera", "microsoft.windows.camera:"),
];

/// Allowlisted Windows Settings pages mapped to exact `ms-settings:` URIs.
pub const ALLOWED_SETTINGS: &[(&str, &str)] = &[
    ("sound", "ms-settings:sound"),
    ("display", "ms-settings:display"),
    ("wifi", "ms-settings:network-wifi"),
    ("network", "ms-settings:network"),
    ("bluetooth", "ms-settings:bluetooth"),
    ("battery", "ms-settings:batterysaver"),
    ("power", "ms-settings:powersleep"),
    ("storage", "ms-settings:storagesense"),
    ("apps", "ms-settings:appsfeatures"),
    ("default_apps", "ms-settings:defaultapps"),
    ("notifications", "ms-settings:notifications"),
    ("privacy", "ms-settings:privacy"),
    ("microphone", "ms-settings:privacy-microphone"),
    ("camera", "ms-settings:privacy-webcam"),
    ("keyboard", "ms-settings:keyboard"),
    ("mouse", "ms-settings:mousetouchpad"),
    ("time", "ms-settings:dateandtime"),
    ("language", "ms-settings:regionlanguage"),
    ("update", "ms-settings:windowsupdate"),
    ("about", "ms-settings:about"),
    ("personalize", "ms-settings:personalization"),
    ("themes", "ms-settings:themes"),
    ("taskbar", "ms-settings:taskbar"),
    ("multitasking", "ms-settings:multitasking"),
    ("clipboard", "ms-settings:clipboard"),
    ("accessibility", "ms-settings:easeofaccess-display"),
];

pub const ALLOWED_SEARCH_ENGINES: &[(&str, &str)] = &[
    ("google", "https://www.google.com/search?q="),
    ("youtube", "https://www.youtube.com/results?search_query="),
    ("github", "https://github.com/search?q="),
    ("bing", "https://www.bing.com/search?q="),
    ("duckduckgo", "https://duckduckgo.com/?q="),
    ("stackoverflow", "https://stackoverflow.com/search?q="),
    (
        "wikipedia",
        "https://en.wikipedia.org/wiki/Special:Search?search=",
    ),
    ("maps", "https://www.google.com/maps/search/?api=1&query="),
];

pub const ALLOWED_WINDOW_OPS: &[&str] = &[
    "minimize",
    "maximize",
    "restore",
    "snap_left",
    "snap_right",
    "snap_top",
    "snap_bottom",
    "center",
    "desktop",
    "switch_next",
    "switch_prev",
    "focus_app",
    "close_active",
];

pub const ALLOWED_MEDIA_OPS: &[&str] = &[
    "volume_up",
    "volume_down",
    "mute",
    "play_pause",
    "next_track",
    "prev_track",
    "stop_media",
];

pub const ALLOWED_SYSTEM_OPS: &[&str] = &[
    "screenshot",
    "clipboard_history",
    "emoji_picker",
    "task_view",
    "lock",
];

pub const ALLOWED_POWER_OPS: &[&str] = &["shutdown", "restart", "sleep", "sign_out"];

/// Normalizes common key aliases BEFORE allowlist and Tier-2 safety checks so
/// e.g. `["CONTROL","ALT","DEL"]` or `["META","L"]` never bypass confirmation.
pub fn normalize_key_alias(raw: &str) -> String {
    let up = raw.trim().to_ascii_uppercase();
    match up.as_str() {
        "CONTROL" | "LCTRL" | "RCTRL" => "CTRL",
        "ESCAPE" => "ESC",
        "DEL" => "DELETE",
        "RETURN" => "ENTER",
        "WINDOWS" | "SUPER" | "META" | "LWIN" | "RWIN" => "WIN",
        "OPTION" | "LALT" | "RALT" => "ALT",
        "PGUP" => "PAGEUP",
        "PGDN" => "PAGEDOWN",
        "ADD" => "PLUS",
        "SUBTRACT" => "MINUS",
        "BKSP" => "BACKSPACE",
        _ => return up,
    }
    .to_string()
}

pub fn is_allowed_key(raw: &str) -> bool {
    let k = normalize_key_alias(raw);
    if matches!(
        k.as_str(),
        "CTRL"
            | "SHIFT"
            | "ALT"
            | "WIN"
            | "TAB"
            | "ENTER"
            | "ESC"
            | "SPACE"
            | "BACKSPACE"
            | "DELETE"
            | "HOME"
            | "END"
            | "PAGEUP"
            | "PAGEDOWN"
            | "UP"
            | "DOWN"
            | "LEFT"
            | "RIGHT"
            | "PLUS"
            | "MINUS"
            | "COMMA"
            | "PERIOD"
            | "SLASH"
            | "F1"
            | "F2"
            | "F3"
            | "F4"
            | "F5"
            | "F6"
            | "F7"
            | "F8"
            | "F9"
            | "F10"
            | "F11"
            | "F12"
    ) {
        return true;
    }
    k.len() == 1 && k.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub fn lookup_app(app_id: &str) -> Option<&'static str> {
    let key = app_id.trim().to_ascii_lowercase();
    ALLOWED_APPS
        .iter()
        .find(|(id, _)| *id == key)
        .map(|(_, target)| *target)
}

pub fn lookup_settings(page: &str) -> Option<&'static str> {
    let key = page.trim().to_ascii_lowercase();
    ALLOWED_SETTINGS
        .iter()
        .find(|(id, _)| *id == key)
        .map(|(_, uri)| *uri)
}

pub fn lookup_search_base(engine: &str) -> Option<&'static str> {
    let key = engine.trim().to_ascii_lowercase();
    ALLOWED_SEARCH_ENGINES
        .iter()
        .find(|(id, _)| *id == key)
        .map(|(_, base)| *base)
}

/// Strictly permits only well-formed `http://` or `https://` URLs with no control/shell characters.
pub fn validate_http_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2_048 {
        return Err("Invalid URL length.".to_string());
    }
    if trimmed.bytes().any(|b| b <= 0x20 || b == 0x7F) {
        return Err("URL contains invalid control characters or whitespace.".to_string());
    }
    if trimmed.contains(['`', '|', ';', '<', '>', '"', '\'', '\\']) {
        return Err("URL contains disallowed characters.".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return Err("Only http:// and https:// URLs are allowed.".to_string());
    };
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..host_end];
    if host.is_empty()
        || host.contains('@')
        || host.contains("..")
        || host.starts_with('.')
        || host.ends_with('.')
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'))
    {
        return Err("Invalid URL host.".to_string());
    }
    if let Some((_, port)) = host.rsplit_once(':') {
        if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
            return Err("Invalid URL port.".to_string());
        }
    }
    Ok(trimmed.to_string())
}

pub fn percent_encode_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw.trim().bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn action_tier(action: &ControlAction) -> ActionTier {
    match action {
        ControlAction::Power { .. } => ActionTier::ConfirmRequired,
        ControlAction::SystemAction { operation } if operation.eq_ignore_ascii_case("lock") => {
            ActionTier::ConfirmRequired
        }
        ControlAction::WindowControl { operation, .. }
            if operation.eq_ignore_ascii_case("close_active") =>
        {
            ActionTier::ConfirmRequired
        }
        ControlAction::SendShortcut { keys, .. } => {
            let norm: Vec<String> = keys.iter().map(|k| normalize_key_alias(k)).collect();
            let has = |k: &str| norm.iter().any(|x| x == k);
            // Gate destructive/system/Run-dialog combos so AI cannot bypass allowlist via WIN+R.
            if (has("ALT") && has("F4"))
                || (has("CTRL") && has("SHIFT") && has("DELETE"))
                || (has("CTRL") && has("ALT") && has("DELETE"))
                || (has("SHIFT") && has("DELETE"))
                || (has("WIN") && has("L"))
                || (has("WIN") && has("R"))
            {
                ActionTier::ConfirmRequired
            } else {
                ActionTier::Direct
            }
        }
        _ => ActionTier::Direct,
    }
}

/// Detects multi-step shell-escape patterns (e.g. opening cmd/powershell/terminal + typing,
/// pasting, or pressing Enter in the same plan) and returns the earliest gate index.
pub fn first_gate_index(steps: &[ControlAction]) -> Option<usize> {
    let has_shell_input = steps.iter().any(|s| match s {
        ControlAction::TypeText { .. } => true,
        ControlAction::SendShortcut { keys, .. } => {
            let norm: Vec<String> = keys.iter().map(|k| normalize_key_alias(k)).collect();
            norm.iter().any(|k| k == "ENTER")
                || (norm.iter().any(|k| k == "CTRL") && norm.iter().any(|k| k == "V"))
        }
        _ => false,
    });
    for (idx, step) in steps.iter().enumerate() {
        if action_tier(step) == ActionTier::ConfirmRequired {
            return Some(idx);
        }
        if has_shell_input {
            if let ControlAction::OpenApp { app_id } = step {
                if matches!(app_id.as_str(), "cmd" | "powershell" | "terminal") {
                    return Some(idx);
                }
            }
        }
    }
    None
}

pub fn action_label(action: &ControlAction) -> String {
    match action {
        ControlAction::OpenApp { app_id } => format!("Open {app_id}"),
        ControlAction::OpenUrl { target } => {
            let host = target
                .split("://")
                .nth(1)
                .unwrap_or(target)
                .split('/')
                .next()
                .unwrap_or(target);
            format!("Open {host}")
        }
        ControlAction::WebSearch { engine, .. } => format!("Search {engine}"),
        ControlAction::TypeText { .. } => "Type text".to_string(),
        ControlAction::SendShortcut { keys, count } => {
            let base = format!("Press {}", keys.join("+"));
            match count {
                Some(n) if *n > 1 => format!("{base} x{n}"),
                _ => base,
            }
        }
        ControlAction::WindowControl {
            operation,
            target_title,
        } => {
            if let Some(t) = target_title.as_deref().filter(|s| !s.trim().is_empty()) {
                format!("Window {operation} ({t})")
            } else {
                format!("Window {operation}")
            }
        }
        ControlAction::MediaKey { operation, count } => match count {
            Some(n) if *n > 1 => format!("Media {operation} x{n}"),
            _ => format!("Media {operation}"),
        },
        ControlAction::OpenSettings { page } => format!("Open {page} settings"),
        ControlAction::SystemAction { operation } => format!("System {operation}"),
        ControlAction::Power { operation } => format!("Power: {operation}"),
        ControlAction::WaitMs { ms } => format!("Wait {ms}ms"),
        ControlAction::ListFiles { path, .. } => format!("List files ({path})"),
        ControlAction::SearchFiles { root, query, .. } => {
            let q = query.as_deref().unwrap_or("*").trim();
            format!("Search files in {root}: {q}")
        }
        ControlAction::ReadFile { path } => format!("Read {path}"),
        ControlAction::CreateFolder { path } => format!("Create folder {path}"),
        ControlAction::CreateFile { path, .. } => format!("Create file {path}"),
        ControlAction::AppendFile { path, .. } => format!("Append file {path}"),
        ControlAction::SaveClipboardToFile { path, .. } => {
            format!("Save clipboard to {path}")
        }
        ControlAction::CopyPath { from, to } => format!("Copy {from} -> {to}"),
        ControlAction::MovePath { from, to } => format!("Move {from} -> {to}"),
        ControlAction::OpenPath { path } => format!("Open {path}"),
        ControlAction::RevealPath { path } => format!("Reveal {path}"),
        ControlAction::ListWindows => "Inspect open windows".to_string(),
        ControlAction::GetClipboard => "Read clipboard".to_string(),
        ControlAction::SetClipboard { .. } => "Copy text to clipboard".to_string(),
        ControlAction::InspectUi => "Inspect active window UI".to_string(),
        ControlAction::ClickUiElement { name } => format!("Click '{name}'"),
        ControlAction::SystemInfo => "Check system info".to_string(),
    }
}

pub fn validate_action(action: &ControlAction) -> Result<ControlAction, String> {
    match action {
        ControlAction::OpenApp { app_id } => {
            let id = app_id.trim().to_ascii_lowercase();
            if lookup_app(&id).is_none() && super::apps::find_custom_app_target(&id).is_none() {
                return Err(format!("Unsupported app id: {id}"));
            }
            Ok(ControlAction::OpenApp { app_id: id })
        }
        ControlAction::OpenUrl { target } => Ok(ControlAction::OpenUrl {
            target: validate_http_url(target)?,
        }),
        ControlAction::WebSearch { engine, query } => {
            let eng = engine.trim().to_ascii_lowercase();
            if lookup_search_base(&eng).is_none() {
                return Err(format!("Unsupported search engine: {eng}"));
            }
            let q = query.trim();
            if q.is_empty() || q.chars().count() > MAX_QUERY_LEN {
                return Err("Search query is empty or too long.".to_string());
            }
            Ok(ControlAction::WebSearch {
                engine: eng,
                query: q.to_string(),
            })
        }
        ControlAction::TypeText { text } => {
            if text.is_empty() || text.chars().count() > MAX_TEXT_LEN {
                return Err("Text length out of safe bounds.".to_string());
            }
            Ok(ControlAction::TypeText { text: text.clone() })
        }
        ControlAction::SendShortcut { keys, count } => {
            if keys.is_empty() || keys.len() > 4 {
                return Err("Shortcuts must contain 1 to 4 keys.".to_string());
            }
            let mut norm = Vec::with_capacity(keys.len());
            for k in keys {
                let up = normalize_key_alias(k);
                if !is_allowed_key(&up) {
                    return Err(format!("Disallowed key in shortcut: {up}"));
                }
                norm.push(up);
            }
            Ok(ControlAction::SendShortcut {
                keys: norm,
                count: count.map(|n| n.clamp(1, MAX_REPEAT_COUNT)),
            })
        }
        ControlAction::WindowControl {
            operation,
            target_title,
        } => {
            let op = operation.trim().to_ascii_lowercase();
            if !ALLOWED_WINDOW_OPS.contains(&op.as_str()) {
                return Err(format!("Unsupported window operation: {op}"));
            }
            let clean_title = target_title
                .as_deref()
                .map(|s| s.trim().chars().take(80).collect::<String>())
                .filter(|s| !s.is_empty());
            if op == "focus_app" && clean_title.is_none() {
                return Err("focus_app requires a target_title.".to_string());
            }
            Ok(ControlAction::WindowControl {
                operation: op,
                target_title: clean_title,
            })
        }
        ControlAction::MediaKey { operation, count } => {
            let op = operation.trim().to_ascii_lowercase();
            if !ALLOWED_MEDIA_OPS.contains(&op.as_str()) {
                return Err(format!("Unsupported media operation: {op}"));
            }
            Ok(ControlAction::MediaKey {
                operation: op,
                count: count.map(|n| n.clamp(1, MAX_REPEAT_COUNT)),
            })
        }
        ControlAction::OpenSettings { page } => {
            let pg = page.trim().to_ascii_lowercase();
            if lookup_settings(&pg).is_none() {
                return Err(format!("Unsupported settings page: {pg}"));
            }
            Ok(ControlAction::OpenSettings { page: pg })
        }
        ControlAction::SystemAction { operation } => {
            let op = operation.trim().to_ascii_lowercase();
            if !ALLOWED_SYSTEM_OPS.contains(&op.as_str()) {
                return Err(format!("Unsupported system action: {op}"));
            }
            Ok(ControlAction::SystemAction { operation: op })
        }
        ControlAction::Power { operation } => {
            let op = operation.trim().to_ascii_lowercase();
            if !ALLOWED_POWER_OPS.contains(&op.as_str()) {
                return Err(format!("Unsupported power operation: {op}"));
            }
            Ok(ControlAction::Power { operation: op })
        }
        ControlAction::WaitMs { ms } => Ok(ControlAction::WaitMs {
            ms: (*ms).clamp(50, 3_000),
        }),
        ControlAction::ListFiles {
            path,
            sort,
            extension,
            limit,
        } => {
            let p = path.trim();
            if p.is_empty() || p.len() > 512 {
                return Err("Invalid list_files path.".to_string());
            }
            Ok(ControlAction::ListFiles {
                path: p.to_string(),
                sort: sort.clone(),
                extension: extension.clone(),
                limit: limit.map(|n| n.clamp(1, 60)),
            })
        }
        ControlAction::SearchFiles {
            root,
            query,
            extension,
            limit,
        } => {
            let r = root.trim();
            if r.is_empty() || r.len() > 512 {
                return Err("Invalid search_files root.".to_string());
            }
            Ok(ControlAction::SearchFiles {
                root: r.to_string(),
                query: query
                    .as_deref()
                    .map(|s| s.trim().chars().take(120).collect::<String>())
                    .filter(|s| !s.is_empty()),
                extension: extension.clone(),
                limit: limit.map(|n| n.clamp(1, 40)),
            })
        }
        ControlAction::ReadFile { path } => Ok(ControlAction::ReadFile {
            path: non_empty_path(path, "read_file")?,
        }),
        ControlAction::CreateFolder { path } => Ok(ControlAction::CreateFolder {
            path: non_empty_path(path, "create_folder")?,
        }),
        ControlAction::CreateFile { path, content } => {
            if content.len() > 128 * 1024 {
                return Err("File content exceeds safe limit.".to_string());
            }
            Ok(ControlAction::CreateFile {
                path: non_empty_path(path, "create_file")?,
                content: content.clone(),
            })
        }
        ControlAction::AppendFile { path, content } => {
            if content.len() > 128 * 1024 {
                return Err("Append content exceeds safe limit.".to_string());
            }
            Ok(ControlAction::AppendFile {
                path: non_empty_path(path, "append_file")?,
                content: content.clone(),
            })
        }
        ControlAction::SaveClipboardToFile { path, append } => {
            Ok(ControlAction::SaveClipboardToFile {
                path: non_empty_path(path, "save_clipboard_to_file")?,
                append: *append,
            })
        }
        ControlAction::CopyPath { from, to } => Ok(ControlAction::CopyPath {
            from: non_empty_path(from, "copy_path.from")?,
            to: non_empty_path(to, "copy_path.to")?,
        }),
        ControlAction::MovePath { from, to } => Ok(ControlAction::MovePath {
            from: non_empty_path(from, "move_path.from")?,
            to: non_empty_path(to, "move_path.to")?,
        }),
        ControlAction::OpenPath { path } => Ok(ControlAction::OpenPath {
            path: non_empty_path(path, "open_path")?,
        }),
        ControlAction::RevealPath { path } => Ok(ControlAction::RevealPath {
            path: non_empty_path(path, "reveal_path")?,
        }),
        ControlAction::ListWindows => Ok(ControlAction::ListWindows),
        ControlAction::GetClipboard => Ok(ControlAction::GetClipboard),
        ControlAction::SetClipboard { text } => {
            if text.is_empty() || text.chars().count() > MAX_TEXT_LEN {
                return Err("Clipboard text length out of safe bounds.".to_string());
            }
            Ok(ControlAction::SetClipboard { text: text.clone() })
        }
        ControlAction::InspectUi => Ok(ControlAction::InspectUi),
        ControlAction::ClickUiElement { name } => {
            let clean = name.trim();
            if clean.is_empty() || clean.chars().count() > 80 {
                return Err("Invalid UI element name.".to_string());
            }
            if super::uia::is_blocked_ui_label(clean) {
                return Err("Clicking destructive/delete/power UI controls is blocked.".to_string());
            }
            Ok(ControlAction::ClickUiElement {
                name: clean.to_string(),
            })
        }
        ControlAction::SystemInfo => Ok(ControlAction::SystemInfo),
    }
}

fn non_empty_path(raw: &str, label: &str) -> Result<String, String> {
    let p = raw.trim();
    if p.is_empty() || p.len() > 512 {
        return Err(format!("Invalid path for {label}."));
    }
    Ok(p.to_string())
}

pub fn validate_plan(plan: ControlPlan) -> Result<ControlPlan, String> {
    if plan.steps.is_empty() {
        return Err("No safe desktop actions matched that request.".to_string());
    }
    if plan.steps.len() > MAX_PLAN_STEPS {
        return Err(format!(
            "Plan exceeds safe limit of {MAX_PLAN_STEPS} steps."
        ));
    }
    let mut validated = Vec::with_capacity(plan.steps.len());
    let mut total_wait = 0u64;
    for step in &plan.steps {
        let clean = validate_action(step)?;
        if let ControlAction::WaitMs { ms } = clean {
            total_wait = total_wait.saturating_add(ms);
            if total_wait > MAX_TOTAL_WAIT_MS {
                return Err("Total wait time exceeds safe limit.".to_string());
            }
        }
        validated.push(clean);
    }
    let summary = if plan.summary.trim().is_empty() {
        validated
            .iter()
            .take(2)
            .map(action_label)
            .collect::<Vec<_>>()
            .join(" -> ")
    } else {
        plan.summary.trim().chars().take(120).collect()
    };
    Ok(ControlPlan {
        summary,
        steps: validated,
    })
}

fn extract_json_slice(raw_output: &str) -> &str {
    let trimmed = raw_output.trim();
    let candidate = if let Some(rest) = trimmed.strip_prefix("```json") {
        rest.trim_start_matches(['\r', '\n'])
            .split("```")
            .next()
            .unwrap_or("")
            .trim()
    } else if let Some(rest) = trimmed.strip_prefix("```") {
        rest.trim_start_matches(['\r', '\n'])
            .split("```")
            .next()
            .unwrap_or("")
            .trim()
    } else {
        trimmed
    };
    if let (Some(s), Some(e)) = (candidate.find('{'), candidate.rfind('}')) {
        if s < e {
            &candidate[s..=e]
        } else {
            candidate
        }
    } else {
        candidate
    }
}

pub fn parse_and_validate_turn(raw_output: &str) -> Result<AgentTurn, String> {
    let slice = extract_json_slice(raw_output);
    let mut parsed: AgentTurn = serde_json::from_str(slice).map_err(|_| {
        "AI returned an unsupported action plan. Try one step at a time.".to_owned()
    })?;
    if parsed.steps.len() > MAX_PLAN_STEPS {
        return Err(format!(
            "Plan exceeds safe limit of {MAX_PLAN_STEPS} steps."
        ));
    }
    let mut validated = Vec::with_capacity(parsed.steps.len());
    let mut total_wait = 0u64;
    for step in &parsed.steps {
        let clean = validate_action(step)?;
        if let ControlAction::WaitMs { ms } = clean {
            total_wait = total_wait.saturating_add(ms);
            if total_wait > MAX_TOTAL_WAIT_MS {
                return Err("Total wait time exceeds safe limit.".to_string());
            }
        }
        validated.push(clean);
    }
    if let Some(writing) = &parsed.writing {
        writing.validate(parsed.status, &validated)?;
    }
    match parsed.status {
        AgentStatus::Continue if validated.is_empty() && parsed.writing.is_none() => {
            return Err("AI requested continue with zero actions.".to_string());
        }
        AgentStatus::Unsupported => {
            let msg = if parsed.message.trim().is_empty() {
                "No safe desktop actions matched that request.".to_string()
            } else {
                parsed.message.trim().chars().take(180).collect()
            };
            return Err(msg);
        }
        _ => {}
    }
    parsed.summary = if parsed.summary.trim().is_empty() {
        validated
            .iter()
            .take(2)
            .map(action_label)
            .collect::<Vec<_>>()
            .join(" -> ")
    } else {
        parsed.summary.trim().chars().take(120).collect()
    };
    parsed.message = parsed.message.trim().chars().take(200).collect();
    parsed.steps = validated;
    Ok(parsed)
}

pub fn parse_and_validate_plan(raw_output: &str) -> Result<ControlPlan, String> {
    let slice = extract_json_slice(raw_output);
    let parsed: ControlPlan = serde_json::from_str(slice).map_err(|_| {
        "AI returned an unsupported action plan. Try one step at a time.".to_owned()
    })?;
    validate_plan(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_urls_unknown_fields_and_disallowed_actions() {
        assert!(validate_http_url("javascript:alert(1)").is_err());
        assert!(validate_http_url("file:///C:/Windows/System32/cmd.exe").is_err());
        assert!(validate_http_url("https://google.com;rm -rf /").is_err());
        assert!(validate_http_url("https://google.com\ncalc").is_err());
        assert!(validate_http_url("https://user:pass@evil.com").is_err());
        assert!(validate_http_url("https://google.com").is_ok());

        let unknown_field =
            r#"{"steps":[{"action":"open_app","app_id":"calculator","shell":"cmd"}]}"#;
        assert!(parse_and_validate_plan(unknown_field).is_err());

        let bad_app = r#"{"steps":[{"action":"open_app","app_id":"format_disk"}]}"#;
        assert!(parse_and_validate_plan(bad_app).is_err());

        let bad_key = r#"{"steps":[{"action":"send_shortcut","keys":["CTRL","EXEC"]}]}"#;
        assert!(parse_and_validate_plan(bad_key).is_err());

        let too_many = format!(
            r#"{{"steps":[{}]}}"#,
            vec![r#"{"action":"wait_ms","ms":100}"#; MAX_PLAN_STEPS + 1].join(",")
        );
        assert!(parse_and_validate_plan(&too_many).is_err());
    }

    #[test]
    fn classifies_destructive_and_power_ops_as_confirm_required() {
        assert_eq!(
            action_tier(&ControlAction::Power {
                operation: "shutdown".into()
            }),
            ActionTier::ConfirmRequired
        );
        assert_eq!(
            action_tier(&ControlAction::SystemAction {
                operation: "lock".into()
            }),
            ActionTier::ConfirmRequired
        );
        assert_eq!(
            action_tier(&ControlAction::WindowControl {
                operation: "close_active".into(),
                target_title: None
            }),
            ActionTier::ConfirmRequired
        );
        assert_eq!(
            action_tier(&ControlAction::SendShortcut {
                keys: vec!["ALT".into(), "F4".into()],
                count: None,
            }),
            ActionTier::ConfirmRequired
        );
        assert_eq!(
            action_tier(&ControlAction::OpenUrl {
                target: "https://google.com".into()
            }),
            ActionTier::Direct
        );
    }

    #[test]
    fn parses_valid_multistep_plan_and_encodes_search_queries() {
        let raw = r#"```json
{"summary":"Search & snap","steps":[{"action":"web_search","engine":"google","query":"tauri 2 icons & tray"},{"action":"wait_ms","ms":400},{"action":"window_control","operation":"snap_left"}]}
```"#;
        let plan = parse_and_validate_plan(raw).unwrap();
        assert_eq!(plan.steps.len(), 3);
        assert_eq!(
            percent_encode_query("tauri 2 icons & tray"),
            "tauri+2+icons+%26+tray"
        );
    }

    #[test]
    fn blocks_shell_escape_chains_and_normalizes_key_aliases() {
        let alias_plan = r#"{"steps":[{"action":"send_shortcut","keys":["control","alt","del"]}]}"#;
        let parsed = parse_and_validate_plan(alias_plan).unwrap();
        assert_eq!(first_gate_index(&parsed.steps), Some(0));

        let win_r = r#"{"steps":[{"action":"send_shortcut","keys":["meta","r"]},{"action":"type_text","text":"whoami"},{"action":"send_shortcut","keys":["return"]}]}"#;
        let parsed_r = parse_and_validate_plan(win_r).unwrap();
        assert_eq!(first_gate_index(&parsed_r.steps), Some(0));

        let ps_escape = r#"{"steps":[{"action":"open_app","app_id":"powershell"},{"action":"wait_ms","ms":600},{"action":"type_text","text":"Remove-Item -Recurse"}]}"#;
        let parsed_ps = parse_and_validate_plan(ps_escape).unwrap();
        assert_eq!(first_gate_index(&parsed_ps.steps), Some(0));

        // Opening cmd + pasting clipboard could execute arbitrary commands -> gated
        let cmd_paste = r#"{"steps":[{"action":"open_app","app_id":"cmd"},{"action":"send_shortcut","keys":["control","v"]}]}"#;
        assert_eq!(
            first_gate_index(&parse_and_validate_plan(cmd_paste).unwrap().steps),
            Some(0)
        );

        // Benign shell open alone (without typing/pasting/enter) stays allowed
        let ps_open = r#"{"steps":[{"action":"open_app","app_id":"terminal"}]}"#;
        assert_eq!(
            first_gate_index(&parse_and_validate_plan(ps_open).unwrap().steps),
            None
        );

        // Shift+Delete permanently deletes files -> gated
        let shift_del = r#"{"steps":[{"action":"send_shortcut","keys":["shift","del"]}]}"#;
        assert_eq!(
            first_gate_index(&parse_and_validate_plan(shift_del).unwrap().steps),
            Some(0)
        );

        // Invalid URL ports and double dots rejected
        assert!(validate_http_url("https://google.com:abc").is_err());
        assert!(validate_http_url("https://google..com").is_err());
        assert!(validate_http_url("https://localhost:8080/ok").is_ok());

        // Safe multi-step notepad flow stays Direct
        let safe_multi = r#"{"steps":[{"action":"open_app","app_id":"notepad"},{"action":"wait_ms","ms":500},{"action":"type_text","text":"hello world"},{"action":"send_shortcut","keys":["control","a"]},{"action":"send_shortcut","keys":["ctrl","c"]}]}"#;
        assert_eq!(
            first_gate_index(&parse_and_validate_plan(safe_multi).unwrap().steps),
            None
        );

        // Wait budget overflow rejected
        let wait_bomb = r#"{"steps":[{"action":"wait_ms","ms":3000},{"action":"wait_ms","ms":3000},{"action":"wait_ms","ms":3000},{"action":"wait_ms","ms":3000},{"action":"wait_ms","ms":500}]}"#;
        assert!(parse_and_validate_plan(wait_bomb).is_err());

        // Nested 15-step task-inside-a-task plan stays accepted when within MAX_PLAN_STEPS (24)
        let nested_15 = r#"{"summary":"Nested research sprint","steps":[
            {"action":"open_app","app_id":"chrome"},{"action":"wait_ms","ms":500},
            {"action":"web_search","engine":"github","query":"tauri rust"},
            {"action":"window_control","operation":"snap_right"},
            {"action":"open_app","app_id":"notepad"},{"action":"wait_ms","ms":500},
            {"action":"window_control","operation":"snap_left"},
            {"action":"type_text","text":"Tauri Notes"},
            {"action":"send_shortcut","keys":["ENTER"]},
            {"action":"type_text","text":"Check docs"},
            {"action":"send_shortcut","keys":["CTRL","A"]},
            {"action":"send_shortcut","keys":["CTRL","C"]},
            {"action":"open_app","app_id":"calculator"},{"action":"wait_ms","ms":500},
            {"action":"window_control","operation":"snap_bottom"}
        ]}"#;
        let parsed_nested = parse_and_validate_plan(nested_15).unwrap();
        assert_eq!(parsed_nested.steps.len(), 15);
        assert_eq!(first_gate_index(&parsed_nested.steps), None);

        // Negative wait & empty query rejected
        assert!(parse_and_validate_plan(r#"{"steps":[{"action":"wait_ms","ms":-50}]}"#).is_err());
        assert!(parse_and_validate_plan(
            r#"{"steps":[{"action":"web_search","engine":"google","query":"   "}]}"#
        )
        .is_err());

        // Zero-delete invariant: destructive UI clicks & fake delete_file actions rejected
        assert!(parse_and_validate_turn(
            r#"{"status":"done","steps":[{"action":"delete_file","path":"desktop/a.txt"}]}"#
        )
        .is_err());
        assert!(parse_and_validate_turn(
            r#"{"status":"done","steps":[{"action":"click_ui_element","name":"Delete Forever"}]}"#
        )
        .is_err());

        // Multi-turn continue requires steps; ask_user allows empty steps
        assert!(parse_and_validate_turn(r#"{"status":"continue","steps":[]}"#).is_err());
        let ask = parse_and_validate_turn(
            r#"{"status":"ask_user","message":"2 PDFs found — which one?","steps":[]}"#,
        )
        .unwrap();
        assert_eq!(ask.status, AgentStatus::AskUser);

        // File manager actions + repeat count validate cleanly
        let fm = parse_and_validate_turn(
            r#"{"status":"continue","summary":"Find PDF","steps":[{"action":"list_files","path":"downloads","sort":"modified_desc","extension":"pdf","limit":5},{"action":"media_key","operation":"volume_up","count":4}]}"#,
        )
        .unwrap();
        assert_eq!(fm.status, AgentStatus::Continue);
        assert_eq!(fm.steps.len(), 2);
    }
}
