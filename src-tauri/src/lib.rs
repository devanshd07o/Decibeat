#[cfg(desktop)]
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindowBuilder};

pub mod audio;
pub mod autostart;
mod companion;
pub mod computer_use;
pub mod controller;
mod ipc;
pub mod models;
pub mod overlay;
pub mod pets;
pub mod providers;
pub mod settings;
pub mod storage;
#[cfg(desktop)]
mod tray;
pub mod vault;
pub mod win32_ops;

pub const MAIN_WINDOW_LABEL: &str = "main";

#[cfg(desktop)]
pub fn open_or_create_main_window(app: &AppHandle) -> Result<(), String> {
    show_dashboard(app, "studio")
}

#[cfg(desktop)]
fn show_dashboard(app: &AppHandle, section: &str) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        window
            .unminimize()
            .map_err(|err| format!("Failed to unminimize main window: {err}"))?;
        window
            .show()
            .map_err(|err| format!("Failed to show main window: {err}"))?;
        window
            .set_focus()
            .map_err(|err| format!("Failed to focus main window: {err}"))?;
        return Ok(());
    }

    let window_config = app
        .config()
        .app
        .windows
        .iter()
        .find(|cfg| cfg.label == MAIN_WINDOW_LABEL)
        .cloned()
        .ok_or_else(|| "Main window configuration not found in tauri.conf.json".to_string())?;

    let mut builder = WebviewWindowBuilder::from_config(app, &window_config)
        .map_err(|err| format!("Failed to prepare main window builder: {err}"))?;
    let section_json = serde_json::to_string(section).unwrap_or_else(|_| "\"studio\"".to_string());
    builder = builder.initialization_script(format!("window.__decibeatView = {section_json}"));
    let window = builder
        .build()
        .map_err(|err| format!("Failed to create main window: {err}"))?;

    window
        .set_focus()
        .map_err(|err| format!("Failed to focus recreated main window: {err}"))?;

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _instance_guard = match win32_ops::acquire_single_instance() {
        Some(guard) => guard,
        None => {
            win32_ops::signal_existing_instance_to_open();
            return;
        }
    };

    let app = tauri::Builder::default()
        .manage(controller::AppState::new())
        .setup(|app| {
            #[cfg(desktop)]
            {
                let handle = app.handle().clone();
                tray::setup_tray(&handle)?;

                let state = handle.state::<controller::AppState>();
                let cfg = state.get_settings();
                let caps = state.compute_capabilities();
                overlay::set_pet_size(cfg.pet_size);
                overlay::set_switcher_state(
                    cfg.active_mode,
                    caps.action_mode_ready,
                    caps.computer_use_ready,
                    cfg.language_mode,
                );

                // Native Win32 3D Liquid-Jelly Edge Bump / Capsule handle (~2 MB RAM, 0 WebView2).
                let overlay_app = handle.clone();
                if let Err(err) = overlay::spawn_overlay(
                    state.meter.clone(),
                    cfg.overlay_enabled,
                    cfg.handle_style,
                    cfg.handle_edge,
                    cfg.auto_hide_fullscreen,
                    (cfg.overlay_x, cfg.overlay_y),
                    move |action| match action {
                        overlay::OverlayAction::ToggleRecord => {
                            controller::toggle_dictation(&overlay_app);
                        }
                        overlay::OverlayAction::StopRecord => {
                            controller::stop_and_process(overlay_app.clone());
                        }
                        overlay::OverlayAction::CancelRecord => {
                            controller::cancel_dictation(&overlay_app);
                        }
                        overlay::OverlayAction::Navigate(section) => {
                            if let Err(err) = show_dashboard(&overlay_app, section) {
                                eprintln!("[decibeat] {err}");
                            }
                            let _ = overlay_app.emit("decibeat://navigate", section);
                        }
                        overlay::OverlayAction::SetMode(mode) => {
                            controller::set_voice_mode(&overlay_app, mode);
                        }
                        overlay::OverlayAction::CycleLanguage => {
                            controller::cycle_language_mode(&overlay_app);
                        }
                        overlay::OverlayAction::Moved(x, y) => {
                            overlay_app
                                .state::<controller::AppState>()
                                .update_overlay_position(x, y);
                        }
                        overlay::OverlayAction::EdgeChanged(edge, x, y) => {
                            overlay_app
                                .state::<controller::AppState>()
                                .update_overlay_edge(edge, x, y);
                        }
                    },
                ) {
                    eprintln!("[decibeat] {err}");
                }

                // Native global hotkey listener thread (refined, raw, language, mode switch).
                let hotkey_app = handle.clone();
                let bindings = win32_ops::HotkeyBindings {
                    refined: cfg.hotkey.clone(),
                    raw: cfg.raw_hotkey.clone(),
                    toggle_lang: cfg.toggle_lang_hotkey.clone(),
                    cycle_lang: cfg.cycle_lang_hotkey.clone(),
                    mode_dictate: cfg.mode_dictate_hotkey.clone(),
                    mode_action: cfg.mode_action_hotkey.clone(),
                    mode_control: cfg.mode_control_hotkey.clone(),
                };
                if let Err(err) =
                    win32_ops::spawn_hotkey_listener(bindings, move |action| match action {
                        win32_ops::HotkeyAction::DictateRefined => {
                            controller::toggle_dictation_mode(&hotkey_app, false);
                        }
                        win32_ops::HotkeyAction::DictateRaw => {
                            controller::toggle_dictation_mode(&hotkey_app, true);
                        }
                        win32_ops::HotkeyAction::ToggleEnglishHinglish => {
                            controller::toggle_english_hinglish(&hotkey_app);
                        }
                        win32_ops::HotkeyAction::CycleLanguage => {
                            controller::cycle_language_mode(&hotkey_app);
                        }
                        win32_ops::HotkeyAction::ModeDictate => {
                            controller::set_voice_mode(&hotkey_app, settings::VoiceMode::Dictate);
                        }
                        win32_ops::HotkeyAction::ModeAction => {
                            controller::set_voice_mode(&hotkey_app, settings::VoiceMode::Action);
                        }
                        win32_ops::HotkeyAction::ModeControl => {
                            controller::set_voice_mode(
                                &hotkey_app,
                                settings::VoiceMode::ComputerUse,
                            );
                        }
                    })
                {
                    eprintln!("[decibeat] {err}");
                }

                if !autostart::started_in_background() {
                    if let Err(err) = open_or_create_main_window(&handle) {
                        return Err(std::io::Error::other(err).into());
                    }
                }
            }
            let _ = app;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ipc::get_bootstrap,
            models::refresh_models,
            models::test_writer,
            ipc::save_settings,
            ipc::save_api_keys,
            ipc::test_api_connection,
            ipc::clear_api_keys,
            ipc::save_profile,
            ipc::confirm_control_plan,
            ipc::cancel_control_plan,
            ipc::toggle_dictation,
            ipc::cancel_dictation,
            ipc::retry_last_dictation,
            ipc::discard_failed_audio,
            ipc::set_history_dismissed,
            ipc::delete_capture,
            ipc::pet_action,
            ipc::clear_history,
            ipc::add_snippet,
            ipc::delete_snippet,
            ipc::upsert_style,
            ipc::delete_style,
            ipc::set_autostart_enabled,
            ipc::close_to_tray,
            ipc::quit_app,
        ])
        .build(tauri::generate_context!())
        .expect("Failed to build Decibeat Tauri application");

    app.run(|app_handle, event| {
        #[cfg(desktop)]
        if let RunEvent::ExitRequested { api, code, .. } = event {
            let state = app_handle.state::<controller::AppState>();
            if code.is_none() && !state.is_quitting() {
                api.prevent_exit();
            }
        }
        #[cfg(not(desktop))]
        let _ = (app_handle, event);
    });
}
