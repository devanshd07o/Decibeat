//! Local Capability RAG (zero user history/PII indexing).
//! Retrieves ONLY the minimal relevant action schemas & redacted window metadata needed for the
//! current spoken request so every AI turn stays small, fast, accurate, and private.

use std::collections::HashSet;

struct CapabilityCard {
    keywords: &'static [&'static str],
    schema: &'static str,
    always_compact: bool,
}

const CATALOG: &[CapabilityCard] = &[
    CapabilityCard {
        keywords: &[
            "open",
            "launch",
            "start",
            "khol",
            "kholo",
            "chalao",
            "app",
            "calc",
            "calculator",
            "notepad",
            "paint",
            "explorer",
            "files",
            "folder",
            "vscode",
            "code",
            "chrome",
            "edge",
            "firefox",
            "brave",
            "browser",
            "terminal",
            "powershell",
            "cmd",
            "task",
            "spotify",
            "discord",
            "whatsapp",
            "telegram",
            "slack",
            "word",
            "excel",
            "powerpoint",
            "snip",
            "clock",
            "store",
            "photos",
            "camera",
            "mail",
            "calendar",
            "mixer",
            "control",
            "खोल",
            "खोलो",
            "चलाओ",
            "नोटपैड",
            "कैलकुलेटर",
            "पेंट",
            "क्रोम",
            "एक्सप्लोरर",
            "ब्राउज़र",
            "टर्मिनल",
        ],
        schema: r#"open_app: {"action":"open_app","app_id":"calculator|notepad|paint|explorer|settings|task_manager|cmd|powershell|terminal|vscode|chrome|edge|firefox|brave|spotify|discord|whatsapp|telegram|slack|word|excel|powerpoint|snipping_tool|clock|store|control_panel|device_manager|sound_mixer|calendar|mail|photos|camera"}"#,
        always_compact: true,
    },
    CapabilityCard {
        keywords: &[
            "url",
            "website",
            "site",
            "web",
            "google",
            "youtube",
            "github",
            "gmail",
            "khol",
            "kholo",
            "browse",
            "link",
            "page",
            "http",
            "https",
            ".com",
            "वेबसाइट",
            "गूगल",
            "यूट्यूब",
            "खोलो",
        ],
        schema: r#"open_url: {"action":"open_url","target":"https://exact-domain-or-url"}"#,
        always_compact: true,
    },
    CapabilityCard {
        keywords: &[
            "search",
            "find",
            "dhundo",
            "khojo",
            "google",
            "youtube",
            "github",
            "bing",
            "duckduckgo",
            "stackoverflow",
            "wikipedia",
            "wiki",
            "maps",
            "video",
            "song",
            "सर्च",
            "खोजो",
            "ढूंढो",
            "यूट्यूब",
            "गूगल",
        ],
        schema: r#"web_search: {"action":"web_search","engine":"google|youtube|github|bing|duckduckgo|stackoverflow|wikipedia|maps","query":"clean query"}"#,
        always_compact: false,
    },
    CapabilityCard {
        keywords: &[
            "type",
            "write",
            "likh",
            "likho",
            "paste",
            "enter",
            "insert",
            "message",
            "text",
            "bhej",
            "hello",
            "draft",
            "लिख",
            "लिखो",
            "टाइप",
            "पेस्ट",
        ],
        schema: r#"type_text: {"action":"type_text","text":"exact text to insert at cursor"}"#,
        always_compact: false,
    },
    CapabilityCard {
        keywords: &[
            "shortcut",
            "hotkey",
            "press",
            "dabao",
            "key",
            "combo",
            "ctrl",
            "alt",
            "shift",
            "win",
            "copy",
            "paste",
            "cut",
            "undo",
            "redo",
            "save",
            "select",
            "tab",
            "new tab",
            "close tab",
            "find",
            "refresh",
            "reload",
            "escape",
            "esc",
            "enter",
            "backspace",
            "delete",
            "zoom",
            "fullscreen",
            "f11",
            "f5",
            "task manager",
            "कॉपी",
            "पेस्ट",
            "सेलेक्ट",
            "सेव",
            "दबाओ",
            "टैब",
        ],
        schema: r#"send_shortcut: {"action":"send_shortcut","keys":["CTRL","C"],"count":1} (count 1..10 optional; allowed keys: CTRL,SHIFT,ALT,WIN,TAB,ENTER,ESC,SPACE,BACKSPACE,DELETE,HOME,END,PAGEUP,PAGEDOWN,UP,DOWN,LEFT,RIGHT,F1-F12,A-Z,0-9,PLUS,MINUS,COMMA,PERIOD,SLASH; max 4 keys; recipes: copy=CTRL+C, paste=CTRL+V, select_all=CTRL+A, save=CTRL+S, undo=CTRL+Z, new_tab=CTRL+T, close_tab=CTRL+W, reopen_tab=CTRL+SHIFT+T, taskmgr=CTRL+SHIFT+ESC, run=WIN+R)"#,
        always_compact: false,
    },
    CapabilityCard {
        keywords: &[
            "window",
            "minimize",
            "maximize",
            "restore",
            "snap",
            "left",
            "right",
            "top",
            "bottom",
            "half",
            "split",
            "side",
            "center",
            "desktop",
            "hide",
            "show",
            "switch",
            "focus",
            "bring",
            "band",
            "close",
            "quit",
            "exit",
            "alt+tab",
            "next",
            "previous",
            "prev",
            "screen",
            "arrange",
            "विंडो",
            "बंद",
            "स्नैप",
            "बाएं",
            "दाएं",
            "फोकस",
        ],
        schema: r#"window_control: {"action":"window_control","operation":"minimize|maximize|restore|snap_left|snap_right|snap_top|snap_bottom|center|desktop|switch_next|switch_prev|focus_app|close_active","target_title":"optional substring for focus_app"}"#,
        always_compact: false,
    },
    CapabilityCard {
        keywords: &[
            "volume",
            "sound",
            "audio",
            "mute",
            "unmute",
            "loud",
            "quiet",
            "louder",
            "quieter",
            "awaz",
            "awaaz",
            "kam",
            "zyada",
            "badhao",
            "ghatao",
            "music",
            "play",
            "pause",
            "resume",
            "next",
            "prev",
            "previous",
            "track",
            "song",
            "gaana",
            "stop",
            "media",
            "आवाज़",
            "आवाज",
            "म्यूट",
            "वॉल्यूम",
            "गाना",
        ],
        schema: r#"media_key: {"action":"media_key","operation":"volume_up|volume_down|mute|play_pause|next_track|prev_track|stop_media","count":1} (count 1..10 optional)"#,
        always_compact: false,
    },
    CapabilityCard {
        keywords: &[
            "settings",
            "setting",
            "wifi",
            "wi-fi",
            "bluetooth",
            "sound",
            "display",
            "brightness",
            "battery",
            "power",
            "storage",
            "apps",
            "default",
            "notification",
            "privacy",
            "mic",
            "microphone",
            "camera",
            "keyboard",
            "mouse",
            "time",
            "date",
            "language",
            "update",
            "about",
            "theme",
            "wallpaper",
            "personalize",
            "taskbar",
            "clipboard",
            "accessibility",
            "network",
            "internet",
            "hotspot",
            "सेटिंग",
            "सेटिंग्स",
            "ब्लूटूथ",
            "डिस्प्ले",
            "वाईफाई",
        ],
        schema: r#"open_settings: {"action":"open_settings","page":"sound|display|wifi|network|bluetooth|battery|power|storage|apps|default_apps|notifications|privacy|microphone|camera|keyboard|mouse|time|language|update|about|personalize|themes|taskbar|multitasking|clipboard|accessibility"}"#,
        always_compact: false,
    },
    CapabilityCard {
        keywords: &[
            "screenshot",
            "capture",
            "snip",
            "clipboard",
            "emoji",
            "task view",
            "lock",
            "screen",
            "tala",
            "स्क्रीनशॉट",
            "लॉक",
            "इमोजी",
        ],
        schema: r#"system_action: {"action":"system_action","operation":"screenshot|clipboard_history|emoji_picker|task_view|lock"} (lock requires user confirmation)"#,
        always_compact: false,
    },
    CapabilityCard {
        keywords: &[
            "shutdown",
            "shut down",
            "power off",
            "restart",
            "reboot",
            "sleep",
            "sign out",
            "logout",
            "log out",
            "band kar",
            "off kar",
            "शटडाउन",
            "रीस्टार्ट",
            "लैपटॉप बंद",
        ],
        schema: r#"power: {"action":"power","operation":"shutdown|restart|sleep|sign_out"} (always requires user confirmation)"#,
        always_compact: false,
    },
    CapabilityCard {
        keywords: &[
            "then",
            "after",
            "wait",
            "and",
            "phir",
            "uske baad",
            "fir",
            "ruk",
            "second",
            "sec",
            "pause",
            "step",
            "open",
            "type",
            "search",
            "और",
            "फिर",
            "उसके बाद",
            "रुको",
            "खोलो",
        ],
        schema: r#"wait_ms: {"action":"wait_ms","ms":500} (field is "ms" 50..3000, NEVER "duration"; use after open_app before typing/snapping)"#,
        always_compact: true,
    },
    CapabilityCard {
        keywords: &[
            "file",
            "files",
            "folder",
            "folders",
            "directory",
            "explorer",
            "desktop",
            "document",
            "documents",
            "download",
            "downloads",
            "picture",
            "pictures",
            "music",
            "video",
            "videos",
            "onedrive",
            "drive",
            "pdf",
            "txt",
            "md",
            "docx",
            "xlsx",
            "pptx",
            "image",
            "photo",
            "latest",
            "newest",
            "recent",
            "list",
            "show",
            "find",
            "search",
            "open",
            "read",
            "content",
            "reveal",
            "select",
            "dhoondo",
            "khojo",
            "dikhao",
            "padho",
            "फाइल",
            "फ़ाइल",
            "फोल्डर",
            "फ़ोल्डर",
            "डाउनलोड",
            "डेस्कटॉप",
            "डॉक्यूमेंट",
            "खोलो",
            "पढ़ो",
            "ढूंढो",
            "दिखाओ",
        ],
        schema: r#"file_browse (non-destructive, ZERO delete; aliases: desktop|documents|downloads|pictures|music|videos|onedrive|home or full path like D:/work):
  - {"action":"list_files","path":"downloads","sort":"modified_desc|name|size_desc","extension":"pdf","limit":15}
  - {"action":"search_files","root":"documents","query":"report","extension":"pdf","limit":15}
  - {"action":"read_file","path":"desktop/notes.txt"}
  - {"action":"open_path","path":"downloads/file.pdf"} (opens folder/doc/media safely; blocks .exe/.bat/.ps1)
  - {"action":"reveal_path","path":"downloads/file.pdf"} (highlights exact item in File Explorer)"#,
        always_compact: false,
    },
    CapabilityCard {
        keywords: &[
            "create",
            "make",
            "new",
            "folder",
            "file",
            "save",
            "write",
            "append",
            "add",
            "note",
            "copy",
            "move",
            "rename",
            "organize",
            "backup",
            "banao",
            "bana",
            "likho",
            "rakh",
            "dal",
            "shift",
            "badlo",
            "naam",
            "नया",
            "बनाओ",
            "सेव",
            "कॉपी",
            "मूव",
            "नाम",
        ],
        schema: r#"file_write (STRICTLY NO DELETE & NO OVERWRITE):
  - {"action":"create_folder","path":"desktop/Project Notes"}
  - {"action":"create_file","path":"desktop/Project Notes/todo.md","content":"text"} (fails if exists)
  - {"action":"append_file","path":"desktop/Project Notes/todo.md","content":"\nmore text"}
  - {"action":"save_clipboard_to_file","path":"documents/clip.txt","append":false} (local, private)
  - {"action":"copy_path","from":"downloads/a.pdf","to":"documents/Archive/a.pdf"}
  - {"action":"move_path","from":"downloads/a.pdf","to":"documents/Archive/a.pdf"} (same-drive rename only)"#,
        always_compact: false,
    },
    CapabilityCard {
        keywords: &[
            "window",
            "windows",
            "open",
            "running",
            "active",
            "clipboard",
            "copied",
            "paste",
            "time",
            "date",
            "system",
            "info",
            "check",
            "see",
            "dekho",
            "kya",
            "konsa",
            "kaunsi",
            "कौनसा",
            "क्या",
            "क्लिपबोर्ड",
            "समय",
            "तारीख",
            "देखो",
        ],
        schema: r#"awareness:
  - {"action":"list_windows"} (lists open redacted window titles)
  - {"action":"get_clipboard"} (reads redacted clipboard preview)
  - {"action":"set_clipboard","text":"clean text"}
  - {"action":"system_info"} (local date/time, OS, user folder roots)"#,
        always_compact: false,
    },
    CapabilityCard {
        keywords: &[
            "click",
            "press",
            "button",
            "tab",
            "menu",
            "ui",
            "screen",
            "control",
            "inspect",
            "see",
            "dialog",
            "dabao",
            "बटन",
            "क्लिक",
            "टैब",
            "मेनू",
            "स्क्रीन",
        ],
        schema: r#"ui_automation (safe UIA; blocks delete/remove/uninstall/format/power buttons):
  - {"action":"inspect_ui"} (reads active window interactive control labels)
  - {"action":"click_ui_element","name":"Save"}"#,
        always_compact: false,
    },
];

