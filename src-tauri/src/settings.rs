use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const DEFAULT_PRIMARY_MODEL: &str = "gemini-3.5-flash-lite";
pub const DEFAULT_FALLBACK_MODEL: &str = "gemini-3.1-flash-lite";
pub const DEFAULT_GROQ_MODEL: &str = "openai/gpt-oss-20b";
pub const DEFAULT_GROQ_FALLBACK_MODEL: &str = "openai/gpt-oss-120b";
pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+Space";
pub const DEFAULT_RAW_HOTKEY: &str = "Ctrl+Alt+R";
pub const DEFAULT_TOGGLE_LANG_HOTKEY: &str = "Ctrl+Alt+L";
pub const DEFAULT_CYCLE_LANG_HOTKEY: &str = "Ctrl+Alt+G";
pub const DEFAULT_MODE_DICTATE_HOTKEY: &str = "Ctrl+Shift+1";
pub const DEFAULT_MODE_ACTION_HOTKEY: &str = "Ctrl+Shift+2";
pub const DEFAULT_MODE_CONTROL_HOTKEY: &str = "Ctrl+Shift+3";
pub const DEFAULT_MODE_RESEARCH_HOTKEY: &str = "Ctrl+Shift+4";

pub const ALLOWED_GEMINI_MODELS: &[&str] = &[
    DEFAULT_PRIMARY_MODEL,
    DEFAULT_FALLBACK_MODEL,
    "gemini-3.8-flash",
    "gemini-3.6-flash",
];

pub const ALLOWED_GROQ_MODELS: &[&str] = &[DEFAULT_GROQ_MODEL, DEFAULT_GROQ_FALLBACK_MODEL];
pub const GROQ_SPEECH_MODELS: &[&str] = &["whisper-large-v3-turbo", "whisper-large-v3"];

