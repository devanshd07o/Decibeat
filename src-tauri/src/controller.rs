//! Central dictation lifecycle & workspace coordinator shared by IPC, hotkey, tray, and Beat Orb.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::audio::{AudioMeter, RecordingSession};
use crate::overlay::{self, OverlayMode};
use crate::providers;
use crate::settings::{self, AppSettings};
use crate::storage::{
    self, AppStyleProfile, HistoryEntry, SnippetRule, UsageStats, WorkspaceData, MAX_HISTORY_ITEMS,
};
use crate::vault;
use crate::win32_ops::{self, TargetWindow};

pub const EVENT_STATUS: &str = "decibeat://status";
pub const EVENT_WORKSPACE: &str = "decibeat://workspace";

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
    pub stats: UsageStats,
}

struct ActiveSession {
    recording: RecordingSession,
    target_window: Option<TargetWindow>,
    matched_style_name: Option<String>,
    matched_style_instruction: Option<String>,
    started_at: Instant,
}

/// Keeps only the most recent failed dictation WAV in memory for 1-click retry.
/// Never written to disk; automatically cleared on success, new recording, discard, or exit.
struct FailedAudio {
    wav_bytes: Vec<u8>,
    duration_ms: u64,
    target_window: Option<TargetWindow>,
    style_name: String,
    style_instruction: Option<String>,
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
    phase: Mutex<DictationPhase>,
    last_error: Mutex<Option<String>>,
}

impl AppState {
    pub fn new() -> Self {
        let mut workspace = storage::load_workspace();
        workspace.pets.import_days(&workspace.history);
        workspace.pets.sync();
        Self {
            started_at: Instant::now(),
            quit_requested: AtomicBool::new(false),
            meter: AudioMeter::new(),
            http_client: providers::build_shared_client(),
            settings: Mutex::new(settings::load_settings()),
            workspace: Mutex::new(workspace),
            active: Mutex::new(None),
            last_failed_audio: Mutex::new(None),
            phase: Mutex::new(DictationPhase::Idle),
            last_error: Mutex::new(None),
        }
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
        let clean = updated.sanitize();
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
                stats: storage::compute_stats(&g.history),
                history: g.history.iter().cloned().collect(),
                snippets: g.snippets.clone(),
                styles: g.styles.clone(),
            },
            Err(_) => WorkspaceSnapshot {
                pets: Default::default(),
                history: Vec::new(),
                snippets: Vec::new(),
                styles: Vec::new(),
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
            stats: storage::compute_stats(&guard.history),
            history: guard.history.iter().cloned().collect(),
            snippets: guard.snippets.clone(),
            styles: guard.styles.clone(),
        })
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

pub fn toggle_dictation(app: &AppHandle) {
    let phase = app
        .state::<AppState>()
        .phase
        .lock()
        .map(|g| *g)
        .unwrap_or(DictationPhase::Idle);

    match phase {
        DictationPhase::Idle | DictationPhase::Error => {
            if let Err(err) = start_dictation(app) {
                set_error(app, err);
            }
        }
        DictationPhase::Recording => stop_and_process(app.clone()),
        DictationPhase::Refining => {}
    }
}

pub fn start_dictation(app: &AppHandle) -> Result<(), String> {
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

    if let Ok(mut guard) = state.active.lock() {
        *guard = Some(ActiveSession {
            recording,
            target_window,
            matched_style_name,
            matched_style_instruction,
            started_at: Instant::now(),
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
    let target_window = session.target_window;
    let style_name = session.matched_style_name.unwrap_or_default();
    let style_instruction = session.matched_style_instruction;
    let snippets = state
        .workspace
        .lock()
        .map(|w| w.snippets.clone())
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

        let failed_payload = FailedAudio {
            wav_bytes: audio.wav_bytes,
            duration_ms: audio.duration_ms,
            target_window,
            style_name,
            style_instruction,
        };
        process_audio_payload(app, client, cfg, snippets, failed_payload).await;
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
    let snippets = state
        .workspace
        .lock()
        .map(|w| w.snippets.clone())
        .unwrap_or_default();

    tauri::async_runtime::spawn(async move {
        process_audio_payload(app, client, cfg, snippets, payload).await;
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
    payload: FailedAudio,
) {
    let gemini_keys = vault::load_gemini_keys_with_source()
        .map(|(k, _)| k)
        .unwrap_or_default();
    let groq_keys = vault::load_groq_keys_with_source()
        .map(|(k, _)| k)
        .unwrap_or_default();

    let result = providers::transcribe_and_refine(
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
    )
    .await;

    match result {
        Ok(tx) => {
            let st = app.state::<AppState>();
            if let Ok(mut guard) = st.last_failed_audio.lock() {
                *guard = None;
            }
            let final_text = storage::apply_snippets(&tx.refined_text, &snippets);
            if final_text.trim().is_empty() {
                st.set_phase(DictationPhase::Idle, None);
                overlay::set_mode(OverlayMode::Idle);
                emit_status(&app);
                return;
            }

            let mut pasted = false;
            if cfg.auto_paste {
                let text_to_paste = final_text.clone();
                let tgt = payload.target_window.clone();
                let paste_res = tokio::task::spawn_blocking(move || {
                    win32_ops::inject_text(&text_to_paste, tgt.as_ref())
                })
                .await;
                match paste_res {
                    Ok(Ok(confirmed)) => pasted = confirmed,
                    Ok(Err(err)) => eprintln!("[decibeat] Paste warning: {err}"),
                    Err(err) => eprintln!("[decibeat] Paste task join error: {err}"),
                }
            }

            let target_app = payload
                .target_window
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
                w.pets.earn(unix_timestamp_ms(), false);
                w.history.push_front(HistoryEntry {
                    id,
                    timestamp_ms: unix_timestamp_ms(),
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

            st.set_phase(DictationPhase::Idle, None);
            overlay::set_mode(if pasted {
                OverlayMode::Done
            } else {
                OverlayMode::Idle
            });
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
