//! Central dictation lifecycle & workspace coordinator shared by IPC, hotkey, tray, and Beat Orb.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::audio::{AudioMeter, RecordingSession};
use crate::overlay::{self, OverlayMode};
use crate::providers;
use crate::settings::{self, AppSettings, VoiceMode};
use crate::storage::{
    self, AppStyleProfile, HistoryEntry, PersonalProfile, SnippetRule, UsageStats, WorkspaceData,
    MAX_HISTORY_ITEMS,
};
use crate::vault;
use crate::win32_ops::{self, TargetWindow};

pub const EVENT_STATUS: &str = "decibeat://status";
pub const EVENT_WORKSPACE: &str = "decibeat://workspace";
pub const EVENT_SETTINGS: &str = "decibeat://settings";
pub const EVENT_CAPABILITIES: &str = "decibeat://capabilities";
pub const EVENT_CONTROL_PENDING: &str = "decibeat://control-pending";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub configured_provider_count: usize,
    pub has_llm: bool,
    pub has_speech: bool,
    pub action_mode_ready: bool,
    pub computer_use_ready: bool,
    pub note_ai_ready: bool,
}

fn provider_configured(status: &vault::VaultStatus, provider: crate::models::Provider) -> bool {
    status.get(&provider).is_some_and(|k| k.configured)
}

