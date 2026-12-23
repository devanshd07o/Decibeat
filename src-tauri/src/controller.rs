//! Central dictation lifecycle & workspace coordinator shared by IPC, hotkey, tray, and Beat Orb.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::audio::{AudioMeter, RecordingSession};
use crate::overlay::{self, OverlayMode};
use crate::providers;
use crate::settings::{self, AppSettings, VoiceMode};
use crate::storage::{
    self, AppStyleProfile, ControlAuditEntry, CustomApp, HistoryEntry, PersonalProfile,
    ResearchNote, SnippetRule, UsageStats, WorkspaceData, MAX_HISTORY_ITEMS,
};
use crate::vault;
use crate::win32_ops::{self, TargetWindow};

pub const EVENT_STATUS: &str = "decibeat://status";
pub const EVENT_WORKSPACE: &str = "decibeat://workspace";
pub const EVENT_SETTINGS: &str = "decibeat://settings";
pub const EVENT_CAPABILITIES: &str = "decibeat://capabilities";
pub const EVENT_CONTROL_PENDING: &str = "decibeat://control-pending";
pub const EVENT_AUTH: &str = "decibeat://auth";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub configured_provider_count: usize,
    pub has_llm: bool,
    pub has_speech: bool,
    pub action_mode_ready: bool,
    pub computer_use_ready: bool,
    pub control_signed_in: bool,
    pub note_ai_ready: bool,
}

fn provider_configured(status: &vault::VaultStatus, provider: crate::models::Provider) -> bool {
    status.get(&provider).is_some_and(|k| k.configured)
}

pub fn capabilities_for(cfg: &AppSettings) -> Capabilities {
    use crate::models::Provider::Gemini;
    let vs = vault::status();
    let configured_provider_count = crate::models::ALL
        .into_iter()
        .filter(|p| provider_configured(&vs, *p))
        .count();
    let has_gemini = provider_configured(&vs, Gemini);
    let writer_ready = cfg
        .writer
        .as_ref()
        .is_none_or(|w| provider_configured(&vs, w.provider));
    let has_llm = has_gemini && writer_ready;
    let has_speech = has_gemini;
    let action_mode_ready = has_llm && has_speech;
    let control_signed_in = crate::auth::is_signed_in();
    let computer_use_ready = has_llm && has_speech && control_signed_in;
    let note_ai_ready = has_speech;
    Capabilities {
        configured_provider_count,
        has_llm,
        has_speech,
        action_mode_ready,
        computer_use_ready,
        control_signed_in,
        note_ai_ready,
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
    pub notes: Vec<ResearchNote>,
    pub custom_apps: Vec<CustomApp>,
    pub control_log: Vec<ControlAuditEntry>,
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
    // If the user copies something during inference, that newer copy wins.
    clipboard_sequence: Option<u32>,
    style_name: String,
    style_instruction: Option<String>,
    raw_only: bool,
    mode: VoiceMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionDeliveryRoute {
    Suppress,
    CopyOnly,
    Insert,
}

fn action_delivery_route(
    needs_clarification: bool,
    auto_paste: bool,
    has_verified_cursor: bool,
) -> ActionDeliveryRoute {
    if needs_clarification {
        ActionDeliveryRoute::Suppress
    } else if auto_paste && has_verified_cursor {
        ActionDeliveryRoute::Insert
    } else {
        ActionDeliveryRoute::CopyOnly
    }
}

// This single completion policy is shared by actual delivery and synthetic
// tests. The callback represents a sequence-guarded clipboard copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionInsertOutcome {
    RejectedBeforeInsert,
    Unverified,
    Pasted(win32_ops::PasteOutcome),
}

fn finish_action_delivery(
    route: ActionDeliveryRoute,
    result: Option<ActionInsertOutcome>,
    copy: impl FnOnce() -> bool,
) -> (bool, bool, bool) {
    match route {
        ActionDeliveryRoute::Suppress => (false, false, false),
        ActionDeliveryRoute::CopyOnly => (false, copy(), false),
        ActionDeliveryRoute::Insert => match result {
            Some(ActionInsertOutcome::Pasted(win32_ops::PasteOutcome::Confirmed)) => {
                (true, false, false)
            }
            Some(ActionInsertOutcome::Pasted(win32_ops::PasteOutcome::CopiedWithoutPaste)) => {
                (false, true, false)
            }
            Some(ActionInsertOutcome::Pasted(win32_ops::PasteOutcome::AvailableOnClipboard)) => {
                (false, true, true)
            }
            Some(ActionInsertOutcome::RejectedBeforeInsert) => (false, copy(), false),
            // Never retry insertion on uncertain delivery; only copy if the
            // sequence guard confirms the user's clipboard has not changed.
            _ => (false, copy(), true),
        },
    }
}

const MAX_ACTION_MEMORY_TURNS: usize = 4;
const ACTION_MEMORY_TTL: Duration = Duration::from_secs(10 * 60);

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
    action_memory: Mutex<Vec<(providers::ActionTurn, Instant)>>,
    phase: Mutex<DictationPhase>,
    last_error: Mutex<Option<String>>,
}

// Only a deliberate return to Desk resets an idle session. A browser return
// and a pending confirmation both target Control and must preserve the mode.
fn should_reset_to_dictate(section: &str, phase: DictationPhase, mode: VoiceMode) -> bool {
    section == "studio"
        && mode != VoiceMode::Dictate
        && matches!(phase, DictationPhase::Idle | DictationPhase::Error)
}

