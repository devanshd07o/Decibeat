#[cfg(desktop)]
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindowBuilder};

pub mod audio;
pub mod autostart;
pub mod controller;
mod ipc;
pub mod overlay;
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

    let window = WebviewWindowBuilder::from_config(app, &window_config)
        .map_err(|err| format!("Failed to prepare main window builder: {err}"))?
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
                        overlay::OverlayAction::OpenDashboard => {
                            if let Err(err) = open_or_create_main_window(&overlay_app) {
                                eprintln!("[decibeat] {err}");
                            }
                            let _ = overlay_app.emit("decibeat://navigate", "studio");
                        }
                        overlay::OverlayAction::OpenSettings => {
                            if let Err(err) = open_or_create_main_window(&overlay_app) {
                                eprintln!("[decibeat] {err}");
                            }
                            let _ = overlay_app.emit("decibeat://navigate", "engine");
                        }
                        overlay::OverlayAction::FutureMode => {
                            if let Err(err) = open_or_create_main_window(&overlay_app) {
                                eprintln!("[decibeat] {err}");
                            }
                            let _ = overlay_app.emit("decibeat://navigate", "insights");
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

                // Native global hotkey listener thread.
                let hotkey_app = handle.clone();
                if let Err(err) = win32_ops::spawn_hotkey_listener(cfg.hotkey, move || {
                    controller::toggle_dictation(&hotkey_app);
                }) {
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
            ipc::save_settings,
            ipc::save_api_keys,
            ipc::test_api_connection,
            ipc::clear_api_keys,
            ipc::toggle_dictation,
            ipc::cancel_dictation,
            ipc::retry_last_dictation,
            ipc::discard_failed_audio,
            ipc::set_history_dismissed,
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
