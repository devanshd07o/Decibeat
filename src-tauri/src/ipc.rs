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
    pub auth: crate::auth::AuthStatus,
    pub available_gemini_models: Vec<String>,
    pub available_groq_models: Vec<String>,
    pub available_speech_models: Vec<String>,
    pub available_hotkeys: Vec<String>,
    pub hotkey_conflicts: Vec<String>,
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
        auth: crate::auth::status(),
        available_gemini_models: ALLOWED_GEMINI_MODELS
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        available_groq_models: ALLOWED_GROQ_MODELS
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        hotkey_conflicts: win32_ops::hotkey_conflicts(),
        available_hotkeys: ALLOWED_HOTKEYS.iter().map(|s| (*s).to_string()).collect(),
        available_speech_models: crate::settings::GROQ_SPEECH_MODELS
            .iter()
            .map(|s| s.to_string())
            .collect(),
        taskbar_edge: overlay::taskbar_edge(),
    }
}

#[tauri::command]
pub fn get_hotkey_conflicts() -> Vec<String> {
    win32_ops::hotkey_conflicts()
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let prev = state.get_settings();
    let old_keys = win32_ops::HotkeyBindings::from(&prev);
    let requested = win32_ops::HotkeyBindings::from(&settings);
    let changing = requested != old_keys;
    if changing {
        if requested != win32_ops::HotkeyBindings::from(&settings.clone().sanitize()) {
            return Err("Choose a different shortcut for each action.".into());
        }
        win32_ops::rebind_hotkeys(requested)?;
    }
    let saved = state.update_settings(settings).inspect_err(|_| {
        if changing {
            let _ = win32_ops::rebind_hotkeys(old_keys);
        }
    })?;

    overlay::set_pet_size(saved.pet_size);
    if saved.pet_size != prev.pet_size {
        overlay::refresh();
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
pub async fn save_api_keys(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: crate::models::Provider,
    raw_keys: String,
) -> Result<VaultStatus, String> {
    if provider == crate::models::Provider::Gemini {
        let keys = vault::parse_api_keys(&raw_keys);
        if keys.is_empty() {
            return Err("Paste your Gemini API key.".into());
        }
        let model = state.get_settings().primary_model;
        let result =
            providers::test_connection(&state.http_client, &keys, "input", &model, "gemini").await;
        if !result.ok {
            return Err(result.message);
        }
    }
    vault::save_provider(provider, &raw_keys)?;
    controller::emit_capabilities(&app);
    Ok(vault::status())
}

#[tauri::command]
pub fn get_key_status() -> VaultStatus {
    vault::status()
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
pub fn upsert_note(
    state: State<'_, AppState>,
    id: Option<u64>,
    title: String,
    body: String,
    tags: Vec<String>,
    pinned: bool,
) -> Result<WorkspaceSnapshot, String> {
    state.upsert_note(id, title, body, tags, pinned)
}

#[tauri::command]
pub fn toggle_note_pin(state: State<'_, AppState>, id: u64) -> Result<WorkspaceSnapshot, String> {
    state.toggle_note_pin(id)
}

#[tauri::command]
pub fn delete_note(state: State<'_, AppState>, id: u64) -> Result<WorkspaceSnapshot, String> {
    state.delete_note(id)
}

#[tauri::command]
pub fn search_installed_apps(
    query: String,
) -> Result<Vec<crate::computer_use::apps::DiscoveredApp>, String> {
    if !crate::auth::is_signed_in() {
        return Err("Sign in to Control to search apps.".into());
    }
    Ok(crate::computer_use::apps::search_installed_apps(&query, 24))
}

#[tauri::command]
pub fn add_custom_app(
    state: State<'_, AppState>,
    name: String,
    alias: String,
    target: String,
    category: String,
) -> Result<WorkspaceSnapshot, String> {
    state.add_custom_app(name, alias, target, category)
}

#[tauri::command]
pub fn delete_custom_app(state: State<'_, AppState>, id: u64) -> Result<WorkspaceSnapshot, String> {
    state.delete_custom_app(id)
}

#[tauri::command]
pub fn launch_custom_app(state: State<'_, AppState>, id: u64) -> Result<String, String> {
    state.launch_custom_app(id)
}

#[tauri::command]
pub fn auth_status() -> crate::auth::AuthStatus {
    crate::auth::status()
}

#[tauri::command]
pub async fn auth_sign_in(app: AppHandle) -> Result<crate::auth::AuthStatus, String> {
    let st = crate::auth::sign_in().await?;
    #[cfg(desktop)]
    {
        use tauri::Emitter;
        let _ = crate::show_dashboard(&app, "control");
        let _ = app.emit("decibeat://navigate", "control");
    }
    controller::emit_auth(&app, st.clone());
    controller::emit_capabilities(&app);
    Ok(st)
}

#[tauri::command]
pub fn recent_control_drafts(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let mut memory = state
        .control_memory
        .lock()
        .map_err(|_| "Control memory unavailable.")?;
    let session = crate::auth::control_session().ok_or("Sign in to Control first.")?;
    let current = memory.current(session);
    let drafts: Vec<_> = current
        .drafts
        .iter()
        .rev()
        .filter(|(draft, _, _)| !draft.was_clarification)
        .map(|(draft, _, _)| &draft.reply)
        .collect();
    Ok(serde_json::json!({"drafts":drafts,"suggestion":current.pending_question()}))
}

#[tauri::command]
pub fn forget_control_memory(state: State<'_, AppState>) -> Result<(), String> {
    *state
        .control_memory
        .lock()
        .map_err(|_| "Control memory unavailable.")? = Default::default();
    Ok(())
}

#[tauri::command]
pub fn auth_sign_out(app: AppHandle) -> crate::auth::AuthStatus {
    let st = crate::auth::sign_out();
    controller::clear_pending_control(&app);
    let state = app.state::<AppState>();
    if let Ok(mut memory) = state.control_memory.lock() {
        *memory = Default::default();
    }
    if let Some(cfg) = state.reconcile_active_mode() {
        controller::emit_settings(&app, cfg);
    }
    controller::emit_auth(&app, st.clone());
    controller::emit_capabilities(&app);
    st
}

#[tauri::command]
pub async fn ask_decibeat_help(
    state: State<'_, AppState>,
    question: String,
) -> Result<crate::help_guide::HelpChatReply, String> {
    let cleaned = crate::help_guide::sanitize_question(&question)?;
    let cfg = state.get_settings();
    if !cfg.groq_enabled {
        return Err(
            "Groq is turned off. Turn on Use Groq in Settings → Voice services.".to_string(),
        );
    }
    let (keys, source) = vault::load_groq_keys_with_source()?;
    if source != "vault" || keys.is_empty() {
        return Err("No Groq key is configured. Add one in Settings → Voice services.".to_string());
    }
    let matched = crate::help_guide::select_topics(&cleaned);
    let cited_topics = matched.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
    let (system_prompt, user_text) = crate::help_guide::build_help_prompts(&cleaned, &matched);
    let client = state.http_client.clone();
    let (answer, model_used) = providers::groq_chat_completion(
        &client,
        &keys,
        &cfg.groq_model,
        &cfg.groq_fallback_model,
        &system_prompt,
        &user_text,
        0.2,
    )
    .await?;
    Ok(crate::help_guide::HelpChatReply {
        answer,
        model_used,
        guide_version: crate::help_guide::version().to_string(),
        cited_topics,
    })
}

#[tauri::command]
pub async fn open_decibeat_link(kind: String) -> Result<(), String> {
    let (url, check_head) = match kind.as_str() {
        "report" => ("https://github.com/devanshd07o/Decibeat/issues/new", false),
        "website" => ("https://devanshd07o.github.io/Decibeat/", true),
        "privacy" => ("https://devanshd07o.github.io/Decibeat/privacy.html", false),
        "terms" => ("https://devanshd07o.github.io/Decibeat/terms.html", false),
        "gemini_key" => ("https://aistudio.google.com/app/apikey", false),
        "groq_key" => ("https://console.groq.com/keys", false),
        _ => return Err("Unsupported link.".to_string()),
    };
    if check_head {
        let response = reqwest::Client::new()
            .head(url)
            .timeout(std::time::Duration::from_secs(5))
            .send()
            .await
            .map_err(|_| "Website unavailable.")?;
        if !response.status().is_success() {
            return Err("Website unavailable.".into());
        }
    }
    crate::computer_use::apps::launch_custom_target(url).map(|_| ())
}

#[tauri::command]
pub fn show_main_window(app: AppHandle) -> Result<(), String> {
    #[cfg(desktop)]
    {
        if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
            if !window.is_visible().unwrap_or(false) {
                window
                    .show()
                    .map_err(|err| format!("Failed to show main window: {err}"))?;
                let _ = window.set_focus();
            }
        }
        Ok(())
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        Ok(())
    }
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