pub fn reset_desk_mode(app: &AppHandle, section: &str) {
    let state = app.state::<AppState>();
    let Ok(phase) = state.phase.lock().map(|p| *p) else {
        return;
    };
    let Ok(mut settings) = state.settings.lock() else {
        return;
    };
    if !should_reset_to_dictate(section, phase, settings.active_mode) {
        return;
    }
    settings.active_mode = VoiceMode::Dictate;
    let updated = settings.clone();
    drop(settings);
    emit_settings(app, updated);
    emit_capabilities(app);
}

fn session_settings(mut saved: AppSettings) -> AppSettings {
    saved.active_mode = VoiceMode::Dictate;
    saved
}

impl AppState {
    pub fn new() -> Self {
        let mut workspace = storage::load_workspace();
        workspace.pets.import_days(&workspace.history);
        workspace.seed_ledger_if_empty();
        workspace.pets.sync();
        let loaded_settings = session_settings(settings::load_settings());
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
            action_memory: Mutex::new(Vec::new()),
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
            || (cfg.active_mode == VoiceMode::Research && !caps.note_ai_ready)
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
            || (clean.active_mode == VoiceMode::Research && !caps.note_ai_ready)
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
                notes: g.notes.iter().cloned().collect(),
                custom_apps: g.custom_apps.clone(),
                control_log: g.control_log.iter().cloned().collect(),
            },
            Err(_) => WorkspaceSnapshot {
                pets: Default::default(),
                history: Vec::new(),
                snippets: Vec::new(),
                styles: Vec::new(),
                profile: PersonalProfile::default(),
                daily_words: Default::default(),
                notes: Vec::new(),
                custom_apps: Vec::new(),
                control_log: Vec::new(),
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
        next.prune_expired_notes(unix_timestamp_ms());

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
            notes: guard.notes.iter().cloned().collect(),
            custom_apps: guard.custom_apps.clone(),
            control_log: guard.control_log.iter().cloned().collect(),
        })
    }

    pub fn upsert_note(
        &self,
        id: Option<u64>,
        title: String,
        body: String,
        tags: Vec<String>,
        pinned: bool,
    ) -> Result<WorkspaceSnapshot, String> {
        let clean_body = body.trim().to_string();
        if clean_body.is_empty() {
            return Err("Enter note text before saving.".to_string());
        }
        let clean_title = if title.trim().is_empty() {
            note_title(&clean_body)
        } else {
            title.trim().chars().take(72).collect()
        };
        let clean_tags: Vec<String> = tags
            .into_iter()
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| !t.is_empty() && t.len() <= 24)
            .take(5)
            .collect();
        self.mutate_workspace(|w| {
            if let Some(eid) = id {
                if let Some(item) = w.notes.iter_mut().find(|n| n.id == eid) {
                    item.title = clean_title;
                    item.body = clean_body;
                    item.tags = clean_tags;
                    item.timestamp_ms = unix_timestamp_ms();
                    item.pinned = pinned;
                    return;
                }
            }
            let new_id = w.next_id;
            w.next_id += 1;
            w.notes.push_front(ResearchNote {
                id: new_id,
                timestamp_ms: unix_timestamp_ms(),
                title: clean_title,
                prompt: String::new(),
                body: clean_body,
                raw_body: String::new(),
                tags: clean_tags,
                pinned,
                model_used: "Manual".to_string(),
            });
        })
    }

    pub fn toggle_note_pin(&self, id: u64) -> Result<WorkspaceSnapshot, String> {
        self.mutate_workspace(|w| {
            if let Some(item) = w.notes.iter_mut().find(|n| n.id == id) {
                item.toggle_pin(unix_timestamp_ms());
            }
        })
    }

    pub fn delete_note(&self, id: u64) -> Result<WorkspaceSnapshot, String> {
        self.mutate_workspace(|w| w.notes.retain(|n| n.id != id))
    }

    pub fn add_custom_app(
        &self,
        name: String,
        alias: String,
        target: String,
        category: String,
    ) -> Result<WorkspaceSnapshot, String> {
        if !crate::auth::is_signed_in() {
            return Err("Sign in to Control to manage saved apps.".into());
        }
        let clean_name = name.trim().chars().take(60).collect::<String>();
        if clean_name.is_empty() {
            return Err("Enter an app name.".to_string());
        }
        let clean_target = crate::computer_use::apps::validate_custom_target(&target)?;
        let clean_alias = alias.trim().chars().take(40).collect::<String>();
        let clean_cat = category.trim().chars().take(32).collect::<String>();
        self.mutate_workspace(|w| {
            if let Some(existing) = w
                .custom_apps
                .iter_mut()
                .find(|a| a.name.eq_ignore_ascii_case(&clean_name))
            {
                existing.alias = clean_alias;
                existing.target = clean_target;
                existing.category = clean_cat;
                return;
            }
            let new_id = w.next_id;
            w.next_id += 1;
            w.custom_apps.push(CustomApp {
                id: new_id,
                name: clean_name,
                alias: clean_alias,
                target: clean_target,
                category: clean_cat,
            });
        })
    }

    pub fn delete_custom_app(&self, id: u64) -> Result<WorkspaceSnapshot, String> {
        if !crate::auth::is_signed_in() {
            return Err("Sign in to Control to manage saved apps.".into());
        }
        self.mutate_workspace(|w| w.custom_apps.retain(|a| a.id != id))
    }

    pub fn launch_custom_app(&self, id: u64) -> Result<String, String> {
        if !crate::auth::is_signed_in() {
            return Err("Sign in to Control to open saved apps.".into());
        }
        let target = {
            let guard = self
                .workspace
                .lock()
                .map_err(|_| "Workspace lock poisoned".to_string())?;
            guard
                .custom_apps
                .iter()
                .find(|a| a.id == id)
                .map(|a| a.target.clone())
                .ok_or_else(|| "App not found in Control panel.".to_string())?
        };
        crate::computer_use::apps::launch_custom_target(&target)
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
        if !dismissed_only {
            if let Ok(mut guard) = self.action_memory.lock() {
                guard.clear();
            }
        }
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
        caps.note_ai_ready,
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

pub fn emit_auth(app: &AppHandle, status: crate::auth::AuthStatus) {
    let _ = app.emit(EVENT_AUTH, status);
}

pub fn set_voice_mode(app: &AppHandle, mode: VoiceMode) {
    let state = app.state::<AppState>();
    if matches!(
        state.get_status().phase,
        DictationPhase::Recording | DictationPhase::Refining
    ) {
        overlay::show_toast("Finish recording first");
        return;
    }
    let caps = state.compute_capabilities();
    if mode == VoiceMode::ComputerUse && !caps.control_signed_in {
        overlay::show_reply(
            "Control Sign-In",
            "Open Control in the Decibeat sidebar and sign in on this PC.",
        );
        return;
    }
    if (mode == VoiceMode::Action && !caps.action_mode_ready)
        || (mode == VoiceMode::ComputerUse && !caps.computer_use_ready)
        || (mode == VoiceMode::Research && !caps.note_ai_ready)
    {
        overlay::show_toast("Connect speech");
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
                caps.note_ai_ready,
                saved.language_mode,
            );
            overlay::show_toast(saved.active_mode.toast_label());
            emit_settings(app, saved);
        }
        Err(err) => eprintln!("[decibeat] Failed to switch mode: {err}"),
    }
}

