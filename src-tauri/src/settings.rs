use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const DEFAULT_PRIMARY_MODEL: &str = "gemini-3.5-flash-lite";
pub const DEFAULT_FALLBACK_MODEL: &str = "gemini-3.1-flash-lite";
pub const DEFAULT_GROQ_MODEL: &str = "openai/gpt-oss-20b";
pub const DEFAULT_GROQ_FALLBACK_MODEL: &str = "openai/gpt-oss-120b";
pub const DEFAULT_HOTKEY: &str = "Ctrl+Shift+Space";

pub const ALLOWED_GEMINI_MODELS: &[&str] = &[
    "gemini-3.5-flash-lite",
    "gemini-3.1-flash-lite",
    "gemini-3.8-flash",
    "gemini-3.6-flash",
    "gemini-4-argon",
];

/// Strictly matches C:\Users\devan\.gemini\ai_models_registry.json Groq entries.
pub const ALLOWED_GROQ_MODELS: &[&str] = &[
    "openai/gpt-oss-20b",
    "openai/gpt-oss-120b",
    "openai/gpt-oss-safeguard-20b",
];

pub const ALLOWED_HOTKEYS: &[&str] = &[
    "Ctrl+Shift+Space",
    "Ctrl+Alt+Space",
    "Ctrl+Alt+D",
    "Alt+D",
    "F8",
    "F9",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanguageMode {
    HinglishRoman,
    HinglishDevanagari,
    English,
    Hindi,
}

impl LanguageMode {
    pub fn as_instruction(&self) -> &'static str {
        match self {
            Self::HinglishRoman => {
                "Output natural Hinglish written strictly in Roman (Latin) script for Hindi words and standard English spelling for English words."
            }
            Self::HinglishDevanagari => {
                "Output natural Hinglish using Devanagari script for Hindi words and standard Latin English script for English technical/common words."
            }
            Self::English => {
                "Output crisp, natural English. If the speaker briefly uses a Hindi phrase, translate smoothly unless it is a proper noun or common Indian term."
            }
            Self::Hindi => {
                "Output clear, natural Hindi in Devanagari script, preserving English technical terms and proper nouns where natural."
            }
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            Self::HinglishRoman => "Hi-En",
            Self::HinglishDevanagari => "ह-En",
            Self::English => "EN",
            Self::Hindi => "हिं",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HandleStyle {
    #[default]
    Bump,
    Capsule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HandleEdge {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub language_mode: LanguageMode,
    pub primary_model: String,
    pub fallback_model: String,
    pub groq_enabled: bool,
    pub groq_model: String,
    pub groq_fallback_model: String,
    /// Optional user-specified audio model ID if their provider enables direct Groq STT.
    pub groq_stt_model: String,
    pub hotkey: String,
    pub dictionary: Vec<String>,
    pub auto_paste: bool,
    pub overlay_enabled: bool,
    pub handle_style: HandleStyle,
    pub handle_edge: HandleEdge,
    pub auto_hide_fullscreen: bool,
    pub overlay_x: Option<i32>,
    pub overlay_y: Option<i32>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language_mode: LanguageMode::HinglishRoman,
            primary_model: DEFAULT_PRIMARY_MODEL.to_string(),
            fallback_model: DEFAULT_FALLBACK_MODEL.to_string(),
            groq_enabled: true,
            groq_model: DEFAULT_GROQ_MODEL.to_string(),
            groq_fallback_model: DEFAULT_GROQ_FALLBACK_MODEL.to_string(),
            groq_stt_model: String::new(),
            hotkey: DEFAULT_HOTKEY.to_string(),
            dictionary: Vec::new(),
            auto_paste: true,
            overlay_enabled: true,
            handle_style: HandleStyle::Bump,
            handle_edge: HandleEdge::Top,
            auto_hide_fullscreen: true,
            overlay_x: None,
            overlay_y: None,
        }
    }
}

impl AppSettings {
    pub fn sanitize(mut self) -> Self {
        if !ALLOWED_GEMINI_MODELS.contains(&self.primary_model.as_str()) {
            self.primary_model = DEFAULT_PRIMARY_MODEL.to_string();
        }
        if !ALLOWED_GEMINI_MODELS.contains(&self.fallback_model.as_str()) {
            self.fallback_model = DEFAULT_FALLBACK_MODEL.to_string();
        }
        if !ALLOWED_GROQ_MODELS.contains(&self.groq_model.as_str()) {
            self.groq_model = DEFAULT_GROQ_MODEL.to_string();
        }
        if !ALLOWED_GROQ_MODELS.contains(&self.groq_fallback_model.as_str()) {
            self.groq_fallback_model = DEFAULT_GROQ_FALLBACK_MODEL.to_string();
        }
        self.groq_stt_model = self.groq_stt_model.trim().chars().take(80).collect();
        if !ALLOWED_HOTKEYS.contains(&self.hotkey.as_str()) {
            self.hotkey = DEFAULT_HOTKEY.to_string();
        }
        self.dictionary = self
            .dictionary
            .into_iter()
            .map(|w| w.trim().to_string())
            .filter(|w| !w.is_empty() && w.len() <= 64)
            .take(200)
            .collect();
        self
    }
}

fn settings_file_path() -> Result<PathBuf, String> {
    let base = dirs::config_dir()
        .ok_or_else(|| "Unable to resolve OS config directory for Decibeat settings".to_string())?;
    Ok(base.join("Decibeat").join("settings.json"))
}

pub fn load_settings() -> AppSettings {
    let Ok(path) = settings_file_path() else {
        return AppSettings::default();
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    let clean_raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    match serde_json::from_str::<AppSettings>(clean_raw) {
        Ok(parsed) => parsed.sanitize(),
        Err(err) => {
            eprintln!(
                "[decibeat] Corrupt settings file ignored ({}): {err}",
                path.display()
            );
            AppSettings::default()
        }
    }
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let path = settings_file_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Failed to create settings directory: {err}"))?;
    }
    let clean = settings.clone().sanitize();
    let json = serde_json::to_string_pretty(&clean)
        .map_err(|err| format!("Failed to serialize settings: {err}"))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json).map_err(|err| format!("Failed to write temp settings: {err}"))?;
    fs::rename(&tmp_path, &path)
        .map_err(|err| format!("Failed to finalize settings file: {err}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_rejects_unknown_models_and_hotkeys() {
        let dirty = AppSettings {
            primary_model: "legacy-invalid-model".to_string(),
            fallback_model: "another-bad-model".to_string(),
            groq_model: "bad-groq".to_string(),
            groq_fallback_model: "bad-groq-2".to_string(),
            hotkey: "BadKey+X".to_string(),
            dictionary: vec![
                "  Decibeat ".to_string(),
                "".to_string(),
                "Hinglish".to_string(),
            ],
            ..AppSettings::default()
        };
        let clean = dirty.sanitize();
        assert_eq!(clean.primary_model, DEFAULT_PRIMARY_MODEL);
        assert_eq!(clean.fallback_model, DEFAULT_FALLBACK_MODEL);
        assert_eq!(clean.groq_model, DEFAULT_GROQ_MODEL);
        assert_eq!(clean.groq_fallback_model, DEFAULT_GROQ_FALLBACK_MODEL);
        assert_eq!(clean.hotkey, DEFAULT_HOTKEY);
        assert_eq!(clean.dictionary, vec!["Decibeat", "Hinglish"]);
    }
}