pub const ALLOWED_HOTKEYS: &[&str] = &[
    DEFAULT_HOTKEY,
    "Ctrl+Shift+Space",
    "Ctrl+Alt+D",
    "Alt+D",
    "Ctrl+Alt+R",
    "Ctrl+Alt+L",
    "Ctrl+Alt+G",
    "Ctrl+Shift+R",
    "Ctrl+Shift+L",
    "Ctrl+Shift+E",
    "Ctrl+Shift+1",
    "Ctrl+Shift+2",
    "Ctrl+Shift+3",
    "Ctrl+Shift+4",
    "Ctrl+Shift+-",
    "F8",
    "F9",
    "F10",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
                "Regardless of which language or mix of languages the speaker uses (Hindi, English, or any other language), ALWAYS convert and fit the final output naturally into Hinglish written strictly in Roman (Latin) script for Hindi words and standard English spelling for English/technical terms. Never output Devanagari script."
            }
            Self::HinglishDevanagari => {
                "Regardless of which language or mix of languages the speaker uses (Hindi, English, or any other language), ALWAYS convert and fit the final output naturally into Hinglish using Devanagari script for Hindi words and standard Latin English script for English/technical words."
            }
            Self::English => {
                "Regardless of which language or mix of languages the speaker uses (even if spoken entirely in Hindi, Hinglish, or any other language), ALWAYS translate and convert the entire output into crisp, natural, fluent English. Preserve only proper nouns, code identifiers, paths, and URLs verbatim."
            }
            Self::Hindi => {
                "Use everyday spoken Hindi in Devanagari. Keep English words in Latin script where spoken, including meeting, build, mode, side panel and website. Translate English sentences conversationally. Never impose formal, literary or Sanskritized Hindi. Example: Kal meeting kab hai? → कल meeting कब है?"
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

    pub fn toast_label(&self) -> &'static str {
        match self {
            Self::HinglishRoman => "Hinglish",
            Self::HinglishDevanagari => "ह-En",
            Self::English => "English",
            Self::Hindi => "हिन्दी",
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VoiceMode {
    Action,
    ComputerUse,
    Research,
    #[default]
    #[serde(other)]
    Dictate,
}

impl VoiceMode {
    pub fn toast_label(self) -> &'static str {
        match self {
            Self::Dictate => "Dictate",
            Self::Action => "AI Action",
            Self::ComputerUse => "Control",
            Self::Research => "Quick Notes",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TransitionStyle {
    Off,
    SeaGlassSwell,
    EdgeMorph,
    Subtle,
    #[default]
    #[serde(other)]
    NibFlow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionTemplate {
    pub name: String,
    pub instruction: String,
}

fn starter_templates() -> Vec<ActionTemplate> {
    [
        (
            "Email",
            "Turn my points into a short email with a subject, greeting and sign-off.",
        ),
        (
            "Quick reply",
            "Write a friendly reply in one or two sentences using my points.",
        ),
        (
            "Checklist",
            "Turn my notes into a checklist with one task per line. Keep any dates I mention.",
        ),
    ]
    .into_iter()
    .map(|(name, instruction)| ActionTemplate {
        name: name.into(),
        instruction: instruction.into(),
    })
    .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub writer: Option<crate::models::Writer>,
    pub transition_style: TransitionStyle,
    pub language_mode: LanguageMode,
    pub primary_model: String,
    pub fallback_model: String,
    pub groq_enabled: bool,
    pub groq_model: String,
    pub groq_fallback_model: String,
    /// Optional user-specified audio model ID if their provider enables direct Groq STT.
    pub groq_stt_model: String,
    pub active_mode: VoiceMode,
    pub hotkey: String,
    #[serde(default)]
    pub recording_shortcut_updated: bool,
    pub raw_hotkey: String,
    pub toggle_lang_hotkey: String,
    pub cycle_lang_hotkey: String,
    pub mode_dictate_hotkey: String,
    pub mode_action_hotkey: String,
    pub mode_control_hotkey: String,
    pub mode_research_hotkey: String,
    pub dictionary: Vec<String>,
    pub action_templates: Vec<ActionTemplate>,
    pub active_action_template: String,
    pub preferred_coding_lang: String,
    pub auto_paste: bool,
    pub overlay_enabled: bool,
    pub pet_size: u8,
    pub handle_style: HandleStyle,
    pub handle_edge: HandleEdge,
    pub auto_hide_fullscreen: bool,
    pub notes_enhance: bool,
    pub overlay_x: Option<i32>,
    pub overlay_y: Option<i32>,
    pub onboarding_completed: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            writer: None,
            transition_style: TransitionStyle::default(),
            language_mode: LanguageMode::HinglishRoman,
            primary_model: DEFAULT_PRIMARY_MODEL.to_string(),
            fallback_model: DEFAULT_FALLBACK_MODEL.to_string(),
            groq_enabled: true,
            groq_model: DEFAULT_GROQ_MODEL.to_string(),
            groq_fallback_model: DEFAULT_GROQ_FALLBACK_MODEL.to_string(),
            groq_stt_model: String::new(),
            active_mode: VoiceMode::Dictate,
            hotkey: DEFAULT_HOTKEY.to_string(),
            recording_shortcut_updated: true,
            raw_hotkey: DEFAULT_RAW_HOTKEY.to_string(),
            toggle_lang_hotkey: DEFAULT_TOGGLE_LANG_HOTKEY.to_string(),
            cycle_lang_hotkey: DEFAULT_CYCLE_LANG_HOTKEY.to_string(),
            mode_dictate_hotkey: DEFAULT_MODE_DICTATE_HOTKEY.to_string(),
            mode_action_hotkey: DEFAULT_MODE_ACTION_HOTKEY.to_string(),
            mode_control_hotkey: DEFAULT_MODE_CONTROL_HOTKEY.to_string(),
            mode_research_hotkey: DEFAULT_MODE_RESEARCH_HOTKEY.to_string(),
            dictionary: Vec::new(),
            action_templates: starter_templates(),
            active_action_template: String::new(),
            preferred_coding_lang: String::new(),
            auto_paste: true,
            overlay_enabled: true,
            pet_size: 76,
            handle_style: HandleStyle::Bump,
            handle_edge: HandleEdge::Top,
            auto_hide_fullscreen: true,
            notes_enhance: false,
            overlay_x: None,
            overlay_y: None,
            onboarding_completed: false,
        }
    }
}

impl AppSettings {
    pub fn template_instruction(&self) -> Option<&str> {
        self.action_templates
            .iter()
            .find(|t| t.name == self.active_action_template)
            .map(|t| t.instruction.as_str())
    }

    pub fn sanitize(mut self) -> Self {
        if self.pet_size != 0 {
            self.pet_size = self.pet_size.clamp(56, 104);
        }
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
        self.groq_stt_model = self.groq_stt_model.trim().to_string();
        if !GROQ_SPEECH_MODELS.contains(&self.groq_stt_model.as_str()) {
            self.groq_stt_model.clear();
        }
        if self.primary_model == self.fallback_model {
            self.fallback_model = if self.primary_model == DEFAULT_PRIMARY_MODEL {
                DEFAULT_FALLBACK_MODEL
            } else {
                DEFAULT_PRIMARY_MODEL
            }
            .to_string();
        }
        if self.groq_model == self.groq_fallback_model {
            self.groq_fallback_model = if self.groq_model == DEFAULT_GROQ_MODEL {
                DEFAULT_GROQ_FALLBACK_MODEL
            } else {
                DEFAULT_GROQ_MODEL
            }
            .to_string();
        }
        if !ALLOWED_HOTKEYS.contains(&self.hotkey.as_str()) {
            self.hotkey = DEFAULT_HOTKEY.to_string();
        }
        let mut used = vec![self.hotkey.clone()];
        for slot in [
            &mut self.raw_hotkey,
            &mut self.toggle_lang_hotkey,
            &mut self.cycle_lang_hotkey,
            &mut self.mode_dictate_hotkey,
            &mut self.mode_action_hotkey,
            &mut self.mode_control_hotkey,
            &mut self.mode_research_hotkey,
        ] {
            let trimmed = slot.trim();
            if trimmed.is_empty()
                || !ALLOWED_HOTKEYS.contains(&trimmed)
                || used.iter().any(|existing| existing == trimmed)
            {
                slot.clear();
            } else {
                *slot = trimmed.to_string();
                used.push(slot.clone());
            }
        }
        let mut names = std::collections::HashSet::new();
        self.action_templates.retain_mut(|template| {
            template.name = template.name.trim().chars().take(48).collect();
            template.instruction = template.instruction.trim().chars().take(2000).collect();
            !template.name.is_empty()
                && !template.instruction.is_empty()
                && names.insert(template.name.to_lowercase())
        });
        if self.template_instruction().is_none() {
            self.active_action_template.clear();
        }
        self.preferred_coding_lang = self.preferred_coding_lang.trim().chars().take(48).collect();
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

fn upgrade_shortcut(mut saved: AppSettings) -> AppSettings {
    if !saved.recording_shortcut_updated {
        let taken = [
            &saved.raw_hotkey,
            &saved.toggle_lang_hotkey,
            &saved.cycle_lang_hotkey,
            &saved.mode_dictate_hotkey,
            &saved.mode_action_hotkey,
            &saved.mode_control_hotkey,
            &saved.mode_research_hotkey,
        ]
        .iter()
        .any(|key| key.trim() == DEFAULT_HOTKEY);
        if saved.hotkey == "Ctrl+Shift+Space" && !taken {
            saved.hotkey = DEFAULT_HOTKEY.into();
        }
        saved.recording_shortcut_updated = true;
    }
    saved.sanitize()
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
        Ok(parsed) => upgrade_shortcut(parsed),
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
    fn recording_shortcut_migration_is_idempotent_and_respects_custom_keys() {
        let from_json = |raw| upgrade_shortcut(serde_json::from_str(raw).unwrap());
        let fresh = AppSettings::default();
        assert_eq!(fresh.hotkey, "Ctrl+Alt+Space");
        assert_eq!(
            from_json(r#"{"hotkey":"Ctrl+Shift+Space"}"#).hotkey,
            fresh.hotkey
        );
        assert_eq!(from_json(r#"{"hotkey":"F9"}"#).hotkey, "F9");
        let custom = from_json(r#"{"hotkey":"Ctrl+Shift+Space","rawHotkey":"Ctrl+Alt+Space"}"#);
        assert_eq!(custom.hotkey, "Ctrl+Shift+Space");
        assert_eq!(custom.raw_hotkey, DEFAULT_HOTKEY);
        let restored = AppSettings {
            hotkey: "Ctrl+Shift+Space".into(),
            ..fresh
        };
        assert_eq!(
            from_json(&serde_json::to_string(&restored).unwrap()).hotkey,
            restored.hotkey
        );
    }

    #[test]
    fn missing_or_unknown_transition_preserves_existing_preferences() {
        for raw in [
            r#"{"hotkey":"F8"}"#,
            r#"{"hotkey":"F8","transitionStyle":"future_style"}"#,
        ] {
            let settings = serde_json::from_str::<AppSettings>(raw).unwrap().sanitize();
            assert_eq!(settings.transition_style, TransitionStyle::NibFlow);
            assert_eq!(settings.hotkey, "F8");
        }
    }

    #[test]
    fn transition_styles_round_trip_through_settings() {
        for (style, value) in [
            (TransitionStyle::Off, "off"),
            (TransitionStyle::NibFlow, "nib_flow"),
            (TransitionStyle::SeaGlassSwell, "sea_glass_swell"),
            (TransitionStyle::EdgeMorph, "edge_morph"),
            (TransitionStyle::Subtle, "subtle"),
        ] {
            let settings = AppSettings {
                transition_style: style,
                ..AppSettings::default()
            };
            let json = serde_json::to_value(settings).unwrap();
            assert_eq!(json["transitionStyle"], value);
            let saved = serde_json::from_value::<AppSettings>(json).unwrap();
            assert_eq!(saved.sanitize().transition_style, style);
        }
    }

    #[test]
    fn model_choices_are_distinct_and_match_their_task() {
        let settings = AppSettings {
            primary_model: "gemini-4-argon".into(),
            fallback_model: DEFAULT_PRIMARY_MODEL.into(),
            groq_model: DEFAULT_GROQ_FALLBACK_MODEL.into(),
            groq_fallback_model: "openai/gpt-oss-safeguard-20b".into(),
            groq_stt_model: DEFAULT_GROQ_MODEL.into(),
            ..AppSettings::default()
        }
        .sanitize();
        assert_eq!(settings.primary_model, DEFAULT_PRIMARY_MODEL);
        assert_eq!(settings.fallback_model, DEFAULT_FALLBACK_MODEL);
        assert_eq!(settings.groq_fallback_model, DEFAULT_GROQ_MODEL);
        assert!(settings.groq_stt_model.is_empty());
        for model in GROQ_SPEECH_MODELS {
            let cfg = AppSettings {
                groq_stt_model: model.to_string(),
                ..AppSettings::default()
            };
            assert_eq!(cfg.sanitize().groq_stt_model, *model);
        }
    }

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

    #[test]
    fn templates_migrate_persist_and_clear_selection() {
        let mut cfg: AppSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(cfg.template_instruction(), None);
        assert!(!cfg.action_templates.is_empty());
        cfg.action_templates.push(ActionTemplate {
            name: "Short".into(),
            instruction: "  One line  ".into(),
        });
        cfg.active_action_template = "Short".into();
        let mut saved = serde_json::from_value::<AppSettings>(serde_json::to_value(cfg).unwrap())
            .unwrap()
            .sanitize();
        assert_eq!(saved.template_instruction(), Some("One line"));
        saved.action_templates.clear();
        let saved = saved.sanitize();
        assert_eq!(saved.active_action_template, "");
        assert!(saved.action_templates.is_empty());
    }

    #[test]
    fn sanitize_dedupes_optional_hotkeys() {
        let dirty = AppSettings {
            hotkey: "F8".to_string(),
            raw_hotkey: "F8".to_string(),
            toggle_lang_hotkey: "Ctrl+Alt+L".to_string(),
            cycle_lang_hotkey: "Ctrl+Alt+L".to_string(),
            ..AppSettings::default()
        };
        let clean = dirty.sanitize();
        assert_eq!(clean.hotkey, "F8");
        assert!(clean.raw_hotkey.is_empty());
        assert_eq!(clean.toggle_lang_hotkey, "Ctrl+Alt+L");
        assert!(clean.cycle_lang_hotkey.is_empty());
    }
}