pub fn clear_pending_control(app: &AppHandle) {
    if let Ok(mut plan) = app.state::<AppState>().pending_control.lock() {
        *plan = None;
    }
    emit_control_pending(app, None);
}

pub fn confirm_pending_control(app: AppHandle) {
    let Some(session) = crate::auth::control_session() else {
        overlay::show_reply(
            "Control Sign-In",
            "Open Control in the Decibeat sidebar and sign in on this PC.",
        );
        return;
    };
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
        let res = tokio::task::spawn_blocking(move || {
            crate::computer_use::run_confirmed_steps(&plan, session)
        })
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
    clear_pending_control(app);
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
                caps.note_ai_ready,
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
                caps.note_ai_ready,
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

    let (gemini_keys, _) = vault::load_gemini_keys_with_source()?;
    if gemini_keys.is_empty() {
        return Err("Connect your Gemini key on Desk first.".into());
    }
    let (groq_keys, _) = vault::load_groq_keys_with_source().unwrap_or_default();
    let cfg = state.get_settings();
    let has_groq_stt = cfg.groq_enabled && !groq_keys.is_empty() && !cfg.groq_stt_model.is_empty();
    if let Some(writer) = cfg
        .writer
        .as_ref()
        .filter(|w| cfg.active_mode != VoiceMode::Research || w.use_provider_audio)
    {
        writer.validate()?;
        writer.provider.keys()?;
    }
    if gemini_keys.is_empty()
        && !has_groq_stt
        && !cfg.writer.as_ref().is_some_and(|w| w.use_provider_audio)
    {
        return Err("Connect Gemini or choose a Groq speech model in Settings.".to_string());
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
    } else if cfg.active_mode == VoiceMode::Research && caps.note_ai_ready {
        VoiceMode::Research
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
    let Some(session) = maybe_session else {
        // A stale Cancel event after Stop must not unlock a second recording
        // while the earlier reply is still being generated/injected.
        return;
    };
    session.recording.cancel();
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
    let is_action = session.mode == VoiceMode::Action && !session.raw_only;
    let clipboard_sequence = if is_action {
        win32_ops::clipboard_sequence()
    } else {
        None
    };
    // AI Action binds to the live verified editor at stop, not a stale start
    // window. Missing/unknown cursor is copy-only. Other modes retain their
    // previous behavior.
    let target_window = if is_action {
        if cfg.auto_paste {
            win32_ops::capture_action_destination()
        } else {
            None
        }
    } else {
        let live_target = win32_ops::capture_foreground_window()
            .filter(|w| win32_ops::is_external_window(w.hwnd));
        live_target.or_else(|| {
            session
                .target_window
                .filter(|w| win32_ops::is_external_window(w.hwnd))
        })
    };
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
            clipboard_sequence,
            style_name,
            style_instruction,
            raw_only,
            mode,
        };
        process_audio_payload(app, client, cfg, snippets, profile, failed_payload).await;
    });
}