pub fn redact_observation(raw: &str, max_chars: usize) -> String {
    let mut out = Vec::new();
    let mut used = 0usize;
    for line in raw.lines() {
        let clean = redact_sensitive_line(line, 260);
        if clean.is_empty() {
            continue;
        }
        if used + clean.len() + 1 > max_chars {
            out.push("…(truncated)".to_string());
            break;
        }
        used += clean.len() + 1;
        out.push(clean);
    }
    out.join("\n")
}

/// Strips query strings, emails, and long secret-like tokens before sending any window title to AI.
pub fn redact_sensitive_title(raw: &str) -> String {
    redact_sensitive_line(raw, 96)
}

pub fn redact_sensitive_line(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let cap = max_chars.max(32);
    let mut cleaned = String::with_capacity(trimmed.len().min(cap));
    for token in trimmed.split_whitespace() {
        if cleaned.len() >= cap {
            break;
        }
        let lower = token.to_ascii_lowercase();
        let digits_only = token.bytes().filter(|b| b.is_ascii_digit()).count();
        let is_secret = (lower.contains('@') && lower.contains('.'))
            || lower.contains("token=")
            || lower.contains("key=")
            || lower.contains("secret=")
            || lower.contains("password=")
            || lower.contains("auth=")
            || lower.starts_with("sk-")
            || lower.starts_with("gsk_")
            || lower.starts_with("aiza")
            || lower == "bearer"
            || digits_only >= 10
            || (token.len() >= 28
                && token
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
        if is_secret {
            cleaned.push_str("[redacted]");
        } else if let Some(q_idx) = token.find('?') {
            cleaned.push_str(&token[..q_idx]);
        } else {
            cleaned.push_str(token);
        }
        cleaned.push(' ');
    }
    cleaned.trim().to_string()
}

pub fn mentions_windows(query: &str) -> bool {
    let q = query.to_ascii_lowercase();
    [
        "window",
        "switch",
        "focus",
        "close",
        "band",
        "bring",
        "maximize",
        "minimize",
        "snap",
        "tab",
        "open app",
        "active",
        "back to",
        "विंडो",
        "फोकस",
        "बंद",
        "स्नैप",
    ]
    .iter()
    .any(|kw| q.contains(kw))
}

/// Retrieves ONLY the top relevant capability cards for a query (max `max_cards`),
/// plus redacted active window & matching open window titles when relevant.
pub fn retrieve_context(
    query: &str,
    active_window_title: Option<&str>,
    open_windows: &[String],
    max_cards: usize,
) -> String {
    let lower = query.to_ascii_lowercase();
    let query_tokens: HashSet<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '+')
        .filter(|t| t.len() >= 2)
        .collect();

    let mut scored: Vec<(usize, usize, &CapabilityCard)> = CATALOG
        .iter()
        .enumerate()
        .map(|(idx, card)| {
            let mut score = usize::from(card.always_compact);
            for kw in card.keywords {
                if kw.contains(' ') {
                    if lower.contains(kw) {
                        score += 4;
                    }
                } else if query_tokens.contains(kw) {
                    score += 3;
                } else if lower.contains(kw) && kw.len() >= 4 {
                    score += 2;
                }
            }
            (score, idx, card)
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    // Adaptive RAG budget: short commands stay tiny (4-6 cards); multi-step gets 8; nested
    // task-inside-a-task chains get the full catalog so no subtask schema is ever dropped.
    let sep_count = [
        " and ",
        " then ",
        " aur ",
        " phir ",
        " uske baad ",
        " और ",
        " फिर ",
        ",",
        ";",
    ]
    .iter()
    .map(|sep| lower.matches(sep).count())
    .sum::<usize>();
    let is_nested = query.chars().count() > 110 || sep_count >= 3;
    let is_multistep = query.chars().count() > 60 || sep_count >= 1;
    let effective_limit = if is_nested {
        CATALOG.len()
    } else if is_multistep {
        max_cards.max(8)
    } else {
        max_cards
    };
    let limit = effective_limit.clamp(2, CATALOG.len());
    let chosen: Vec<&str> = scored
        .into_iter()
        .take(limit)
        .filter(|(score, _, card)| *score > 0 || card.always_compact)
        .map(|(_, _, card)| card.schema)
        .collect();

    let mut sections = Vec::with_capacity(5);
    sections.push(format!(
        "Relevant allowed actions (use ONLY these):\n- {}",
        chosen.join("\n- ")
    ));
    let custom_apps = crate::storage::load_workspace().custom_apps;
    if !custom_apps.is_empty() {
        let names: Vec<String> = custom_apps
            .iter()
            .take(24)
            .map(|a| {
                let alias = a.alias.trim();
                if alias.is_empty() {
                    a.name.trim().to_ascii_lowercase()
                } else {
                    format!("{} ({})", a.name.trim(), alias)
                }
            })
            .collect();
        sections.push(format!(
            "User custom apps (usable via open_app app_id): {}",
            names.join(", ")
        ));
    }

    if let Some(title) = active_window_title {
        let safe = redact_sensitive_title(title);
        if !safe.is_empty() {
            sections.push(format!("Active window: {safe}"));
        }
    }

    if mentions_windows(query) && !open_windows.is_empty() {
        let safe_wins: Vec<String> = open_windows
            .iter()
            .map(|t| redact_sensitive_title(t))
            .filter(|t| !t.is_empty())
            .take(8)
            .collect();
        if !safe_wins.is_empty() {
            sections.push(format!(
                "Open windows (redacted): {}",
                safe_wins.join(" | ")
            ));
        }
    }

    sections.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rag_retrieves_minimal_relevant_subset_and_redacts_secrets() {
        let ctx = retrieve_context("volume kam karo aur mute karo", None, &[], 4);
        assert!(ctx.contains("media_key"));
        assert!(!ctx.contains("open_settings"));
        assert!(!ctx.contains("power:"));

        let multi = retrieve_context(
            "open notepad, wait, type hello and snap left",
            Some("My Doc - secret@company.com ?token=abc123"),
            &["Visual Studio Code - gsk_ABCDEF123456".to_string()],
            5,
        );
        assert!(multi.contains("open_app"));
        assert!(multi.contains("type_text"));
        assert!(multi.contains("window_control"));
        assert!(!multi.contains("secret@company.com"));
        assert!(!multi.contains("token=abc123"));
        assert!(!multi.contains("gsk_ABCDEF123456"));
    }

    #[test]
    fn redacts_long_tokens_and_query_params() {
        assert_eq!(
            redact_sensitive_title("https://app.example.com/auth?code=99999"),
            "https://app.example.com/auth"
        );
        assert_eq!(
            redact_sensitive_title("Key sk-1234567890abcdef1234567890abcdef"),
            "Key [redacted]"
        );
        assert_eq!(redact_sensitive_title("Calculator"), "Calculator");
        assert_eq!(
            redact_sensitive_title("Call 9876543210 now"),
            "Call [redacted] now"
        );
    }

    #[test]
    fn adaptive_rag_expands_only_for_multistep_commands() {
        let short = retrieve_context("mute", None, &[], 4);
        let short_count = short.lines().filter(|l| l.starts_with("- ")).count();
        assert!(short_count <= 4, "short RAG bloated: {short}");

        let complex = retrieve_context(
            "Chrome khol ke youtube pe tauri search karo, phir volume kam karo, aur window ko left snap kar do",
            Some("Notepad"),
            &["Chrome".to_string(), "Notepad".to_string()],
            6,
        );
        assert!(complex.contains("open_app"));
        assert!(complex.contains("web_search"));
        assert!(complex.contains("media_key"));
        assert!(complex.contains("window_control"));
        assert!(complex.contains("wait_ms"));
        assert!(complex.contains("Open windows (redacted):"));

        let hindi = retrieve_context("नोटपैड खोलो और लिखो नमस्ते दुनिया", None, &[], 5);
        assert!(hindi.contains("open_app"));
        assert!(hindi.contains("type_text"));
        assert!(hindi.contains("wait_ms"));

        let nested = retrieve_context(
            "Chrome kholo, GitHub search karo, right snap karo; phir Notepad kholo, left snap karo, likho notes, copy karo; phir Bluetooth settings kholo aur volume mute karo",
            Some("Visual Studio Code"),
            &["Chrome".to_string()],
            4,
        );
        assert!(nested.contains("web_search"));
        assert!(nested.contains("send_shortcut"));
        assert!(nested.contains("open_settings"));
        assert!(nested.contains("media_key"));
    }
}
