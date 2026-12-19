use std::sync::Mutex;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::controller::{self, AppState};
use crate::overlay;
use crate::{autostart, open_or_create_main_window};

const TRAY_ID: &str = "decibeat-tray";
const MENU_OPEN_ID: &str = "open";
const MENU_TOGGLE_RECORD_ID: &str = "toggle_record";
const MENU_OVERLAY_ID: &str = "overlay_visible";
const MENU_AUTOSTART_ID: &str = "autostart";
const MENU_QUIT_ID: &str = "quit";

pub struct TrayMenuState {
    autostart_item: Mutex<Option<CheckMenuItem<Wry>>>,
    overlay_item: Mutex<Option<CheckMenuItem<Wry>>>,
}

impl TrayMenuState {
    pub fn set_autostart_checked(&self, checked: bool) {
        if let Ok(guard) = self.autostart_item.lock() {
            if let Some(item) = guard.as_ref() {
                if let Err(err) = item.set_checked(checked) {
                    eprintln!("[decibeat] Failed to update tray auto-start checkmark: {err}");
                }
            }
        }
    }

    pub fn set_overlay_checked(&self, checked: bool) {
        if let Ok(guard) = self.overlay_item.lock() {
            if let Some(item) = guard.as_ref() {
                if let Err(err) = item.set_checked(checked) {
                    eprintln!("[decibeat] Failed to update tray Beat Orb checkmark: {err}");
                }
            }
        }
    }
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let initial_autostart = autostart::is_enabled().unwrap_or_else(|err| {
        eprintln!("[decibeat] {err}");
        false
    });
    let initial_overlay = app.state::<AppState>().get_settings().overlay_enabled;

    let open_item = MenuItem::with_id(app, MENU_OPEN_ID, "Open Decibeat", true, None::<&str>)?;
    let record_item = MenuItem::with_id(
        app,
        MENU_TOGGLE_RECORD_ID,
        "Start / Stop Dictation",
        true,
        None::<&str>,
    )?;
    let overlay_item = CheckMenuItem::with_id(
        app,
        MENU_OVERLAY_ID,
        "Show Edge Handle",
        true,
        initial_overlay,
        None::<&str>,
    )?;
    let autostart_item = CheckMenuItem::with_id(
        app,
        MENU_AUTOSTART_ID,
        "Start with Windows",
        true,
        initial_autostart,
        None::<&str>,
    )?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT_ID, "Quit Decibeat", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open_item,
            &record_item,
            &separator,
            &overlay_item,
            &autostart_item,
            &separator,
            &quit_item,
        ],
    )?;

    app.manage(TrayMenuState {
        autostart_item: Mutex::new(Some(autostart_item)),
        overlay_item: Mutex::new(Some(overlay_item)),
    });

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Decibeat — Voice Dictation")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            MENU_OPEN_ID => {
                if let Err(err) = open_or_create_main_window(app) {
                    eprintln!("[decibeat] {err}");
                }
            }
            MENU_TOGGLE_RECORD_ID => {
                controller::toggle_dictation(app);
            }
            MENU_OVERLAY_ID => {
                let state = app.state::<AppState>();
                let mut cfg = state.get_settings();
                cfg.overlay_enabled = !cfg.overlay_enabled;
                if let Ok(saved) = state.update_settings(cfg) {
                    overlay::set_visible(saved.overlay_enabled);
                    app.state::<TrayMenuState>()
                        .set_overlay_checked(saved.overlay_enabled);
                }
            }
            MENU_AUTOSTART_ID => {
                let current = autostart::is_enabled().unwrap_or(false);
                let next = !current;
                match autostart::set_enabled(next) {
                    Ok(()) => {
                        app.state::<TrayMenuState>().set_autostart_checked(next);
                    }
                    Err(err) => {
                        eprintln!("[decibeat] {err}");
                        app.state::<TrayMenuState>().set_autostart_checked(current);
                    }
                }
            }
            MENU_QUIT_ID => {
                let state = app.state::<AppState>();
                state.request_quit();
                crate::win32_ops::stop_hotkey_listener();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Err(err) = open_or_create_main_window(tray.app_handle()) {
                    eprintln!("[decibeat] {err}");
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}