pub fn retry_last_dictation(app: AppHandle) {
    if !vault::load_gemini_keys_with_source().is_ok_and(|(keys, _)| !keys.is_empty()) {
        set_error(&app, "Connect your Gemini key on Desk first.".into());
        return;
    }
    let state = app.state::<AppState>();
    let current_phase = state
        .phase
        .lock()
        .map(|g| *g)
        .unwrap_or(DictationPhase::Idle);
    if current_phase == DictationPhase::Recording || current_phase == DictationPhase::Refining {
        return;
    }
    let Some(mut payload) = state
        .last_failed_audio
        .lock()
        .ok()
        .and_then(|mut g| g.take())
    else {
        return;
    };

    // Explicit retry may occur minutes later. Do not insert a generated result
    // into an editor/selection captured during the earlier failed attempt.
    if payload.mode == VoiceMode::Action && !payload.raw_only {
        payload.target_window = None;
        payload.clipboard_sequence = win32_ops::clipboard_sequence();
    }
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
    if matches!(
        state
            .phase
            .lock()
            .map(|g| *g)
            .unwrap_or(DictationPhase::Idle),
        DictationPhase::Recording | DictationPhase::Refining
    ) {
        return;
    }
    if let Ok(mut guard) = state.last_failed_audio.lock() {
        if guard.take().is_none() {
            return;
        }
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

    // "research" is the persisted v0.5 identifier for Quick Notes. Never send
    // a note to a writer or fall through to the clipboard/automation paths.
    if payload.mode == VoiceMode::Research && !payload.raw_only {
        let st = app.state::<AppState>();
        let speech = providers::transcribe_raw_audio(
            &client,
            &payload.wav_bytes,
            &gemini_keys,
            &groq_keys,
            cfg.groq_enabled && !groq_keys.is_empty() && !cfg.groq_stt_model.is_empty(),
            &cfg.primary_model,
            &cfg.fallback_model,
            &cfg.groq_stt_model,
            cfg.writer.as_ref(),
        )
        .await;

        let mut enhanced_ok = false;
        let result: Result<Option<WorkspaceSnapshot>, String> = match speech {
            Ok((raw_text, stt_model)) => {
                if raw_text.trim().is_empty() || providers::is_silence_hallucination(&raw_text) {
                    Ok(None)
                } else {
                    let (body, raw_body, model_used) = if cfg.notes_enhance {
                        match providers::enhance_quick_note(
                            &client,
                            &raw_text,
                            &gemini_keys,
                            &groq_keys,
                            cfg.groq_enabled,
                            &cfg.primary_model,
                            &cfg.fallback_model,
                            &cfg.groq_model,
                            &cfg.groq_fallback_model,
                            cfg.writer.as_ref(),
                            &cfg.language_mode,
                            &cfg.dictionary,
                        )
                        .await
                        {
                            Ok((cleaned, model)) if !cleaned.trim().is_empty() => {
                                enhanced_ok = true;
                                (cleaned, raw_text, format!("{stt_model} -> {model}"))
                            }
                            Ok(_) | Err(_) => (raw_text, String::new(), stt_model),
                        }
                    } else {
                        (raw_text, String::new(), stt_model)
                    };
                    if let Some(mut note) = voice_note(body, model_used, unix_timestamp_ms()) {
                        note.raw_body = raw_body;
                        st.mutate_workspace(|w| {
                            w.pets.earn(note.timestamp_ms, false);
                            w.notes.push_front(ResearchNote {
                                id: w.next_id,
                                ..note
                            });
                            w.next_id += 1;
                        })
                        .map(Some)
                    } else {
                        Ok(None)
                    }
                }
            }
            Err(err) => Err(err),
        };
        match result {
            Ok(snapshot) => {
                st.set_phase(
                    DictationPhase::Idle,
                    if snapshot.is_some() && cfg.notes_enhance && !enhanced_ok {
                        Some("Saved as spoken — enhancement was unavailable.".into())
                    } else {
                        None
                    },
                );
                if let Some(snap) = snapshot {
                    emit_workspace(&app, snap);
                    overlay::set_mode(OverlayMode::Done);
                    overlay::show_toast(if enhanced_ok {
                        "Note enhanced"
                    } else if cfg.notes_enhance {
                        "Saved as spoken"
                    } else {
                        "Note saved"
                    });
                } else {
                    overlay::set_mode(OverlayMode::Idle);
                    overlay::show_toast("No speech");
                }
                emit_status(&app);
            }
            Err(_) => {
                if let Ok(mut guard) = st.last_failed_audio.lock() {
                    *guard = Some(payload);
                }
                set_error(
                    &app,
                    "Couldn’t save your note. Try again before recording a new one.".into(),
                );
                overlay::show_reply("Quick Notes", "Note not saved. Open Decibeat to try again.");
            }
        }
        return;
    }

    if payload.mode == VoiceMode::ComputerUse && !payload.raw_only {
        let Some(control_session) = crate::auth::control_session() else {
            let st = app.state::<AppState>();
            st.set_phase(DictationPhase::Idle, None);
            overlay::set_mode(OverlayMode::Idle);
            overlay::show_reply(
                "Control Sign-In",
                "Open Control in the Decibeat sidebar and sign in on this PC.",
            );
            emit_status(&app);
            return;
        };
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
        let roots_summary = crate::computer_use::files::available_roots_summary();
        let started_at = std::time::Instant::now();
        let budget = std::time::Duration::from_secs(45);
        let max_turns = crate::computer_use::schema::MAX_AGENT_TURNS;
        let max_total_steps = crate::computer_use::schema::MAX_TOTAL_AGENT_STEPS;
        let mut exec_ctx = crate::computer_use::executor::ExecutionContext::default();
        let mut obs_history: Vec<String> = Vec::new();
        let mut total_executed = 0usize;
        let mut last_summary = String::from("Control task");
        let mut last_err_sig: Option<String> = None;

        let mut final_outcome: Result<crate::computer_use::ControlOutcome, String> =
            Err("No actions executed.".to_string());
        let mut save_retry_on_err = false;
        let mut is_ask_user = false;

        for turn in 1..=max_turns {
            if crate::auth::control_session() != Some(control_session) {
                break;
            }
            // A complete saved name can be resolved locally, even beyond the planner's app limit.
            if turn == 1 {
                let state = app.state::<AppState>();
                let shortcut = state
                    .workspace
                    .lock()
                    .ok()
                    .and_then(|w| saved_app_for_command(&cmd_text, &w.custom_apps));
                if let Some(id) = shortcut {
                    final_outcome = id
                        .and_then(|id| state.launch_custom_app(id))
                        .map(|message| crate::computer_use::ControlOutcome {
                            summary: "Open saved app".into(),
                            executed_steps: 1,
                            pending: None,
                            message,
                        });
                    break;
                }
            }
            if started_at.elapsed() >= budget || total_executed >= max_total_steps {
                final_outcome = Ok(crate::computer_use::ControlOutcome {
                    summary: last_summary.clone(),
                    executed_steps: total_executed,
                    pending: None,
                    message: format!("{total_executed} steps done (budget reached)"),
                });
                break;
            }
            let open_wins = crate::computer_use::executor::list_open_window_titles();
            let obs_text = (!obs_history.is_empty()).then(|| obs_history.join("\n"));
            let turn_res = crate::computer_use::planner::plan_agent_turn(
                &client,
                &cmd_text,
                active_title.as_deref(),
                &open_wins,
                &roots_summary,
                turn,
                max_turns,
                obs_text.as_deref(),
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

            let (agent_turn, _model) = match turn_res {
                Ok(pair) => pair,
                Err(err) => {
                    save_retry_on_err = total_executed == 0;
                    final_outcome = Err(err);
                    break;
                }
            };
            if !agent_turn.summary.is_empty() {
                last_summary = agent_turn.summary.clone();
            }
            if !agent_turn.message.is_empty() {
                overlay::show_toast(&agent_turn.message);
            } else if turn > 1 {
                overlay::show_toast(&format!("Step {turn}/{max_turns}"));
            }

            if agent_turn.status == crate::computer_use::schema::AgentStatus::AskUser {
                is_ask_user = true;
                let msg = if agent_turn.message.is_empty() {
                    "Need clarification — please be more specific.".to_string()
                } else {
                    agent_turn.message.clone()
                };
                final_outcome = Ok(crate::computer_use::ControlOutcome {
                    summary: last_summary.clone(),
                    executed_steps: total_executed,
                    pending: None,
                    message: msg,
                });
                break;
            }

            if agent_turn.steps.is_empty() {
                let msg = if !agent_turn.message.is_empty() {
                    agent_turn.message.clone()
                } else if total_executed > 0 {
                    format!("{total_executed} steps done")
                } else {
                    "Done".to_string()
                };
                final_outcome = Ok(crate::computer_use::ControlOutcome {
                    summary: last_summary.clone(),
                    executed_steps: total_executed,
                    pending: None,
                    message: msg,
                });
                break;
            }

            let sum_for_turn = last_summary.clone();
            let steps_for_turn = agent_turn.steps.clone();
            let ctx_in = exec_ctx.clone();
            let turn_exec = tokio::task::spawn_blocking(move || {
                let mut local_ctx = ctx_in;
                let out = crate::computer_use::run_turn_steps(
                    &sum_for_turn,
                    &steps_for_turn,
                    &mut local_ctx,
                    || crate::auth::control_session() == Some(control_session),
                );
                (out, local_ctx)
            })
            .await;

            let (out, next_ctx) = match turn_exec {
                Ok(pair) => pair,
                Err(err) => {
                    final_outcome = Err(format!("Control task failed: {err}"));
                    break;
                }
            };
            exec_ctx = next_ctx;
            total_executed = total_executed.saturating_add(out.executed_steps);

            if let Some(mut pending) = out.pending {
                pending.executed_count = total_executed;
                let msg = format!(
                    "Confirm required: {}",
                    pending.step_labels.first().cloned().unwrap_or_default()
                );
                final_outcome = Ok(crate::computer_use::ControlOutcome {
                    summary: last_summary.clone(),
                    executed_steps: total_executed,
                    pending: Some(pending),
                    message: msg,
                });
                break;
            }

            let formatted_obs = crate::computer_use::format_observations(&out.observations);
            if !formatted_obs.is_empty() {
                obs_history.push(format!("Turn {turn}:\n{formatted_obs}"));
                if obs_history.len() > 6 {
                    obs_history.remove(0);
                }
            }

            // Duplicate-failure guard prevents spinning when the same action keeps failing.
            let first_err = out.observations.iter().find(|o| !o.ok);
            if let Some(err_obs) = first_err {
                let sig = format!("{}:{}", err_obs.label, err_obs.detail);
                if last_err_sig.as_deref() == Some(sig.as_str()) {
                    final_outcome = Err(err_obs.detail.clone());
                    break;
                }
                last_err_sig = Some(sig);
                if agent_turn.status == crate::computer_use::schema::AgentStatus::Done {
                    // Give the agent one more turn to recover from an unexpected OS error.
                    continue;
                }
            } else {
                last_err_sig = None;
            }

            if agent_turn.status == crate::computer_use::schema::AgentStatus::Done {
                let msg = if !agent_turn.message.is_empty() {
                    agent_turn.message.clone()
                } else if total_executed == 1 {
                    out.observations
                        .first()
                        .map(|o| o.label.clone())
                        .unwrap_or_else(|| "Done".to_string())
                } else {
                    format!("{total_executed} steps done")
                };
                final_outcome = Ok(crate::computer_use::ControlOutcome {
                    summary: last_summary.clone(),
                    executed_steps: total_executed,
                    pending: None,
                    message: msg,
                });
                break;
            }
        }

        let st = app.state::<AppState>();
        if crate::auth::control_session() != Some(control_session) {
            st.set_phase(DictationPhase::Idle, None);
            overlay::set_mode(OverlayMode::Idle);
            emit_status(&app);
            return;
        }
        if save_retry_on_err {
            if let Ok(mut guard) = st.last_failed_audio.lock() {
                *guard = Some(payload);
            }
        } else if let Ok(mut guard) = st.last_failed_audio.lock() {
            *guard = None;
        }
        match final_outcome {
            Ok(outcome) => {
                let _ = st.mutate_workspace(|w| {
                    if !is_ask_user && outcome.executed_steps > 0 {
                        w.pets.earn(unix_timestamp_ms(), false);
                    }
                    w.record_control_audit(
                        unix_timestamp_ms(),
                        &outcome.summary,
                        outcome.executed_steps,
                        true,
                    );
                });
                if let Some(pending) = outcome.pending {
                    if let Ok(mut g) = st.pending_control.lock() {
                        if crate::auth::control_session() != Some(control_session) {
                            drop(g);
                            st.set_phase(DictationPhase::Idle, None);
                            overlay::set_mode(OverlayMode::Idle);
                            emit_status(&app);
                            return;
                        }
                        *g = Some(pending.clone());
                    }
                    st.set_phase(DictationPhase::Idle, None);
                    overlay::show_toast("Confirm required");
                    overlay::set_mode(OverlayMode::Idle);
                    emit_status(&app);
                    emit_control_pending(&app, Some(pending));
                    #[cfg(desktop)]
                    if let Err(err) = crate::show_dashboard(&app, "control") {
                        eprintln!("[decibeat] Failed to open confirm dialog window: {err}");
                    }
                } else if is_ask_user {
                    st.set_phase(DictationPhase::Idle, Some(outcome.message.clone()));
                    overlay::show_reply("Control", &outcome.message);
                    overlay::set_mode(OverlayMode::Idle);
                    emit_status(&app);
                } else {
                    st.set_phase(DictationPhase::Idle, None);
                    if outcome.message.chars().count() > 28 {
                        overlay::show_reply("Control", &outcome.message);
                    } else {
                        overlay::show_toast(&outcome.message);
                    }
                    overlay::set_mode(OverlayMode::Done);
                    emit_status(&app);
                }
            }
            Err(err) => {
                let _ = st.mutate_workspace(|w| {
                    w.record_control_audit(
                        unix_timestamp_ms(),
                        &last_summary,
                        total_executed,
                        false,
                    );
                });
                st.set_phase(DictationPhase::Idle, None);
                overlay::set_mode(OverlayMode::Idle);
                overlay::show_reply("Control", &err);
                emit_status(&app);
            }
        }
        return;
    }

    let is_action = payload.mode == VoiceMode::Action && !payload.raw_only;
    let action_memory = if is_action {
        let st = app.state::<AppState>();
        snapshot_action_memory(&st)
    } else {
        Vec::new()
    };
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
            cfg.template_instruction(),
            &cfg.dictionary,
            payload.style_instruction.as_deref(),
            &profile,
            &snippets,
            &action_memory,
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
                storage::apply_snippets(
                    providers::dictation_text(&tx.raw_text, &tx.refined_text),
                    &snippets,
                )
            };
            if final_text.trim().is_empty() {
                st.set_phase(DictationPhase::Idle, None);
                overlay::set_mode(OverlayMode::Idle);
                emit_status(&app);
                return;
            }

            // Both modes keep the editor selected at stop time throughout processing.
            let final_target = payload.target_window.clone();

            let mut pasted = false;
            let mut copied_fallback = false;
            let mut paste_uncertain = false;
            if is_action {
                // Clarification and provider-blocked results share this route:
                // no insertion, no clipboard writes, only the safe question.
                let route = action_delivery_route(
                    tx.needs_clarification,
                    cfg.auto_paste,
                    final_target.is_some(),
                );
                let sequence = payload.clipboard_sequence;
                let copy = || win32_ops::copy_text_if_unchanged(&final_text, sequence).is_ok();
                let result = if route == ActionDeliveryRoute::Insert {
                    let text_to_paste = final_text.clone();
                    let tgt = final_target.clone();
                    let paste_res = tokio::task::spawn_blocking(move || {
                        win32_ops::inject_action_text(&text_to_paste, tgt.as_ref(), sequence)
                    })
                    .await;
                    Some(match paste_res {
                        Ok(Ok(win32_ops::PasteOutcome::Unverified)) | Err(_) => {
                            ActionInsertOutcome::Unverified
                        }
                        Ok(Ok(outcome)) => ActionInsertOutcome::Pasted(outcome),
                        Ok(Err(_)) => ActionInsertOutcome::RejectedBeforeInsert,
                    })
                } else {
                    None
                };
                (pasted, copied_fallback, paste_uncertain) =
                    finish_action_delivery(route, result, copy);
            } else if cfg.auto_paste {
                let text_to_paste = pad_for_typing(&final_text);
                let tgt = final_target.clone();
                let paste_res = tokio::task::spawn_blocking(move || {
                    win32_ops::inject_text(&text_to_paste, tgt.as_ref(), false)
                })
                .await;
                match paste_res {
                    Ok(Ok(win32_ops::PasteOutcome::Confirmed)) => pasted = true,
                    Ok(Ok(
                        win32_ops::PasteOutcome::AvailableOnClipboard
                        | win32_ops::PasteOutcome::CopiedWithoutPaste,
                    )) => copied_fallback = true,
                    Ok(Ok(win32_ops::PasteOutcome::Unverified)) => {}
                    Ok(Err(_)) | Err(_) => {
                        copied_fallback = win32_ops::copy_text_to_clipboard(&final_text).is_ok();
                    }
                }
            }

            let target_app = final_target
                .as_ref()
                .map(|t| t.title.clone())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| "Active window".to_string());

            let final_display = final_text.clone();
            if is_action && tx.model_used != "local-command" && !tx.raw_text.trim().is_empty() {
                push_action_memory(&st, &tx.raw_text, &final_text, tx.needs_clarification);
            }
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
                    mode: Some(if is_action {
                        VoiceMode::Action
                    } else {
                        VoiceMode::Dictate
                    }),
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

            if is_action && tx.needs_clarification {
                st.set_phase(
                    DictationPhase::Idle,
                    Some("Need one quick detail — check beside your pet.".to_string()),
                );
                overlay::show_ai_reply("AI Action · Question", &final_display);
                overlay::set_mode(OverlayMode::Idle);
            } else if copied_fallback {
                st.set_phase(
                    DictationPhase::Idle,
                    Some(if is_action && !paste_uncertain {
                        "Text copied. Click your text field and press Ctrl+V.".to_string()
                    } else {
                        "Text copied. If it’s missing, click your text field and press Ctrl+V."
                            .to_string()
                    }),
                );
                if is_action {
                    overlay::show_ai_reply(
                        if paste_uncertain {
                            "Paste not confirmed · copied"
                        } else {
                            "Copied · Ctrl+V"
                        },
                        &final_display,
                    );
                } else {
                    overlay::show_toast("Copied");
                }
                overlay::set_mode(OverlayMode::Idle);
            } else {
                st.set_phase(
                    DictationPhase::Idle,
                    if is_action && !pasted {
                        Some(if paste_uncertain {
                            "Paste not confirmed. Check the editor, then copy from history if needed."
                                .to_string()
                        } else {
                            "Reply saved to history. Clipboard was unavailable or changed.".to_string()
                        })
                    } else {
                        None
                    },
                );
                if is_action {
                    overlay::show_ai_reply(
                        if pasted {
                            "AI Action · Pasted"
                        } else if paste_uncertain {
                            "Paste not confirmed · history"
                        } else {
                            "AI Action · Copy from history"
                        },
                        &final_display,
                    );
                }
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
            if is_action {
                overlay::show_reply("AI Action", &err);
            }
            set_error(&app, err);
        }
    }
}

