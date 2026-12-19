use serde::Serialize;
#[cfg(desktop)]
use tauri::Manager;
use tauri::{AppHandle, State};

use crate::controller::{self, AppState, DictationStatus, WorkspaceSnapshot};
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
    pub app_name: String,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub process_id: u32,
    pub uptime_ms: u64,
    pub autostart_enabled: bool,
    pub settings: AppSettings,
    pub vault: VaultStatus,
    pub status: DictationStatus,
    pub workspace: WorkspaceSnapshot,
    pub available_gemini_models: Vec<String>,
    pub available_groq_models: Vec<String>,
    pub available_hotkeys: Vec<String>,
}

#[tauri::command]
pub fn get_bootstrap(app: AppHandle, state: State<'_, AppState>) -> BootstrapPayload {
    let pkg = app.package_info();
    let autostart_enabled = autostart::is_enabled().unwrap_or_else(|err| {
        eprintln!("[decibeat] {err}");
        false
    });
    BootstrapPayload {
        app_name: pkg.name.clone(),
        version: pkg.version.to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        process_id: std::process::id(),
        uptime_ms: state.uptime_ms(),
        autostart_enabled,
        settings: state.get_settings(),
        vault: vault::status(),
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

    if saved.hotkey != prev.hotkey {
        win32_ops::rebind_hotkey(&saved.hotkey);
    }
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
pub fn save_api_keys(provider: String, raw_keys: String) -> Result<VaultStatus, String> {
    match provider.as_str() {
        "gemini" => {
            vault::save_gemini_keys(&raw_keys)?;
        }
        "groq" => {
            vault::save_groq_keys(&raw_keys)?;
        }
        other => return Err(format!("Unsupported provider vault: {other}")),
    }
    Ok(vault::status())
}

#[tauri::command]
pub fn clear_api_keys(provider: String) -> Result<VaultStatus, String> {
    match provider.as_str() {
        "gemini" => vault::clear_gemini_keys()?,
        "groq" => vault::clear_groq_keys()?,
        other => return Err(format!("Unsupported provider vault: {other}")),
    }
    Ok(vault::status())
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
            Ok(providers::test_gemini_connection(&client, &keys, source, &cfg.primary_model).await)
        }
        "groq" => {
            let (keys, source) = vault::load_groq_keys_with_source()?;
            Ok(providers::test_groq_connection(&client, &keys, source, &cfg.groq_model).await)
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