pub fn capabilities_for(cfg: &AppSettings) -> Capabilities {
    use crate::models::Provider::{Gemini, Groq};
    let vs = vault::status();
    let configured_provider_count = crate::models::ALL
        .into_iter()
        .filter(|p| provider_configured(&vs, *p))
        .count();
    let has_gemini = provider_configured(&vs, Gemini);
    let has_groq_active = cfg.groq_enabled && provider_configured(&vs, Groq);
    let has_groq_stt = has_groq_active && !cfg.groq_stt_model.trim().is_empty();
    let writer_ready = cfg
        .writer
        .as_ref()
        .is_some_and(|w| provider_configured(&vs, w.provider));
    let writer_audio = cfg
        .writer
        .as_ref()
        .is_some_and(|w| w.use_provider_audio && provider_configured(&vs, w.provider));
    let has_llm = has_gemini || has_groq_active || writer_ready;
    let has_speech = has_gemini || has_groq_stt || writer_audio;
    let action_mode_ready = has_llm && has_speech;
    let computer_use_ready = has_llm && has_speech;
    Capabilities {
        configured_provider_count,
        has_llm,
        has_speech,
        action_mode_ready,
        computer_use_ready,
        note_ai_ready: false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationPhase {
    Idle,
    Recording,
    Refining,
    Error,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationStatus {
    pub phase: DictationPhase,
    pub last_error: Option<String>,
    pub target_window_title: Option<String>,
    pub active_style_name: Option<String>,
    pub recording_elapsed_ms: u64,
    pub audio_level: f32,
    pub can_retry_last: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSnapshot {
    pub pets: crate::pets::Progress,
    pub history: Vec<HistoryEntry>,
    pub snippets: Vec<SnippetRule>,
    pub styles: Vec<AppStyleProfile>,
    pub profile: PersonalProfile,
    pub daily_words: std::collections::BTreeMap<i32, u64>,
    pub stats: UsageStats,
}

struct ActiveSession {
    recording: RecordingSession,
    target_window: Option<TargetWindow>,
    matched_style_name: Option<String>,
    matched_style_instruction: Option<String>,
    started_at: Instant,
    raw_only: bool,
    mode: VoiceMode,
}

/// Keeps only the most recent failed dictation WAV in memory for 1-click retry.
/// Never written to disk; automatically cleared on success, new recording, discard, or exit.
struct FailedAudio {
    wav_bytes: Vec<u8>,
    duration_ms: u64,
    target_window: Option<TargetWindow>,
    style_name: String,
    style_instruction: Option<String>,
    raw_only: bool,
    mode: VoiceMode,
}

pub struct AppState {
    started_at: Instant,
    quit_requested: AtomicBool,
    pub meter: AudioMeter,
    pub http_client: reqwest::Client,
    settings: Mutex<AppSettings>,
    workspace: Mutex<WorkspaceData>,
    active: Mutex<Option<ActiveSession>>,
    last_failed_audio: Mutex<Option<FailedAudio>>,
    pending_control: Mutex<Option<crate::computer_use::PendingControlPlan>>,
    phase: Mutex<DictationPhase>,
    last_error: Mutex<Option<String>>,
}

impl AppState {
    pub fn new() -> Self {
        let mut workspace = storage::load_workspace();
        workspace.pets.import_days(&workspace.history);
        workspace.seed_ledger_if_empty();
        workspace.pets.sync();
        let mut loaded_settings = settings::load_settings();
        let init_caps = capabilities_for(&loaded_settings);
        if (loaded_settings.active_mode == VoiceMode::Action && !init_caps.action_mode_ready)
            || (loaded_settings.active_mode == VoiceMode::ComputerUse
                && !init_caps.computer_use_ready)
        {
            loaded_settings.active_mode = VoiceMode::Dictate;
        }
        Self {
            started_at: Instant::now(),
            quit_requested: AtomicBool::new(false),
            meter: AudioMeter::new(),
            http_client: providers::build_shared_client(),
            settings: Mutex::new(loaded_settings),
            workspace: Mutex::new(workspace),
            active: Mutex::new(None),
            last_failed_audio: Mutex::new(None),
            pending_control: Mutex::new(None),
            phase: Mutex::new(DictationPhase::Idle),
            last_error: Mutex::new(None),
        }
    }

    pub fn compute_capabilities(&self) -> Capabilities {
        capabilities_for(&self.get_settings())
    }

    pub fn reconcile_active_mode(&self) -> Option<AppSettings> {
        let mut cfg = self.get_settings();
        let caps = capabilities_for(&cfg);
        if (cfg.active_mode == VoiceMode::Action && !caps.action_mode_ready)
            || (cfg.active_mode == VoiceMode::ComputerUse && !caps.computer_use_ready)
        {
            cfg.active_mode = VoiceMode::Dictate;
            let _ = settings::save_settings(&cfg);
            if let Ok(mut guard) = self.settings.lock() {
                *guard = cfg.clone();
            }
            return Some(cfg);
        }
        None
    }

    pub fn uptime_ms(&self) -> u64 {
        u64::try_from(self.started_at.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    pub fn request_quit(&self) {
        self.quit_requested.store(true, Ordering::SeqCst);
    }

    pub fn is_quitting(&self) -> bool {
        self.quit_requested.load(Ordering::SeqCst)
    }

    pub fn get_settings(&self) -> AppSettings {
        self.settings.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn update_settings(&self, updated: AppSettings) -> Result<AppSettings, String> {
        if let Some(writer) = &updated.writer {
            writer.validate()?;
        }
        let mut clean = updated.sanitize();
        let caps = capabilities_for(&clean);
        if (clean.active_mode == VoiceMode::Action && !caps.action_mode_ready)
            || (clean.active_mode == VoiceMode::ComputerUse && !caps.computer_use_ready)
        {
            clean.active_mode = VoiceMode::Dictate;
        }
        settings::save_settings(&clean)?;
        if let Ok(mut guard) = self.settings.lock() {
            *guard = clean.clone();
        }
        Ok(clean)
    }

    pub fn update_overlay_position(&self, x: i32, y: i32) {
        let updated = {
            let mut guard = match self.settings.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            guard.overlay_x = Some(x);
            guard.overlay_y = Some(y);
            guard.clone()
        };
        if let Err(err) = settings::save_settings(&updated) {
            eprintln!("[decibeat] Failed to persist handle position: {err}");
        }
    }

    pub fn update_overlay_edge(&self, edge: settings::HandleEdge, x: i32, y: i32) {
        let updated = {
            let mut guard = match self.settings.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            guard.handle_edge = edge;
            guard.overlay_x = Some(x);
            guard.overlay_y = Some(y);
            guard.clone()
        };
        if let Err(err) = settings::save_settings(&updated) {
            eprintln!("[decibeat] Failed to persist handle edge: {err}");
        }
    }

    pub fn get_status(&self) -> DictationStatus {
        let phase = self
            .phase
            .lock()
            .map(|g| *g)
            .unwrap_or(DictationPhase::Idle);
        let last_error = self.last_error.lock().ok().and_then(|g| g.clone());
        let (target_window_title, active_style_name, recording_elapsed_ms) = self
            .active
            .lock()
            .ok()
            .and_then(|g| {
                g.as_ref().map(|s| {
                    let title = s
                        .target_window
                        .as_ref()
                        .map(|t| t.title.clone())
                        .filter(|t| !t.trim().is_empty());
                    let ms = u64::try_from(s.started_at.elapsed().as_millis()).unwrap_or(u64::MAX);
                    (title, s.matched_style_name.clone(), ms)
                })
            })
            .unwrap_or((None, None, 0));

        let can_retry_last = self
            .last_failed_audio
            .lock()
            .map(|g| g.is_some())
            .unwrap_or(false);

        DictationStatus {
            phase,
            last_error,
            target_window_title,
            active_style_name,
            recording_elapsed_ms,
            audio_level: self.meter.current_rms(),
            can_retry_last,
        }
    }

    pub fn workspace_snapshot(&self) -> WorkspaceSnapshot {
        match self.workspace.lock() {
            Ok(g) => WorkspaceSnapshot {
                pets: g.pets.clone(),
                stats: storage::compute_workspace_stats(&g),
                history: g.history.iter().cloned().collect(),
                snippets: g.snippets.clone(),
                styles: g.styles.clone(),
                profile: g.profile.clone(),
                daily_words: g.ledger.daily_words.clone(),
            },
            Err(_) => WorkspaceSnapshot {
                pets: Default::default(),
                history: Vec::new(),
                snippets: Vec::new(),
                styles: Vec::new(),
                profile: PersonalProfile::default(),
                daily_words: Default::default(),
                stats: UsageStats {
                    total_words: 0,
                    total_sessions: 0,
                    avg_latency_ms: 0,
                    estimated_minutes_saved: 0,
                    streak_days: 0,
                },
            },
        }
    }

    fn mutate_workspace<F>(&self, f: F) -> Result<WorkspaceSnapshot, String>
    where
        F: FnOnce(&mut WorkspaceData),
    {
        let mut guard = self
            .workspace
            .lock()
            .map_err(|_| "Workspace lock poisoned".to_string())?;
        let mut next = guard.clone();
        f(&mut next);

        storage::save_workspace(&next)?;
        next.pets.sync();
        *guard = next;
        Ok(WorkspaceSnapshot {
            pets: guard.pets.clone(),
            stats: storage::compute_workspace_stats(&guard),
            history: guard.history.iter().cloned().collect(),
            snippets: guard.snippets.clone(),
            styles: guard.styles.clone(),
            profile: guard.profile.clone(),
            daily_words: guard.ledger.daily_words.clone(),
        })
    }

    pub fn save_profile(&self, profile: PersonalProfile) -> Result<WorkspaceSnapshot, String> {
        let clean = profile.sanitize();
        self.mutate_workspace(|w| w.profile = clean)
    }

    pub fn set_history_dismissed(
        &self,
        id: u64,
        dismissed: bool,
    ) -> Result<WorkspaceSnapshot, String> {
        self.mutate_workspace(|w| {
            if let Some(entry) = w.history.iter_mut().find(|h| h.id == id) {
                entry.dismissed = dismissed;
            }
        })
    }

    pub fn pet_action(&self, choice: Option<usize>) -> Result<crate::pets::Progress, String> {
        let mut data = self.workspace.lock().map_err(|_| "Workspace busy")?;
        let previous = data.pets.clone();
        data.pets.play(choice, unix_timestamp_ms())?;
        if let Err(err) = storage::save_workspace(&data) {
            data.pets = previous;
            return Err(err);
        }
        data.pets.sync();
        overlay::refresh();
        Ok(data.pets.clone())
    }

    pub fn delete_capture(&self, id: u64) -> Result<WorkspaceSnapshot, String> {
        self.mutate_workspace(|w| w.history.retain(|entry| entry.id != id))
    }

    pub fn clear_history(&self, dismissed_only: bool) -> Result<WorkspaceSnapshot, String> {
        self.mutate_workspace(|w| {
            if dismissed_only {
                w.history.retain(|h| !h.dismissed);
            } else {
                w.history.clear();
            }
        })
    }

    pub fn add_snippet(
        &self,
        trigger: String,
        expansion: String,
    ) -> Result<WorkspaceSnapshot, String> {
        let trig = trigger.trim().to_string();
        let exp = expansion.trim().to_string();
        if trig.is_empty() || exp.is_empty() {
            return Err("Enter what you say and what to type.".to_string());
        }
        self.mutate_workspace(|w| {
            let id = w.next_id;
            w.next_id += 1;
            w.snippets.push(SnippetRule {
                id,
                trigger: trig,
                expansion: exp,
            });
        })
    }

    pub fn delete_snippet(&self, id: u64) -> Result<WorkspaceSnapshot, String> {
        self.mutate_workspace(|w| w.snippets.retain(|s| s.id != id))
    }

    pub fn upsert_style(
        &self,
        id: Option<u64>,
        name: String,
        app_keywords: String,
        instruction: String,
        enabled: bool,
    ) -> Result<WorkspaceSnapshot, String> {
        let nm = name.trim().to_string();
        let kw = app_keywords.trim().to_string();
        let ins = instruction.trim().to_string();
        if nm.is_empty() || kw.is_empty() || ins.is_empty() {
            return Err("Enter a tone name, apps and writing instructions.".to_string());
        }
        self.mutate_workspace(|w| {
            if let Some(existing_id) = id {
                if let Some(item) = w.styles.iter_mut().find(|s| s.id == existing_id) {
                    item.name = nm;
                    item.app_keywords = kw;
                    item.instruction = ins;
                    item.enabled = enabled;
                    return;
                }
            }
            let new_id = w.next_id;
            w.next_id += 1;
            w.styles.push(AppStyleProfile {
                id: new_id,
                name: nm,
                app_keywords: kw,
                instruction: ins,
                enabled,
            });
        })
    }

    pub fn delete_style(&self, id: u64) -> Result<WorkspaceSnapshot, String> {
        self.mutate_workspace(|w| w.styles.retain(|s| s.id != id))
    }

    fn set_phase(&self, phase: DictationPhase, err: Option<String>) {
        if let Ok(mut g) = self.phase.lock() {
            *g = phase;
        }
        if let Ok(mut g) = self.last_error.lock() {
            *g = err;
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) fn unix_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

pub fn emit_status(app: &AppHandle) {
    let status = app.state::<AppState>().get_status();
    let _ = app.emit(EVENT_STATUS, status);
}

pub fn emit_workspace(app: &AppHandle, snapshot: WorkspaceSnapshot) {
    let _ = app.emit(EVENT_WORKSPACE, snapshot);
}

pub fn emit_settings(app: &AppHandle, settings: AppSettings) {
    let _ = app.emit(EVENT_SETTINGS, settings);
}

pub fn emit_capabilities(app: &AppHandle) {
    let state = app.state::<AppState>();
    let caps = state.compute_capabilities();
    let cfg = state.get_settings();
    overlay::set_switcher_state(
        cfg.active_mode,
        caps.action_mode_ready,
        caps.computer_use_ready,
        cfg.language_mode,
    );
    let _ = app.emit(EVENT_CAPABILITIES, caps);
}

pub fn emit_control_pending(
    app: &AppHandle,
    pending: Option<crate::computer_use::PendingControlPlan>,
) {
    let _ = app.emit(EVENT_CONTROL_PENDING, pending);
}

pub fn set_voice_mode(app: &AppHandle, mode: VoiceMode) {
    let state = app.state::<AppState>();
    let caps = state.compute_capabilities();
    if (mode == VoiceMode::Action && !caps.action_mode_ready)
        || (mode == VoiceMode::ComputerUse && !caps.computer_use_ready)
    {
        overlay::show_toast("Connect AI");
        return;
    }
    let mut cfg = state.get_settings();
    cfg.active_mode = mode;
    match state.update_settings(cfg) {
        Ok(saved) => {
            overlay::set_switcher_state(
                saved.active_mode,
                caps.action_mode_ready,
                caps.computer_use_ready,
                saved.language_mode,
            );
            overlay::show_toast(saved.active_mode.toast_label());
            emit_settings(app, saved);
        }
        Err(err) => eprintln!("[decibeat] Failed to switch mode: {err}"),
    }
}

pub fn confirm_pending_control(app: AppHandle) {
    let maybe_plan = app
        .state::<AppState>()
        .pending_control
        .lock()
        .ok()
        .and_then(|mut g| g.take());
    emit_control_pending(&app, None);
    let Some(plan) = maybe_plan else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let res =
            tokio::task::spawn_blocking(move || crate::computer_use::run_confirmed_steps(&plan))
                .await;
        let st = app.state::<AppState>();
        match res {
            Ok(Ok(outcome)) => {
                let _ = st.mutate_workspace(|w| {
                    w.record_control_audit(
                        unix_timestamp_ms(),
                        &outcome.summary,
                        outcome.executed_steps,
                        true,
                    );
                });
                st.set_phase(DictationPhase::Idle, None);
                overlay::show_toast(&outcome.message);
                overlay::set_mode(OverlayMode::Done);
                emit_status(&app);
            }
            Ok(Err(err)) => {
                let _ = st.mutate_workspace(|w| {
                    w.record_control_audit(unix_timestamp_ms(), "Confirmed step failed", 0, false);
                });
                set_error(&app, err);
            }
            Err(err) => set_error(&app, format!("Control task failed: {err}")),
        }
    });
}

pub fn cancel_pending_control(app: &AppHandle) {
    if let Ok(mut g) = app.state::<AppState>().pending_control.lock() {
        *g = None;
    }
    emit_control_pending(app, None);
    overlay::show_toast("Cancelled");
    let state = app.state::<AppState>();
    state.set_phase(DictationPhase::Idle, None);
    overlay::set_mode(OverlayMode::Idle);
    emit_status(app);
}

pub fn toggle_dictation(app: &AppHandle) {
    toggle_dictation_mode(app, false);
}

pub fn toggle_dictation_mode(app: &AppHandle, raw_only: bool) {
    let phase = app
        .state::<AppState>()
        .phase
        .lock()
        .map(|g| *g)
        .unwrap_or(DictationPhase::Idle);

    match phase {
        DictationPhase::Idle | DictationPhase::Error => {
            if let Err(err) = start_dictation_mode(app, raw_only) {
                set_error(app, err);
            }
        }
        DictationPhase::Recording => stop_and_process(app.clone()),
        DictationPhase::Refining => {}
    }
}

pub fn toggle_english_hinglish(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut cfg = state.get_settings();
    cfg.language_mode = match cfg.language_mode {
        settings::LanguageMode::English => settings::LanguageMode::HinglishRoman,
        _ => settings::LanguageMode::English,
    };
    match state.update_settings(cfg) {
        Ok(saved) => {
            let caps = state.compute_capabilities();
            overlay::set_switcher_state(
                saved.active_mode,
                caps.action_mode_ready,
                caps.computer_use_ready,
                saved.language_mode,
            );
            overlay::show_toast(saved.language_mode.toast_label());
            emit_settings(app, saved);
        }
        Err(err) => eprintln!("[decibeat] Failed to toggle language: {err}"),
    }
}

pub fn cycle_language_mode(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut cfg = state.get_settings();
    cfg.language_mode = match cfg.language_mode {
        settings::LanguageMode::HinglishRoman => settings::LanguageMode::HinglishDevanagari,
        settings::LanguageMode::HinglishDevanagari => settings::LanguageMode::English,
        settings::LanguageMode::English => settings::LanguageMode::Hindi,
        settings::LanguageMode::Hindi => settings::LanguageMode::HinglishRoman,
    };
    match state.update_settings(cfg) {
        Ok(saved) => {
            let caps = state.compute_capabilities();
            overlay::set_switcher_state(
                saved.active_mode,
                caps.action_mode_ready,
                caps.computer_use_ready,
                saved.language_mode,
            );
            overlay::show_toast(saved.language_mode.toast_label());
            emit_settings(app, saved);
        }
        Err(err) => eprintln!("[decibeat] Failed to cycle language: {err}"),
    }
}

pub fn start_dictation(app: &AppHandle) -> Result<(), String> {
    start_dictation_mode(app, false)
}

pub fn start_dictation_mode(app: &AppHandle, raw_only: bool) -> Result<(), String> {
    let state = app.state::<AppState>();

    let (gemini_keys, _) = vault::load_gemini_keys_with_source().unwrap_or_default();
    let (groq_keys, _) = vault::load_groq_keys_with_source().unwrap_or_default();
    let cfg = state.get_settings();
    let has_groq_stt = cfg.groq_enabled && !groq_keys.is_empty() && !cfg.groq_stt_model.is_empty();
    if let Some(writer) = &cfg.writer {
        writer.validate()?;
        writer.provider.keys()?;
    }
    if gemini_keys.is_empty()
        && !has_groq_stt
        && !cfg.writer.as_ref().is_some_and(|w| w.use_provider_audio)
    {
        return Err("Connect Gemini or choose a Groq speech model in Preferences.".to_string());
    }

    if state
        .active
        .lock()
        .map_err(|_| "Dictation lock poisoned".to_string())?
        .is_some()
    {
        return Ok(());
    }

    let current_phase = state
        .phase
        .lock()
        .map(|g| *g)
        .unwrap_or(DictationPhase::Idle);
    if current_phase == DictationPhase::Refining {
        return Err("Previous dictation is still refining.".to_string());
    }

    let target_window = win32_ops::capture_foreground_window();
    let (matched_style_name, matched_style_instruction) = {
        let title = target_window
            .as_ref()
            .map(|t| t.title.as_str())
            .unwrap_or("");
        state
            .workspace
            .lock()
            .ok()
            .and_then(|w| {
                storage::match_style_for_window(title, &w.styles)
                    .map(|st| (Some(st.name.clone()), Some(st.instruction.clone())))
            })
            .unwrap_or((None, None))
    };

    if let Ok(mut guard) = state.last_failed_audio.lock() {
        *guard = None;
    }
    let recording = RecordingSession::start(state.meter.clone())?;

    let caps = capabilities_for(&cfg);
    let session_mode = if raw_only {
        VoiceMode::Dictate
    } else if cfg.active_mode == VoiceMode::Action && caps.action_mode_ready {
        VoiceMode::Action
    } else if cfg.active_mode == VoiceMode::ComputerUse && caps.computer_use_ready {
        VoiceMode::ComputerUse
    } else {
        VoiceMode::Dictate
    };

    if let Ok(mut guard) = state.active.lock() {
        *guard = Some(ActiveSession {
            recording,
            target_window,
            matched_style_name,
            matched_style_instruction,
            started_at: Instant::now(),
            raw_only,
            mode: session_mode,
        });
    }
    state.set_phase(DictationPhase::Recording, None);
    overlay::set_mode(OverlayMode::Recording);
    emit_status(app);
    Ok(())
}

pub fn cancel_dictation(app: &AppHandle) {
    let state = app.state::<AppState>();
    let maybe_session = state.active.lock().ok().and_then(|mut g| g.take());
    if let Some(session) = maybe_session {
        session.recording.cancel();
    }
    state.set_phase(DictationPhase::Idle, None);
    overlay::set_mode(OverlayMode::Idle);
    emit_status(app);
}

pub fn stop_and_process(app: AppHandle) {
    let state = app.state::<AppState>();
    let session = match state.active.lock().ok().and_then(|mut g| g.take()) {
        Some(s) => s,
        None => return,
    };

    state.set_phase(DictationPhase::Refining, None);
    overlay::set_mode(OverlayMode::Refining);
    emit_status(&app);

    let cfg = state.get_settings();
    let client = state.http_client.clone();
    // Capture the live focused external app at stop time (universal across all apps, never pinned to start window).
    let live_target =
        win32_ops::capture_foreground_window().filter(|w| win32_ops::is_external_window(w.hwnd));
    let target_window = live_target.or_else(|| {
        session
            .target_window
            .filter(|w| win32_ops::is_external_window(w.hwnd))
    });
    let (style_name, style_instruction) = if let Some(ref tgt) = target_window {
        state
            .workspace
            .lock()
            .ok()
            .and_then(|w| {
                storage::match_style_for_window(&tgt.title, &w.styles)
                    .map(|st| (st.name.clone(), Some(st.instruction.clone())))
            })
            .unwrap_or_else(|| {
                (
                    session.matched_style_name.unwrap_or_default(),
                    session.matched_style_instruction,
                )
            })
    } else {
        (
            session.matched_style_name.unwrap_or_default(),
            session.matched_style_instruction,
        )
    };
    let raw_only = session.raw_only;
    let mode = session.mode;
    let (snippets, profile) = state
        .workspace
        .lock()
        .map(|w| (w.snippets.clone(), w.profile.clone()))
        .unwrap_or_default();

    tauri::async_runtime::spawn(async move {
        let stop_res = tokio::task::spawn_blocking(move || session.recording.stop()).await;
        let audio = match stop_res {
            Ok(Ok(res)) => res,
            Ok(Err(err)) => {
                set_error(&app, err);
                return;
            }
            Err(err) => {
                set_error(&app, format!("Audio stop task failed: {err}"));
                return;
            }
        };
        if audio.wav_bytes.is_empty() {
            let st = app.state::<AppState>();
            st.set_phase(DictationPhase::Idle, None);
            overlay::set_mode(OverlayMode::Idle);
            emit_status(&app);
            return;
        }

        let failed_payload = FailedAudio {
            wav_bytes: audio.wav_bytes,
            duration_ms: audio.duration_ms,
            target_window,
            style_name,
            style_instruction,
            raw_only,
            mode,
        };
        process_audio_payload(app, client, cfg, snippets, profile, failed_payload).await;
    });
}

pub fn retry_last_dictation(app: AppHandle) {
    let state = app.state::<AppState>();
    let current_phase = state
        .phase
        .lock()
        .map(|g| *g)
        .unwrap_or(DictationPhase::Idle);
    if current_phase == DictationPhase::Recording || current_phase == DictationPhase::Refining {
        return;
    }
    let Some(payload) = state
        .last_failed_audio
        .lock()
        .ok()
        .and_then(|mut g| g.take())
    else {
        return;
    };

    state.set_phase(DictationPhase::Refining, None);
    overlay::set_mode(OverlayMode::Refining);
    emit_status(&app);

    let cfg = state.get_settings();
    let client = state.http_client.clone();
    let (snippets, profile) = state
        .workspace
        .lock()
        .map(|w| (w.snippets.clone(), w.profile.clone()))
        .unwrap_or_default();

    tauri::async_runtime::spawn(async move {
        process_audio_payload(app, client, cfg, snippets, profile, payload).await;
    });
}

pub fn discard_failed_audio(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Ok(mut guard) = state.last_failed_audio.lock() {
        *guard = None;
    }
    state.set_phase(DictationPhase::Idle, None);
    overlay::set_mode(OverlayMode::Idle);
    emit_status(app);
}

async fn process_audio_payload(
    app: AppHandle,
    client: reqwest::Client,
    cfg: AppSettings,
    snippets: Vec<SnippetRule>,
    profile: PersonalProfile,
    payload: FailedAudio,
) {
    let gemini_keys = vault::load_gemini_keys_with_source()
        .map(|(k, _)| k)
        .unwrap_or_default();
    let groq_keys = vault::load_groq_keys_with_source()
        .map(|(k, _)| k)
        .unwrap_or_default();

    if payload.mode == VoiceMode::ComputerUse && !payload.raw_only {
        let active_title = payload.target_window.as_ref().map(|t| t.title.clone());
        let cmd_res = crate::computer_use::planner::transcribe_command(
            &client,
            &payload.wav_bytes,
            &gemini_keys,
            &groq_keys,
            cfg.groq_enabled,
            &cfg.primary_model,
            &cfg.fallback_model,
            &cfg.groq_stt_model,
            cfg.writer.as_ref(),
        )
        .await;
        let (cmd_text, _speech) = match cmd_res {
            Ok(pair) => pair,
            Err(err) => {
                if let Ok(mut guard) = app.state::<AppState>().last_failed_audio.lock() {
                    *guard = Some(payload);
                }
                set_error(&app, err);
                return;
            }
        };
        if cmd_text.trim().is_empty() {
            let st = app.state::<AppState>();
            st.set_phase(DictationPhase::Idle, None);
            overlay::set_mode(OverlayMode::Idle);
            emit_status(&app);
            return;
        }
        let open_wins = crate::computer_use::list_open_windows_if_needed(&cmd_text);
        let plan_res = crate::computer_use::planner::plan_command(
            &client,
            &cmd_text,
            active_title.as_deref(),
            &open_wins,
            None,
            &gemini_keys,
            &groq_keys,
            cfg.groq_enabled,
            &cfg.primary_model,
            &cfg.fallback_model,
            &cfg.groq_model,
            &cfg.groq_fallback_model,
            cfg.writer.as_ref(),
        )
        .await;
        let (plan, _planner_model) = match plan_res {
            Ok(pair) => pair,
            Err(err) => {
                if let Ok(mut guard) = app.state::<AppState>().last_failed_audio.lock() {
                    *guard = Some(payload);
                }
                set_error(&app, err);
                return;
            }
        };
        let summary_for_exec = plan.summary.clone();
        let steps_for_exec = plan.steps.clone();
        let exec_res = tokio::task::spawn_blocking(move || {
            crate::computer_use::run_steps_tracked(&summary_for_exec, &steps_for_exec)
        })
        .await;
        let final_exec = match exec_res {
            Ok(Err(fail)) if fail.error.starts_with("No open window matching") => {
                // One bounded adaptive RAG replan turn using fresh redacted open windows
                // and completed step progress so earlier subtasks are never repeated.
                let fresh_wins = crate::computer_use::executor::list_open_window_titles();
                let feedback = if fail.completed_labels.is_empty() {
                    fail.error.clone()
                } else {
                    format!(
                        "Already completed {} step(s): {}. Failed at '{}': {}. Emit ONLY the remaining steps — do NOT repeat completed steps.",
                        fail.executed_count,
                        fail.completed_labels.join(" -> "),
                        fail.failed_label,
                        fail.error
                    )
                };
                match crate::computer_use::planner::plan_command(
                    &client,
                    &cmd_text,
                    active_title.as_deref(),
                    &fresh_wins,
                    Some(&feedback),
                    &gemini_keys,
                    &groq_keys,
                    cfg.groq_enabled,
                    &cfg.primary_model,
                    &cfg.fallback_model,
                    &cfg.groq_model,
                    &cfg.groq_fallback_model,
                    cfg.writer.as_ref(),
                )
                .await
                {
                    Ok((retry_plan, _)) => {
                        let rs = retry_plan.summary.clone();
                        let rst = retry_plan.steps.clone();
                        let prior = fail.executed_count;
                        tokio::task::spawn_blocking(move || {
                            crate::computer_use::run_steps_until_gate(&rs, &rst).map(|mut o| {
                                o.executed_steps = o.executed_steps.saturating_add(prior);
                                o
                            })
                        })
                        .await
                    }
                    Err(replan_err) => Ok(Err(replan_err)),
                }
            }
            Ok(Err(fail)) => Ok(Err(fail.error)),
            Ok(Ok(out)) => Ok(Ok(out)),
            Err(err) => Err(err),
        };

        let st = app.state::<AppState>();
        if let Ok(mut guard) = st.last_failed_audio.lock() {
            *guard = None;
        }
        match final_exec {
            Ok(Ok(outcome)) => {
                let _ = st.mutate_workspace(|w| {
                    w.pets.earn(unix_timestamp_ms(), false);
                    w.record_control_audit(
                        unix_timestamp_ms(),
                        &outcome.summary,
                        outcome.executed_steps,
                        true,
                    );
                });
                if let Some(pending) = outcome.pending {
                    if let Ok(mut g) = st.pending_control.lock() {
                        *g = Some(pending.clone());
                    }
                    st.set_phase(DictationPhase::Idle, None);
                    overlay::show_toast("Confirm required");
                    overlay::set_mode(OverlayMode::Idle);
                    emit_status(&app);
                    emit_control_pending(&app, Some(pending));
                    #[cfg(desktop)]
                    if let Err(err) = crate::open_or_create_main_window(&app) {
                        eprintln!("[decibeat] Failed to open confirm dialog window: {err}");
                    }
                } else {
                    st.set_phase(DictationPhase::Idle, None);
                    overlay::show_toast(&outcome.message);
                    overlay::set_mode(OverlayMode::Done);
                    emit_status(&app);
                }
            }
            Ok(Err(err)) => {
                let _ = st.mutate_workspace(|w| {
                    w.record_control_audit(unix_timestamp_ms(), &plan.summary, 0, false);
                });
                set_error(&app, err);
            }
            Err(err) => set_error(&app, format!("Control task failed: {err}")),
        }
        return;
    }

    let is_action = payload.mode == VoiceMode::Action && !payload.raw_only;
    let result = if is_action {
        providers::run_ai_action(
            &client,
            &payload.wav_bytes,
            &gemini_keys,
            &groq_keys,
            cfg.groq_enabled,
            &cfg.primary_model,
            &cfg.fallback_model,
            &cfg.groq_model,
            &cfg.groq_fallback_model,
            &cfg.groq_stt_model,
            cfg.writer.as_ref(),
            &cfg.language_mode,
            &cfg.preferred_coding_lang,
            &cfg.dictionary,
            payload.style_instruction.as_deref(),
            &profile,
            &snippets,
        )
        .await
    } else {
        providers::transcribe_and_refine(
            &client,
            &payload.wav_bytes,
            &gemini_keys,
            &groq_keys,
            cfg.groq_enabled,
            &cfg.primary_model,
            &cfg.fallback_model,
            &cfg.groq_model,
            &cfg.groq_fallback_model,
            &cfg.groq_stt_model,
            cfg.writer.as_ref(),
            &cfg.language_mode,
            &cfg.dictionary,
            payload.style_instruction.as_deref(),
            payload.raw_only,
        )
        .await
    };

    match result {
        Ok(tx) => {
            let st = app.state::<AppState>();
            if let Ok(mut guard) = st.last_failed_audio.lock() {
                *guard = None;
            }
            let final_text = if payload.raw_only || is_action {
                tx.refined_text
            } else {
                storage::apply_snippets(&tx.refined_text, &snippets)
            };
            if final_text.trim().is_empty() {
                st.set_phase(DictationPhase::Idle, None);
                overlay::set_mode(OverlayMode::Idle);
                emit_status(&app);
                return;
            }

            // Resolve destination universally at paste time: live focused external window always wins
            // so switching cursor mid-generation never yanks focus back to an older window.
            let final_target = win32_ops::capture_foreground_window()
                .filter(|w| win32_ops::is_external_window(w.hwnd))
                .or_else(|| {
                    payload
                        .target_window
                        .clone()
                        .filter(|w| win32_ops::is_external_window(w.hwnd))
                });

            let mut pasted = false;
            let mut copied_fallback = false;
            if cfg.auto_paste {
                let text_to_paste = final_text.clone();
                let tgt = final_target.clone();
                let paste_res = tokio::task::spawn_blocking(move || {
                    win32_ops::inject_text(&text_to_paste, tgt.as_ref())
                })
                .await;
                match paste_res {
                    Ok(Ok(confirmed)) => pasted = confirmed,
                    Ok(Err(err)) => {
                        eprintln!("[decibeat] Paste warning: {err}");
                        if win32_ops::copy_text_to_clipboard(&final_text).is_ok() {
                            copied_fallback = true;
                        }
                    }
                    Err(err) => {
                        eprintln!("[decibeat] Paste task join error: {err}");
                        if win32_ops::copy_text_to_clipboard(&final_text).is_ok() {
                            copied_fallback = true;
                        }
                    }
                }
            }

            let target_app = final_target
                .as_ref()
                .map(|t| t.title.clone())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| "Active window".to_string());

            let snap_res = st.mutate_workspace(|w| {
                let id = w.next_id;
                w.next_id += 1;
                if w.history.len() >= MAX_HISTORY_ITEMS {
                    w.history.pop_back();
                }
                let now_ms = unix_timestamp_ms();
                let words = final_text.split_whitespace().count() as u64;
                w.pets.earn(now_ms, false);
                w.record_ledger(now_ms, words, tx.latency_ms);
                w.history.push_front(HistoryEntry {
                    id,
                    timestamp_ms: now_ms,
                    duration_ms: payload.duration_ms,
                    latency_ms: tx.latency_ms,
                    model_used: tx.model_used,
                    language_label: cfg.language_mode.short_label().to_string(),
                    target_app,
                    style_name: payload.style_name,
                    raw_text: tx.raw_text,
                    refined_text: final_text,
                    pasted,
                    dismissed: false,
                });
            });

            if copied_fallback {
                st.set_phase(
                    DictationPhase::Idle,
                    Some("Couldn't reach cursor — text copied. Press Ctrl+V.".to_string()),
                );
                overlay::show_toast("Copied");
                overlay::set_mode(OverlayMode::Idle);
            } else {
                st.set_phase(DictationPhase::Idle, None);
                overlay::set_mode(if pasted {
                    OverlayMode::Done
                } else {
                    OverlayMode::Idle
                });
            }
            emit_status(&app);
            match snap_res {
                Ok(snap) => emit_workspace(&app, snap),
                Err(err) => eprintln!("[decibeat] Failed to persist history: {err}"),
            }
        }
        Err(err) => {
            if let Ok(mut guard) = app.state::<AppState>().last_failed_audio.lock() {
                *guard = Some(payload);
            }
            set_error(&app, err);
        }
    }
}

fn set_error(app: &AppHandle, message: String) {
    eprintln!("[decibeat] {message}");
    let state = app.state::<AppState>();
    state.set_phase(DictationPhase::Error, Some(message));
    overlay::set_mode(OverlayMode::Error);
    emit_status(app);
}