fn voice_note(text: String, model_used: String, timestamp_ms: u64) -> Option<ResearchNote> {
    if text.trim().is_empty() || providers::is_silence_hallucination(&text) {
        return None;
    }
    Some(ResearchNote {
        id: 0, // Assigned under the workspace lock.
        timestamp_ms,
        title: note_title(&text),
        prompt: String::new(),
        body: text,
        raw_body: String::new(),
        tags: Vec::new(),
        pinned: false,
        model_used,
    })
}

fn clip_chars(s: &str, max: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max).collect();
        out.push('…');
        out
    }
}

fn snapshot_action_memory(state: &AppState) -> Vec<providers::ActionTurn> {
    let now = Instant::now();
    let Ok(mut guard) = state.action_memory.lock() else {
        return Vec::new();
    };
    guard.retain(|(_, at)| now.duration_since(*at) <= ACTION_MEMORY_TTL);
    guard.iter().map(|(t, _)| t.clone()).collect()
}

fn push_action_memory(state: &AppState, request: &str, reply: &str, was_clarification: bool) {
    let now = Instant::now();
    let Ok(mut guard) = state.action_memory.lock() else {
        return;
    };
    guard.retain(|(_, at)| now.duration_since(*at) <= ACTION_MEMORY_TTL);
    guard.push((
        providers::ActionTurn {
            request: clip_chars(request, 320),
            reply: clip_chars(reply, 480),
            was_clarification,
        },
        now,
    ));
    if guard.len() > MAX_ACTION_MEMORY_TURNS {
        let overflow = guard.len() - MAX_ACTION_MEMORY_TURNS;
        guard.drain(0..overflow);
    }
}

