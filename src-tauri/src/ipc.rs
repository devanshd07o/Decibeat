use serde::Serialize;
#[cfg(desktop)]
use tauri::Manager;
use tauri::{AppHandle, State};

use crate::controller::{self, AppState, Capabilities, DictationStatus, WorkspaceSnapshot};
use crate::overlay;
use crate::providers::{self, ConnectionTestResult};
use crate::settings::{AppSettings, ALLOWED_GEMINI_MODELS, ALLOWED_GROQ_MODELS, ALLOWED_HOTKEYS};
use crate::vault::{self, VaultStatus};
use crate::{autostart, win32_ops};
#[cfg(desktop)]
use crate::{tray::TrayMenuState, MAIN_WINDOW_LABEL};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub catalog: crate::models::Catalog,
    pub app_name: String,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub process_id: u32,
    pub uptime_ms: u64,
    pub autostart_enabled: bool,
    pub settings: AppSettings,
    pub vault: VaultStatus,
    pub capabilities: Capabilities,
    pub status: DictationStatus,
    pub workspace: WorkspaceSnapshot,
    pub available_gemini_models: Vec<String>,
    pub available_groq_models: Vec<String>,
    pub available_speech_models: Vec<String>,
    pub available_hotkeys: Vec<String>,
    pub taskbar_edge: Option<crate::settings::HandleEdge>,
}

#[tauri::command]
pub fn get_bootstrap(app: AppHandle, state: State<'_, AppState>) -> BootstrapPayload {
    let pkg = app.package_info();
    let autostart_enabled = autostart::is_enabled().unwrap_or_else(|err| {
        eprintln!("[decibeat] {err}");
        false
    });
    BootstrapPayload {
        catalog: crate::models::catalog(),
        app_name: pkg.name.clone(),
        version: pkg.version.to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        process_id: std::process::id(),
        uptime_ms: state.uptime_ms(),
        autostart_enabled,
        settings: state.get_settings(),
        vault: vault::status(),
        capabilities: state.compute_capabilities(),
        status: state.get_status(),
        workspace: state.workspace_snapshot(),
        available_gemini_models: ALLOWED_GEMINI_MODELS
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        available_groq_models: ALLOWED_GROQ_MODELS
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        available_hotkeys: ALLOWED_HOTKEYS.iter().map(|s| (*s).to_string()).collect(),
        available_speech_models: crate::settings::GROQ_SPEECH_MODELS
            .iter()
            .map(|s| s.to_string())
            .collect(),
        taskbar_edge: overlay::taskbar_edge(),
    }
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let prev = state.get_settings();
    let saved = state.update_settings(settings)?;

    overlay::set_pet_size(saved.pet_size);
    if saved.pet_size != prev.pet_size {
        overlay::refresh();
    }
    if saved.hotkey != prev.hotkey
        || saved.raw_hotkey != prev.raw_hotkey
        || saved.toggle_lang_hotkey != prev.toggle_lang_hotkey
        || saved.cycle_lang_hotkey != prev.cycle_lang_hotkey
        || saved.mode_dictate_hotkey != prev.mode_dictate_hotkey
        || saved.mode_action_hotkey != prev.mode_action_hotkey
        || saved.mode_control_hotkey != prev.mode_control_hotkey
    {
        win32_ops::rebind_hotkeys(win32_ops::HotkeyBindings {
            refined: saved.hotkey.clone(),
            raw: saved.raw_hotkey.clone(),
            toggle_lang: saved.toggle_lang_hotkey.clone(),
            cycle_lang: saved.cycle_lang_hotkey.clone(),
            mode_dictate: saved.mode_dictate_hotkey.clone(),
            mode_action: saved.mode_action_hotkey.clone(),
            mode_control: saved.mode_control_hotkey.clone(),
        });
    }
    controller::emit_capabilities(&app);
    if saved.overlay_enabled != prev.overlay_enabled {
        overlay::set_visible(saved.overlay_enabled);
        #[cfg(desktop)]
        if let Some(tray_state) = app.try_state::<TrayMenuState>() {
            tray_state.set_overlay_checked(saved.overlay_enabled);
        }
    }
    if saved.handle_style != prev.handle_style
        || saved.handle_edge != prev.handle_edge
        || saved.auto_hide_fullscreen != prev.auto_hide_fullscreen
    {
        overlay::set_config(
            saved.handle_style,
            saved.handle_edge,
            saved.auto_hide_fullscreen,
        );
    }
    #[cfg(not(desktop))]
    let _ = app;

    Ok(saved)
}

#[tauri::command]
pub fn save_api_keys(
    app: AppHandle,
    provider: crate::models::Provider,
    raw_keys: String,
) -> Result<VaultStatus, String> {
    vault::save_provider(provider, &raw_keys)?;
    controller::emit_capabilities(&app);
    Ok(vault::status())
}

