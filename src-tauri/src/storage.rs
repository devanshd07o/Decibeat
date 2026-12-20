//! Persisted local workspace data stored atomically at %AppData%\Decibeat\workspace.json:
//! - Dictation history (soft-delete / recover supported, capped at 500 entries)
//! - Voice snippets (deterministic trigger phrase -> expansion before paste)
//! - App context style profiles (automatic tone/format matching by active window title)
//! - Real derived usage stats (zero fabricated metrics)

use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const MAX_HISTORY_ITEMS: usize = 500;
const MAX_SNIPPETS: usize = 100;
const MAX_STYLES: usize = 24;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: u64,
    pub timestamp_ms: u64,
    pub duration_ms: u64,
    pub latency_ms: u64,
    pub model_used: String,
    pub language_label: String,
    pub target_app: String,
    #[serde(default)]
    pub style_name: String,
    pub raw_text: String,
    pub refined_text: String,
    pub pasted: bool,
    #[serde(default)]
    pub dismissed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetRule {
    pub id: u64,
    pub trigger: String,
    pub expansion: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStyleProfile {
    pub id: u64,
    pub name: String,
    /// Comma-separated case-insensitive substrings matched against foreground window title.
    pub app_keywords: String,
    pub instruction: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageStats {
    pub total_words: u64,
    pub total_sessions: u64,
    pub avg_latency_ms: u64,
    pub estimated_minutes_saved: u64,
    pub streak_days: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkspaceData {
    pub pets: crate::pets::Progress,
    pub next_id: u64,
    pub history: VecDeque<HistoryEntry>,
    pub snippets: Vec<SnippetRule>,
    pub styles: Vec<AppStyleProfile>,
}

impl Default for WorkspaceData {
    fn default() -> Self {
        Self {
            pets: Default::default(),
            next_id: 10,
            history: VecDeque::with_capacity(64),
            snippets: Vec::new(),
            styles: default_styles(),
        }
    }
}

pub fn default_styles() -> Vec<AppStyleProfile> {
    vec![
        AppStyleProfile {
            id: 1,
            name: "Messaging".to_string(),
            app_keywords: "whatsapp, telegram, slack, discord, teams, messages".to_string(),
            instruction: "Keep tone natural, concise, and conversational. Avoid stiff formal greetings or sign-offs.".to_string(),
            enabled: true,
        },
        AppStyleProfile {
            id: 2,
            name: "Email & Docs".to_string(),
            app_keywords: "gmail, outlook, mail, word, notion, docs, google docs".to_string(),
            instruction: "Format with clean sentences, clear paragraphs, polite professional tone, and proper capitalization.".to_string(),
            enabled: true,
        },
        AppStyleProfile {
            id: 3,
            name: "Code & Terminal".to_string(),
            app_keywords: "visual studio code, cursor, powershell, terminal, cmd, intellij, clion, pycharm, webstorm".to_string(),
            instruction: "Keep phrasing crisp and technical. Preserve API names, flags, code identifiers, paths, and symbols verbatim.".to_string(),
            enabled: true,
        },
    ]
}

fn workspace_file_path() -> Result<PathBuf, String> {
    let base = dirs::config_dir().ok_or_else(|| {
        "Unable to resolve OS config directory for Decibeat workspace".to_string()
    })?;
    Ok(base.join("Decibeat").join("workspace.json"))
}

pub fn load_workspace() -> WorkspaceData {
    let Ok(path) = workspace_file_path() else {
        return WorkspaceData::default();
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return WorkspaceData::default();
    };
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    match serde_json::from_str::<WorkspaceData>(clean) {
        Ok(mut data) => {
            if data.styles.is_empty() {
                data.styles = default_styles();
            }
            if data.history.len() > MAX_HISTORY_ITEMS {
                data.history.truncate(MAX_HISTORY_ITEMS);
            }
            data.snippets.truncate(MAX_SNIPPETS);
            data.styles.truncate(MAX_STYLES);
            let max_seen_id = data
                .history
                .iter()
                .map(|h| h.id)
                .chain(data.snippets.iter().map(|s| s.id))
                .chain(data.styles.iter().map(|st| st.id))
                .max()
                .unwrap_or(0);
            if data.next_id <= max_seen_id {
                data.next_id = max_seen_id + 1;
            }
            data
        }
        Err(err) => {
            eprintln!(
                "[decibeat] Corrupt workspace file ignored ({}): {err}",
                path.display()
            );
            WorkspaceData::default()
        }
    }
}

pub fn save_workspace(data: &WorkspaceData) -> Result<(), String> {
    let path = workspace_file_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Failed to create workspace directory: {err}"))?;
    }
    let json = serde_json::to_string_pretty(data)
        .map_err(|err| format!("Failed to serialize workspace: {err}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|err| format!("Failed to write temp workspace: {err}"))?;
    fs::rename(&tmp, &path).map_err(|err| format!("Failed to finalize workspace file: {err}"))?;
    Ok(())
}

/// Applies deterministic voice snippet replacements before pasting.
/// Exact case-insensitive match replaces the entire output; otherwise whole-phrase replacements run.
pub fn apply_snippets(text: &str, snippets: &[SnippetRule]) -> String {
    let mut out = text.to_string();
    let trimmed_lower = out.trim().to_ascii_lowercase();
    for rule in snippets {
        let trig = rule.trigger.trim();
        if trig.is_empty() || rule.expansion.is_empty() {
            continue;
        }
        let trig_lower = trig.to_ascii_lowercase();
        let trimmed_clean = trimmed_lower.trim_end_matches(['.', '!', '?', ',']);
        if trimmed_clean == trig_lower {
            return rule.expansion.clone();
        }
        // Safe case-insensitive literal substring replace preserving non-ASCII UTF-8 safely
        if let Some(pos) = out.to_ascii_lowercase().find(&trig_lower) {
            if out.is_char_boundary(pos) && out.is_char_boundary(pos + trig.len()) {
                out.replace_range(pos..pos + trig.len(), &rule.expansion);
            }
        }
    }
    out
}

/// Matches the active foreground window title against enabled style profiles.
pub fn match_style_for_window<'a>(
    window_title: &str,
    styles: &'a [AppStyleProfile],
) -> Option<&'a AppStyleProfile> {
    if window_title.trim().is_empty() {
        return None;
    }
    let lower_title = window_title.to_ascii_lowercase();
    for profile in styles {
        if !profile.enabled {
            continue;
        }
        let matched = profile
            .app_keywords
            .split(',')
            .map(|k| k.trim().to_ascii_lowercase())
            .filter(|k| !k.is_empty())
            .any(|k| lower_title.contains(&k));
        if matched {
            return Some(profile);
        }
    }
    None
}

pub fn compute_stats(history: &VecDeque<HistoryEntry>) -> UsageStats {
    let active: Vec<&HistoryEntry> = history.iter().filter(|h| !h.dismissed).collect();
    let total_sessions = active.len() as u64;
    let total_words: u64 = active
        .iter()
        .map(|h| h.refined_text.split_whitespace().count() as u64)
        .sum();
    let avg_latency_ms = active
        .iter()
        .map(|h| h.latency_ms)
        .sum::<u64>()
        .checked_div(total_sessions)
        .unwrap_or(0);
    // Conservative typing baseline (40 WPM) vs speaking
    let estimated_minutes_saved = total_words / 40;

    // Distinct active UTC/local-approx days streak ending today or yesterday
    let day_index = |ts_ms: u64| -> u64 {
        // IST offset +05:30 keeps day streaks intuitive for Indian users
        (ts_ms + 19_800_000) / 86_400_000
    };
    let active_days: HashSet<u64> = active.iter().map(|h| day_index(h.timestamp_ms)).collect();
    let today_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(0))
        .unwrap_or(0);
    let today = day_index(today_ms);

    let mut streak = 0u64;
    let mut cursor = if active_days.contains(&today) {
        Some(today)
    } else if today > 0 && active_days.contains(&(today - 1)) {
        Some(today - 1)
    } else {
        None
    };
    while let Some(d) = cursor {
        if active_days.contains(&d) {
            streak += 1;
            cursor = d.checked_sub(1);
        } else {
            break;
        }
    }

    UsageStats {
        total_words,
        total_sessions,
        avg_latency_ms,
        estimated_minutes_saved,
        streak_days: streak,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_exact_and_inline_snippets() {
        let rules = vec![SnippetRule {
            id: 1,
            trigger: "mera email".to_string(),
            expansion: "dev@decibeat.app".to_string(),
        }];
        assert_eq!(apply_snippets("Mera email.", &rules), "dev@decibeat.app");
        assert_eq!(
            apply_snippets("Send it to mera email please", &rules),
            "Send it to dev@decibeat.app please"
        );
    }

    #[test]
    fn matches_app_style_profile_case_insensitively() {
        let styles = default_styles();
        assert_eq!(
            match_style_for_window("WhatsApp - Rohan", &styles).map(|s| s.name.as_str()),
            Some("Messaging")
        );
        assert_eq!(
            match_style_for_window("lib.rs - Visual Studio Code", &styles).map(|s| s.name.as_str()),
            Some("Code & Terminal")
        );
        assert_eq!(
            match_style_for_window("Random App", &styles).map(|s| s.name.as_str()),
            None
        );
    }

    #[test]
    fn computes_real_usage_stats_ignoring_dismissed() {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let mut h = VecDeque::new();
        h.push_back(HistoryEntry {
            id: 1,
            timestamp_ms: now_ms,
            duration_ms: 4000,
            latency_ms: 1000,
            model_used: "m".to_string(),
            language_label: "Hi-En".to_string(),
            target_app: "App".to_string(),
            style_name: String::new(),
            raw_text: "one two three four".to_string(),
            refined_text: "one two three four".to_string(),
            pasted: true,
            dismissed: false,
        });
        h.push_back(HistoryEntry {
            id: 2,
            timestamp_ms: now_ms,
            duration_ms: 2000,
            latency_ms: 9999,
            model_used: "m".to_string(),
            language_label: "EN".to_string(),
            target_app: "App".to_string(),
            style_name: String::new(),
            raw_text: "ignored".to_string(),
            refined_text: "ignored dismissed text".to_string(),
            pasted: false,
            dismissed: true,
        });
        let s = compute_stats(&h);
        assert_eq!(s.total_sessions, 1);
        assert_eq!(s.total_words, 4);
        assert_eq!(s.avg_latency_ms, 1000);
        assert_eq!(s.streak_days, 1);
    }
}