fn pad_for_typing(text: &str) -> String {
    if text.trim().is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 2);
    if !text.starts_with(char::is_whitespace) {
        out.push(' ');
    }
    out.push_str(text);
    if !text.ends_with(char::is_whitespace) {
        out.push(' ');
    }
    out
}

fn note_title(body: &str) -> String {
    body.split_whitespace()
        .take(6)
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(64)
        .collect()
}

fn set_error(app: &AppHandle, message: String) {
    eprintln!("[decibeat] {message}");
    let state = app.state::<AppState>();
    state.set_phase(DictationPhase::Error, Some(message));
    overlay::set_mode(OverlayMode::Error);
    emit_status(app);
}

fn saved_app_for_command(command: &str, apps: &[CustomApp]) -> Option<Result<u64, String>> {
    let text = command
        .trim()
        .trim_end_matches(['.', '!', '?', '।'])
        .to_lowercase();
    let name = ["open ", "launch ", "start "]
        .iter()
        .find_map(|p| text.strip_prefix(p))
        .or_else(|| {
            [" kholo", " खोलो", " खोल दो", " khol do"]
                .iter()
                .find_map(|p| text.strip_suffix(p))
        })?
        .trim();
    if name.is_empty() {
        return None;
    }
    let mut matches = apps
        .iter()
        .filter(|app| app.name.to_lowercase() == name || app.alias.to_lowercase() == name);
    let id = matches.next()?.id;
    if matches.next().is_some() {
        return Some(Err(
            "Two saved apps use that name. Give each one a different voice shortcut.".into(),
        ));
    }
    Some(Ok(id))
}