#[tauri::command]
pub fn clear_api_keys(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: crate::models::Provider,
) -> Result<VaultStatus, String> {
    vault::clear_provider(provider)?;
    if let Some(updated) = state.reconcile_active_mode() {
        controller::emit_settings(&app, updated);
    }
    controller::emit_capabilities(&app);
    Ok(vault::status())
}

#[tauri::command]
pub fn save_profile(
    state: State<'_, AppState>,
    profile: crate::storage::PersonalProfile,
) -> Result<WorkspaceSnapshot, String> {
    state.save_profile(profile)
}

#[tauri::command]
pub fn confirm_control_plan(app: AppHandle) {
    controller::confirm_pending_control(app);
}

#[tauri::command]
pub fn cancel_control_plan(app: AppHandle) {
    controller::cancel_pending_control(&app);
}

#[tauri::command]
pub async fn test_api_connection(
    state: State<'_, AppState>,
    provider: String,
) -> Result<ConnectionTestResult, String> {
    let cfg = state.get_settings();
    let client = state.http_client.clone();
    match provider.as_str() {
        "gemini" => {
            let (keys, source) = vault::load_gemini_keys_with_source()?;
            Ok(
                providers::test_connection(&client, &keys, source, &cfg.primary_model, &provider)
                    .await,
            )
        }
        "groq" => {
            let (keys, source) = vault::load_groq_keys_with_source()?;
            Ok(
                providers::test_connection(&client, &keys, source, &cfg.groq_model, &provider)
                    .await,
            )
        }
        other => Err(format!("Unsupported provider: {other}")),
    }
}

#[tauri::command]
pub fn toggle_dictation(app: AppHandle) {
    controller::toggle_dictation(&app);
}

#[tauri::command]
pub fn cancel_dictation(app: AppHandle) {
    controller::cancel_dictation(&app);
}

#[tauri::command]
pub fn retry_last_dictation(app: AppHandle) {
    controller::retry_last_dictation(app);
}

#[tauri::command]
pub fn discard_failed_audio(app: AppHandle) {
    controller::discard_failed_audio(&app);
}

#[tauri::command]
pub fn set_history_dismissed(
    state: State<'_, AppState>,
    id: u64,
    dismissed: bool,
) -> Result<WorkspaceSnapshot, String> {
    state.set_history_dismissed(id, dismissed)
}

#[tauri::command]
pub fn pet_action(
    state: State<'_, AppState>,
    choice: Option<usize>,
) -> Result<crate::pets::Progress, String> {
    state.pet_action(choice)
}

#[tauri::command]
pub fn delete_capture(state: State<'_, AppState>, id: u64) -> Result<WorkspaceSnapshot, String> {
    state.delete_capture(id)
}

#[tauri::command]
pub fn clear_history(
    state: State<'_, AppState>,
    dismissed_only: bool,
) -> Result<WorkspaceSnapshot, String> {
    state.clear_history(dismissed_only)
}

#[tauri::command]
pub fn add_snippet(
    state: State<'_, AppState>,
    trigger: String,
    expansion: String,
) -> Result<WorkspaceSnapshot, String> {
    state.add_snippet(trigger, expansion)
}

#[tauri::command]
pub fn delete_snippet(state: State<'_, AppState>, id: u64) -> Result<WorkspaceSnapshot, String> {
    state.delete_snippet(id)
}

#[tauri::command]
pub fn upsert_style(
    state: State<'_, AppState>,
    id: Option<u64>,
    name: String,
    app_keywords: String,
    instruction: String,
    enabled: bool,
) -> Result<WorkspaceSnapshot, String> {
    state.upsert_style(id, name, app_keywords, instruction, enabled)
}

#[tauri::command]
pub fn delete_style(state: State<'_, AppState>, id: u64) -> Result<WorkspaceSnapshot, String> {
    state.delete_style(id)
}

#[tauri::command]
pub fn set_autostart_enabled(app: AppHandle, enabled: bool) -> Result<bool, String> {
    autostart::set_enabled(enabled)?;
    #[cfg(desktop)]
    if let Some(tray_state) = app.try_state::<TrayMenuState>() {
        tray_state.set_autostart_checked(enabled);
    }
    #[cfg(not(desktop))]
    let _ = app;
    Ok(enabled)
}

#[tauri::command]
pub fn close_to_tray(app: AppHandle) -> Result<(), String> {
    #[cfg(desktop)]
    {
        if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
            window
                .close()
                .map_err(|err| format!("Failed to close main window: {err}"))?;
        }
        Ok(())
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        Err("Close-to-tray lifecycle is only supported on desktop platforms".to_string())
    }
}

#[tauri::command]
pub fn quit_app(app: AppHandle, state: State<'_, AppState>) {
    state.request_quit();
    win32_ops::stop_hotkey_listener();
    app.exit(0);
}