#[test]
fn only_launch_exact_unambiguous_shortcuts() {
    let app = CustomApp {
        id: 7,
        name: "My Editor".into(),
        alias: "काम".into(),
        target: String::new(),
        category: String::new(),
    };
    let apps = std::slice::from_ref(&app);
    assert_eq!(saved_app_for_command("Open MY Editor.", apps), Some(Ok(7)));
    assert_eq!(saved_app_for_command("काम खोल दो।", apps), Some(Ok(7)));
    assert_eq!(saved_app_for_command("Open my editor and save", apps), None);
    assert_eq!(saved_app_for_command("Don't open my editor", apps), None);
    assert!(saved_app_for_command("Open काम", &[app.clone(), app])
        .unwrap()
        .is_err());
}

#[cfg(test)]
mod note_tests {
    use super::*;
    #[test]
    fn quick_notes_save_questions_and_commands_as_spoken() {
        for text in [
            "कल meeting कब है?",
            "Open Chrome and search for a recipe",
            "/linkedin",
        ] {
            let note = voice_note(text.into(), "speech".into(), 42).unwrap();
            assert_eq!(note.body, text);
            assert!(!note.pinned);
            assert!(note.prompt.is_empty());
            assert_eq!(note.timestamp_ms, 42);
            assert!(note.title.split_whitespace().count() <= 6);
        }
        assert!(voice_note("  ".into(), "speech".into(), 42).is_none());
    }

    #[test]
    fn pads_typed_output_with_single_outer_spaces() {
        assert_eq!(pad_for_typing("hello"), " hello ");
        assert_eq!(pad_for_typing("Hello world."), " Hello world. ");
        assert_eq!(pad_for_typing(" hello "), " hello ");
        assert_eq!(pad_for_typing("कल meeting"), " कल meeting ");
        assert_eq!(pad_for_typing("   "), "   ");
        assert_eq!(pad_for_typing(""), "");
    }

    #[test]
    fn action_delivery_route_copies_without_verified_cursor_or_auto_paste() {
        for (auto_paste, has_cursor) in [(false, false), (false, true), (true, false)] {
            assert_eq!(
                action_delivery_route(false, auto_paste, has_cursor),
                ActionDeliveryRoute::CopyOnly
            );
        }
        assert_eq!(
            action_delivery_route(false, true, true),
            ActionDeliveryRoute::Insert
        );
        for auto_paste in [false, true] {
            for has_cursor in [false, true] {
                assert_eq!(
                    action_delivery_route(true, auto_paste, has_cursor),
                    ActionDeliveryRoute::Suppress
                );
            }
        }
    }

    #[test]
    fn action_delivery_completion_uses_mock_copy_at_most_once() {
        use std::cell::Cell;
        let copies = Cell::new(0);
        let record = || {
            copies.set(copies.get() + 1);
            true
        };
        for (auto_paste, cursor) in [(false, true), (true, false)] {
            let route = action_delivery_route(false, auto_paste, cursor);
            assert_eq!(
                finish_action_delivery(route, None, record),
                (false, true, false)
            );
        }
        assert_eq!(copies.get(), 2);
        assert_eq!(
            finish_action_delivery(ActionDeliveryRoute::Suppress, None, record),
            (false, false, false)
        );
        assert_eq!(
            finish_action_delivery(
                ActionDeliveryRoute::Insert,
                Some(ActionInsertOutcome::Pasted(
                    win32_ops::PasteOutcome::Confirmed
                )),
                record
            ),
            (true, false, false)
        );
        assert_eq!(
            finish_action_delivery(
                ActionDeliveryRoute::Insert,
                Some(ActionInsertOutcome::Pasted(
                    win32_ops::PasteOutcome::AvailableOnClipboard
                )),
                record
            ),
            (false, true, true)
        );
        assert_eq!(copies.get(), 2);
        assert_eq!(
            finish_action_delivery(
                ActionDeliveryRoute::Insert,
                Some(ActionInsertOutcome::Unverified),
                record
            ),
            (false, true, true)
        );
        assert_eq!(copies.get(), 3);
        // A newer user clipboard copy causes the guarded copy to decline.
        assert_eq!(
            finish_action_delivery(
                ActionDeliveryRoute::Insert,
                Some(ActionInsertOutcome::Unverified),
                || false
            ),
            (false, false, true)
        );
    }

    #[test]
    fn action_memory_keeps_recent_turns_bounded() {
        let state = AppState::new();
        for i in 1..=6 {
            push_action_memory(&state, &format!("req {i}"), &format!("rep {i}"), i % 2 == 0);
        }
        let snap = snapshot_action_memory(&state);
        assert_eq!(snap.len(), MAX_ACTION_MEMORY_TURNS);
        assert_eq!(snap[0].request, "req 3");
        assert_eq!(snap[3].request, "req 6");
        assert!(snap[3].was_clarification);
    }
}

#[cfg(test)]
mod session_tests {
    use super::*;

    #[test]
    fn desk_reopen_resets_only_idle_modes_and_never_interrupts_recording() {
        for mode in [
            VoiceMode::Action,
            VoiceMode::Research,
            VoiceMode::ComputerUse,
        ] {
            assert!(should_reset_to_dictate(
                "studio",
                DictationPhase::Idle,
                mode
            ));
            assert!(should_reset_to_dictate(
                "studio",
                DictationPhase::Error,
                mode
            ));
            assert!(!should_reset_to_dictate(
                "studio",
                DictationPhase::Recording,
                mode
            ));
            assert!(!should_reset_to_dictate(
                "studio",
                DictationPhase::Refining,
                mode
            ));
            assert!(!should_reset_to_dictate(
                "control",
                DictationPhase::Idle,
                mode
            ));
        }
    }

    #[test]
    fn fresh_launch_always_dictates_and_preserves_preferences() {
        for active_mode in [
            VoiceMode::Dictate,
            VoiceMode::Research,
            VoiceMode::Action,
            VoiceMode::ComputerUse,
        ] {
            let saved = AppSettings {
                active_mode,
                hotkey: "Alt+D".into(),
                ..Default::default()
            };
            let mut expected = saved.clone();
            expected.active_mode = VoiceMode::Dictate;
            assert!(
                serde_json::to_value(session_settings(saved)).unwrap()
                    == serde_json::to_value(expected).unwrap()
            );
        }
    }
}
