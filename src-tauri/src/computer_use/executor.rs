//! Shell-free native Win32 executor for validated Mode 3 `ControlAction` steps.
//! Never passes AI strings to `cmd.exe`, `powershell -Command`, or any shell interpreter.

use super::schema::ControlAction;

/// Structured result fed back to the Mode 3 multi-turn agent loop after every step.
#[derive(Debug, Clone)]
pub struct StepObservation {
    pub label: String,
    pub ok: bool,
    pub detail: String,
}

/// Tracks the target window across chained steps in a single plan so
/// `OpenApp -> TypeText` or `focus_app -> snap_left` stay locked onto the right app.
#[derive(Debug, Default, Clone)]
pub struct ExecutionContext {
    pub last_hwnd: Option<isize>,
}

/// Title substrings used to identify newly launched or existing app windows.
#[cfg(any(windows, test))]
fn app_window_hints(app_id: &str) -> &'static [&'static str] {
    match app_id {
        "calculator" => &["calculator", "calc"],
        "notepad" => &["notepad"],
        "paint" => &["paint"],
        "explorer" => &["file explorer", "explorer"],
        "settings" => &["settings"],
        "task_manager" => &["task manager"],
        "cmd" => &["command prompt", "cmd.exe"],
        "powershell" => &["powershell"],
        "terminal" => &["terminal", "powershell", "command prompt"],
        "vscode" => &["visual studio code"],
        "chrome" => &["chrome"],
        "edge" => &["edge"],
        "firefox" => &["firefox"],
        "brave" => &["brave"],
        "spotify" => &["spotify"],
        "discord" => &["discord"],
        "whatsapp" => &["whatsapp"],
        "telegram" => &["telegram"],
        "slack" => &["slack"],
        "word" => &["word"],
        "excel" => &["excel"],
        "powerpoint" => &["powerpoint"],
        "clock" => &["clock"],
        "store" => &["microsoft store"],
        "control_panel" => &["control panel"],
        "device_manager" => &["device manager"],
        "sound_mixer" => &["volume mixer"],
        "photos" => &["photos"],
        "camera" => &["camera"],
        _ => &[],
    }
}

fn title_matches_query(window_title: &str, needle: &str) -> bool {
    let title = window_title.to_ascii_lowercase();
    let q = needle.trim().to_ascii_lowercase();
    if q.is_empty() {
        return false;
    }
    if title.contains(&q) {
        return true;
    }
    let aliases: &[&str] = match q.as_str() {
        "vs code" | "vscode" => &["visual studio code"],
        "chrome" => &["google chrome"],
        "edge" => &["microsoft edge"],
        "explorer" => &["file explorer"],
        "calc" => &["calculator"],
        "cmd" => &["command prompt", "cmd.exe"],
        "terminal" => &["windows terminal", "powershell", "command prompt"],
        _ => &[],
    };
    aliases.iter().any(|alias| title.contains(alias))
}

#[cfg(windows)]
mod platform {
    use std::collections::HashSet;
    use std::thread;
    use std::time::{Duration, Instant};

    use windows::core::{BOOL, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Shutdown::LockWorkStation;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
        VK_BACK, VK_CONTROL, VK_D, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F10, VK_F11,
        VK_F12, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_HOME, VK_LEFT, VK_LWIN,
        VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MEDIA_STOP, VK_MENU,
        VK_NEXT, VK_OEM_2, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PRIOR,
        VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE,
        VK_VOLUME_UP,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsWindow, IsWindowVisible, PostMessageW, SetForegroundWindow,
        SetWindowPos, ShowWindow, SWP_NOZORDER, SWP_SHOWWINDOW, SW_MAXIMIZE, SW_MINIMIZE,
        SW_RESTORE, SW_SHOWNORMAL, WM_CLOSE,
    };

    use super::super::schema::{
        lookup_app, lookup_search_base, lookup_settings, percent_encode_query, validate_http_url,
        ControlAction,
    };
    use super::{app_window_hints, ExecutionContext};

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn shell_open(target: &str) -> Result<(), String> {
        let verb = to_wide("open");
        let file = to_wide(target);
        // SAFETY: Valid NUL-terminated UTF-16 strings passed to ShellExecuteW.
        // HINSTANCE > 32 indicates success per Win32 docs.
        let res = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(verb.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res.0 as isize) <= 32 {
            return Err("Could not open that app or link on this PC.".to_string());
        }
        Ok(())
    }

    fn map_vk(raw: &str) -> Result<VIRTUAL_KEY, String> {
        let up = raw.trim().to_ascii_uppercase();
        let vk = match up.as_str() {
            "CTRL" => VK_CONTROL,
            "SHIFT" => VK_SHIFT,
            "ALT" => VK_MENU,
            "WIN" => VK_LWIN,
            "TAB" => VK_TAB,
            "ENTER" => VK_RETURN,
            "ESC" => VK_ESCAPE,
            "SPACE" => VK_SPACE,
            "BACKSPACE" => VK_BACK,
            "DELETE" => VK_DELETE,
            "HOME" => VK_HOME,
            "END" => VK_END,
            "PAGEUP" => VK_PRIOR,
            "PAGEDOWN" => VK_NEXT,
            "UP" => VK_UP,
            "DOWN" => VK_DOWN,
            "LEFT" => VK_LEFT,
            "RIGHT" => VK_RIGHT,
            "PLUS" => VK_OEM_PLUS,
            "MINUS" => VK_OEM_MINUS,
            "COMMA" => VK_OEM_COMMA,
            "PERIOD" => VK_OEM_PERIOD,
            "SLASH" => VK_OEM_2,
            "F1" => VK_F1,
            "F2" => VK_F2,
            "F3" => VK_F3,
            "F4" => VK_F4,
            "F5" => VK_F5,
            "F6" => VK_F6,
            "F7" => VK_F7,
            "F8" => VK_F8,
            "F9" => VK_F9,
            "F10" => VK_F10,
            "F11" => VK_F11,
            "F12" => VK_F12,
            s if s.len() == 1 => {
                let b = s.as_bytes()[0];
                if b.is_ascii_alphanumeric() {
                    VIRTUAL_KEY(u16::from(b))
                } else {
                    return Err(format!("Unsupported key: {up}"));
                }
            }
            _ => return Err(format!("Unsupported key: {up}")),
        };
        Ok(vk)
    }

    fn send_combo(keys: &[VIRTUAL_KEY]) -> Result<(), String> {
        let mut inputs = Vec::with_capacity(keys.len() * 2);
        let mk = |vk: VIRTUAL_KEY, flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        for &vk in keys {
            inputs.push(mk(vk, Default::default()));
        }
        for &vk in keys.iter().rev() {
            inputs.push(mk(vk, KEYEVENTF_KEYUP));
        }
        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent != inputs.len() as u32 {
            return Err("Could not send keyboard shortcut (target may be elevated).".to_string());
        }
        Ok(())
    }

    fn send_combo_repeat(keys: &[VIRTUAL_KEY], count: u8) -> Result<(), String> {
        let times = count.clamp(1, 10);
        for i in 0..times {
            send_combo(keys)?;
            if i + 1 < times {
                thread::sleep(Duration::from_millis(45));
            }
        }
        Ok(())
    }

    fn send_single_vk_repeat(vk: VIRTUAL_KEY, count: u8) -> Result<(), String> {
        send_combo_repeat(&[vk], count)
    }

    fn active_work_rect(hwnd: HWND) -> Option<RECT> {
        let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        if hmon.0.is_null() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe { GetMonitorInfoW(hmon, &mut info).as_bool() }.then_some(info.rcWork)
    }

    struct EnumState {
        self_pid: u32,
        titles: Vec<(HWND, String)>,
    }

    unsafe extern "system" fn enum_windows_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let state = &mut *(lparam.0 as *mut EnumState);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == state.self_pid {
            return BOOL(1);
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return BOOL(1);
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        let title = String::from_utf16_lossy(&buf[..copied.max(0) as usize]);
        if !title.trim().is_empty() && state.titles.len() < 24 {
            state.titles.push((hwnd, title));
        }
        BOOL(1)
    }

    fn enumerate_external_windows() -> Vec<(HWND, String)> {
        let mut st = EnumState {
            self_pid: std::process::id(),
            titles: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(Some(enum_windows_cb), LPARAM(&mut st as *mut _ as isize));
        }
        st.titles
    }

    pub fn list_open_window_titles() -> Vec<String> {
        enumerate_external_windows()
            .into_iter()
            .map(|(_, title)| title)
            .collect()
    }

    fn window_title(hwnd: HWND) -> String {
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = unsafe { GetWindowTextW(hwnd, &mut buf) };
        String::from_utf16_lossy(&buf[..copied.max(0) as usize])
    }

    fn is_valid_external_hwnd(raw: isize) -> Option<HWND> {
        let hwnd = HWND(raw as *mut std::ffi::c_void);
        if hwnd.0.is_null() {
            return None;
        }
        let valid = unsafe { IsWindow(Some(hwnd)).as_bool() };
        (valid && crate::win32_ops::is_external_window(raw)).then_some(hwnd)
    }

    fn bring_to_front(hwnd: HWND) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
        }
    }

    fn wait_for_launched_window(
        before: &HashSet<isize>,
        hints: &[&str],
        timeout_ms: u64,
    ) -> Option<HWND> {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        loop {
            let wins = enumerate_external_windows();
            // 1. Prefer a brand-new window matching app hints.
            if let Some((hwnd, _)) = wins.iter().find(|(h, title)| {
                let low = title.to_ascii_lowercase();
                !before.contains(&(h.0 as isize)) && hints.iter().any(|k| low.contains(k))
            }) {
                return Some(*hwnd);
            }
            // 2. Otherwise accept any brand-new external window after a short settle.
            if let Some((hwnd, _)) = wins.iter().find(|(h, _)| !before.contains(&(h.0 as isize))) {
                if !hints.is_empty() {
                    thread::sleep(Duration::from_millis(60));
                }
                return Some(*hwnd);
            }
            // 3. Single-instance apps (e.g. Notepad/Chrome/Settings) may reuse an existing window.
            if !hints.is_empty() && Instant::now() + Duration::from_millis(800) >= deadline {
                if let Some((hwnd, _)) = wins.iter().find(|(_, title)| {
                    let low = title.to_ascii_lowercase();
                    hints.iter().any(|k| low.contains(k))
                }) {
                    return Some(*hwnd);
                }
            }
            if Instant::now() >= deadline {
                return None;
            }
            thread::sleep(Duration::from_millis(80));
        }
    }

    fn find_window_by_title(target_title: &str) -> Option<HWND> {
        let needle = target_title.trim();
        if needle.is_empty() {
            return None;
        }
        enumerate_external_windows()
            .into_iter()
            .find(|(_, title)| super::title_matches_query(title, needle))
            .map(|(hwnd, _)| hwnd)
    }

    fn resolve_target_hwnd(
        op: &str,
        target_title: Option<&str>,
        ctx: &ExecutionContext,
    ) -> Result<HWND, String> {
        if let Some(title) = target_title.filter(|t| !t.trim().is_empty()) {
            return find_window_by_title(title)
                .ok_or_else(|| format!("No open window matching '{}'.", title.trim()));
        }
        // Destructive close without explicit title always hits the live foreground window.
        if op == "close_active" {
            let fg = unsafe { GetForegroundWindow() };
            if fg.0.is_null() {
                return Err("No active window found.".to_string());
            }
            return Ok(fg);
        }
        if let Some(last) = ctx.last_hwnd.and_then(is_valid_external_hwnd) {
            return Ok(last);
        }
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() {
            return Err("No active window found.".to_string());
        }
        Ok(fg)
    }

    fn execute_window_op(
        op: &str,
        target_title: Option<&str>,
        ctx: &mut ExecutionContext,
    ) -> Result<(), String> {
        match op {
            "desktop" => return send_combo(&[VK_LWIN, VK_D]),
            "switch_next" => return send_combo(&[VK_MENU, VK_TAB]),
            "switch_prev" => return send_combo(&[VK_MENU, VK_SHIFT, VK_TAB]),
            "focus_app" => {
                let needle = target_title.unwrap_or("").trim();
                if needle.is_empty() {
                    return Err("Missing target window title.".to_string());
                }
                let hwnd = find_window_by_title(needle).ok_or_else(|| {
                    format!("No open window matching '{}'.", needle.to_ascii_lowercase())
                })?;
                bring_to_front(hwnd);
                ctx.last_hwnd = Some(hwnd.0 as isize);
                thread::sleep(Duration::from_millis(80));
                return Ok(());
            }
            _ => {}
        }

        let hwnd = resolve_target_hwnd(op, target_title, ctx)?;
        match op {
            "minimize" => unsafe {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            },
            "maximize" => unsafe {
                let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                ctx.last_hwnd = Some(hwnd.0 as isize);
            },
            "restore" => unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                ctx.last_hwnd = Some(hwnd.0 as isize);
            },
            "close_active" => {
                if !crate::win32_ops::is_external_window(hwnd.0 as isize) {
                    return Err("Refusing to close Decibeat itself via window control.".to_string());
                }
                unsafe {
                    let _ =
                        PostMessageW(Some(hwnd), WM_CLOSE, Default::default(), Default::default());
                }
                if ctx.last_hwnd == Some(hwnd.0 as isize) {
                    ctx.last_hwnd = None;
                }
            }
            "snap_left" | "snap_right" | "snap_top" | "snap_bottom" | "center" => {
                let work = active_work_rect(hwnd)
                    .ok_or_else(|| "Could not resolve active monitor.".to_string())?;
                let ww = (work.right - work.left).max(200);
                let wh = (work.bottom - work.top).max(200);
                let (x, y, w, h) = match op {
                    "snap_left" => (work.left, work.top, ww / 2, wh),
                    "snap_right" => (work.left + ww / 2, work.top, ww / 2, wh),
                    "snap_top" => (work.left, work.top, ww, wh / 2),
                    "snap_bottom" => (work.left, work.top + wh / 2, ww, wh / 2),
                    _ => {
                        let cw = (ww * 3) / 4;
                        let ch = (wh * 3) / 4;
                        (work.left + (ww - cw) / 2, work.top + (wh - ch) / 2, cw, ch)
                    }
                };
                unsafe {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_SHOWWINDOW);
                }
                ctx.last_hwnd = Some(hwnd.0 as isize);
            }
            _ => return Err(format!("Unsupported window operation: {op}")),
        }
        Ok(())
    }

    fn execute_power(op: &str) -> Result<(), String> {
        let windir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        let shutdown_exe = std::path::PathBuf::from(windir)
            .join("System32")
            .join("shutdown.exe");
        // Strictly hardcoded literal args only — zero AI text ever reaches process spawning.
        let args: &[&str] = match op {
            "shutdown" => &["/s", "/t", "0"],
            "restart" => &["/r", "/t", "0"],
            "sign_out" => &["/l"],
            "sleep" => {
                return Err("Sleep isn't automated yet — use Start -> Power -> Sleep.".to_string());
            }
            _ => return Err("Unsupported power operation.".to_string()),
        };
        std::process::Command::new(shutdown_exe)
            .args(args)
            .spawn()
            .map_err(|err| format!("Power action failed: {err}"))?;
        Ok(())
    }

    pub fn execute_action(
        action: &ControlAction,
        ctx: &mut ExecutionContext,
    ) -> Result<String, String> {
        match action {
            ControlAction::OpenApp { app_id } => {
                let before: HashSet<isize> = enumerate_external_windows()
                    .into_iter()
                    .map(|(h, _)| h.0 as isize)
                    .collect();
                let mut hints: Vec<String> = app_window_hints(app_id)
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect();
                if let Some(target) = lookup_app(app_id) {
                    shell_open(target)?;
                } else if let Some((display, custom_target)) =
                    super::super::apps::find_custom_app_target(app_id)
                {
                    super::super::apps::launch_custom_target(&custom_target)?;
                    hints.push(display.to_ascii_lowercase());
                } else {
                    return Err(format!("Unsupported app id: {app_id}"));
                }
                let hint_refs: Vec<&str> = hints.iter().map(String::as_str).collect();
                if let Some(hwnd) = wait_for_launched_window(&before, &hint_refs, 2_200) {
                    bring_to_front(hwnd);
                    ctx.last_hwnd = Some(hwnd.0 as isize);
                    thread::sleep(Duration::from_millis(120));
                    let title = super::super::rag::redact_sensitive_title(&window_title(hwnd));
                    return Ok(format!("Opened {app_id} (window: '{title}')"));
                }
                Ok(format!("Launched {app_id} (window still loading)"))
            }
            ControlAction::OpenUrl { target } => {
                let safe = validate_http_url(target)?;
                let before: HashSet<isize> = enumerate_external_windows()
                    .into_iter()
                    .map(|(h, _)| h.0 as isize)
                    .collect();
                shell_open(&safe)?;
                if let Some(hwnd) = wait_for_launched_window(
                    &before,
                    &["chrome", "edge", "firefox", "brave"],
                    1_200,
                ) {
                    ctx.last_hwnd = Some(hwnd.0 as isize);
                }
                Ok(format!("Opened URL {safe}"))
            }
            ControlAction::WebSearch { engine, query } => {
                let base = lookup_search_base(engine)
                    .ok_or_else(|| format!("Unsupported search engine: {engine}"))?;
                let url = format!("{base}{}", percent_encode_query(query));
                let safe = validate_http_url(&url)?;
                let before: HashSet<isize> = enumerate_external_windows()
                    .into_iter()
                    .map(|(h, _)| h.0 as isize)
                    .collect();
                shell_open(&safe)?;
                if let Some(hwnd) = wait_for_launched_window(
                    &before,
                    &["chrome", "edge", "firefox", "brave"],
                    1_200,
                ) {
                    ctx.last_hwnd = Some(hwnd.0 as isize);
                }
                Ok(format!("Searched {engine} for '{query}'"))
            }
            ControlAction::TypeText { text } => {
                let target = if let Some(hwnd) = ctx.last_hwnd.and_then(is_valid_external_hwnd) {
                    bring_to_front(hwnd);
                    thread::sleep(Duration::from_millis(60));
                    crate::win32_ops::capture_foreground_window()
                        .filter(|w| w.hwnd == hwnd.0 as isize)
                } else {
                    crate::win32_ops::capture_foreground_window()
                        .filter(|w| crate::win32_ops::is_external_window(w.hwnd))
                };
                let title = target
                    .as_ref()
                    .map(|t| super::super::rag::redact_sensitive_title(&t.title))
                    .unwrap_or_default();
                let outcome = crate::win32_ops::inject_text(text, target.as_ref(), false)?;
                if outcome != crate::win32_ops::PasteOutcome::Confirmed {
                    return Ok("Paste unconfirmed. Check the editor before typing again.".into());
                }
                Ok(format!(
                    "Typed {} chars into '{title}'",
                    text.chars().count()
                ))
            }
            ControlAction::SendShortcut { keys, count } => {
                if let Some(hwnd) = ctx.last_hwnd.and_then(is_valid_external_hwnd) {
                    if unsafe { GetForegroundWindow() } != hwnd {
                        bring_to_front(hwnd);
                        thread::sleep(Duration::from_millis(50));
                    }
                }
                let mut vks = Vec::with_capacity(keys.len());
                for k in keys {
                    vks.push(map_vk(k)?);
                }
                let times = count.unwrap_or(1);
                send_combo_repeat(&vks, times)?;
                Ok(format!("Pressed {} (x{times})", keys.join("+")))
            }
            ControlAction::WindowControl {
                operation,
                target_title,
            } => {
                execute_window_op(operation, target_title.as_deref(), ctx)?;
                Ok(format!("Window {operation} ok"))
            }
            ControlAction::MediaKey { operation, count } => {
                let vk = match operation.as_str() {
                    "volume_up" => VK_VOLUME_UP,
                    "volume_down" => VK_VOLUME_DOWN,
                    "mute" => VK_VOLUME_MUTE,
                    "play_pause" => VK_MEDIA_PLAY_PAUSE,
                    "next_track" => VK_MEDIA_NEXT_TRACK,
                    "prev_track" => VK_MEDIA_PREV_TRACK,
                    "stop_media" => VK_MEDIA_STOP,
                    _ => return Err("Unsupported media operation.".to_string()),
                };
                let times = count.unwrap_or(1);
                send_single_vk_repeat(vk, times)?;
                Ok(format!("Media {operation} (x{times})"))
            }
            ControlAction::OpenSettings { page } => {
                let uri = lookup_settings(page)
                    .ok_or_else(|| format!("Unsupported settings page: {page}"))?;
                let before: HashSet<isize> = enumerate_external_windows()
                    .into_iter()
                    .map(|(h, _)| h.0 as isize)
                    .collect();
                shell_open(uri)?;
                if let Some(hwnd) = wait_for_launched_window(&before, &["settings"], 1_600) {
                    bring_to_front(hwnd);
                    ctx.last_hwnd = Some(hwnd.0 as isize);
                }
                Ok(format!("Opened {page} settings"))
            }
            ControlAction::SystemAction { operation } => match operation.as_str() {
                "screenshot" => {
                    send_combo(&[VK_LWIN, VK_SHIFT, VIRTUAL_KEY(u16::from(b'S'))])?;
                    Ok("Triggered screenshot snipping tool".to_string())
                }
                "clipboard_history" => {
                    send_combo(&[VK_LWIN, VIRTUAL_KEY(u16::from(b'V'))])?;
                    Ok("Opened clipboard history".to_string())
                }
                "emoji_picker" => {
                    send_combo(&[VK_LWIN, VK_OEM_PERIOD])?;
                    Ok("Opened emoji picker".to_string())
                }
                "task_view" => {
                    send_combo(&[VK_LWIN, VK_TAB])?;
                    Ok("Opened task view".to_string())
                }
                "lock" => unsafe {
                    LockWorkStation()
                        .map_err(|err| format!("Failed to lock workstation: {err}"))?;
                    Ok("Locked workstation".to_string())
                },
                _ => Err("Unsupported system action.".to_string()),
            },
            ControlAction::Power { operation } => {
                execute_power(operation)?;
                Ok(format!("Triggered power: {operation}"))
            }
            ControlAction::WaitMs { ms } => {
                let clamped = (*ms).clamp(50, 3_000);
                thread::sleep(Duration::from_millis(clamped));
                Ok(format!("Waited {clamped}ms"))
            }
            ControlAction::ListFiles {
                path,
                sort,
                extension,
                limit,
            } => {
                super::super::files::list_files(path, sort.as_deref(), extension.as_deref(), *limit)
            }
            ControlAction::SearchFiles {
                root,
                query,
                extension,
                limit,
            } => super::super::files::search_files(
                root,
                query.as_deref(),
                extension.as_deref(),
                *limit,
            ),
            ControlAction::ReadFile { path } => super::super::files::read_file_text(path),
            ControlAction::CreateFolder { path } => super::super::files::create_folder(path),
            ControlAction::CreateFile { path, content } => {
                super::super::files::create_file(path, content)
            }
            ControlAction::AppendFile { path, content } => {
                super::super::files::append_file(path, content)
            }
            ControlAction::SaveClipboardToFile { path, append } => {
                let clip = crate::win32_ops::read_clipboard_text(64 * 1024)
                    .ok_or_else(|| "Clipboard is empty or has no text.".to_string())?;
                if *append {
                    super::super::files::append_file(path, &clip)
                } else {
                    super::super::files::create_file(path, &clip)
                }
            }
            ControlAction::CopyPath { from, to } => super::super::files::copy_path(from, to),
            ControlAction::MovePath { from, to } => super::super::files::move_path(from, to),
            ControlAction::OpenPath { path } => {
                let before: HashSet<isize> = enumerate_external_windows()
                    .into_iter()
                    .map(|(h, _)| h.0 as isize)
                    .collect();
                let (msg, _) = super::super::files::open_path(path)?;
                if let Some(hwnd) = wait_for_launched_window(&before, &[], 1_400) {
                    ctx.last_hwnd = Some(hwnd.0 as isize);
                }
                Ok(msg)
            }
            ControlAction::RevealPath { path } => super::super::files::reveal_path(path),
            ControlAction::ListWindows => {
                let wins = enumerate_external_windows();
                let safe: Vec<String> = wins
                    .into_iter()
                    .map(|(_, t)| super::super::rag::redact_sensitive_title(&t))
                    .filter(|t| !t.is_empty())
                    .take(16)
                    .collect();
                if safe.is_empty() {
                    Ok("No external open windows detected.".to_string())
                } else {
                    Ok(format!("Open windows: {}", safe.join(" | ")))
                }
            }
            ControlAction::GetClipboard => match crate::win32_ops::read_clipboard_text(1_200) {
                Some(raw) => {
                    let safe = super::super::rag::redact_observation(&raw, 900);
                    Ok(format!("Clipboard text (redacted preview):\n{safe}"))
                }
                None => Ok("Clipboard is empty or contains non-text data.".to_string()),
            },
            ControlAction::SetClipboard { text } => {
                crate::win32_ops::copy_text_to_clipboard(text)?;
                Ok(format!(
                    "Copied {} chars to clipboard",
                    text.chars().count()
                ))
            }
            ControlAction::InspectUi => super::super::uia::inspect_active_ui(24),
            ControlAction::ClickUiElement { name } => super::super::uia::invoke_ui_element(name),
            ControlAction::SystemInfo => Ok(super::super::files::system_info_summary()),
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{ControlAction, ExecutionContext};

    pub fn list_open_window_titles() -> Vec<String> {
        Vec::new()
    }

    pub fn execute_action(
        _action: &ControlAction,
        _ctx: &mut ExecutionContext,
    ) -> Result<String, String> {
        Err("Desktop control is currently implemented on Windows only.".to_string())
    }
}

pub fn list_open_window_titles() -> Vec<String> {
    platform::list_open_window_titles()
}

pub fn execute_action_observed(
    action: &ControlAction,
    ctx: &mut ExecutionContext,
) -> StepObservation {
    let label = super::schema::action_label(action);
    match platform::execute_action(action, ctx) {
        Ok(detail) => StepObservation {
            label,
            ok: true,
            detail,
        },
        Err(err) => StepObservation {
            label,
            ok: false,
            detail: err,
        },
    }
}

pub fn execute_action_with_ctx(
    action: &ControlAction,
    ctx: &mut ExecutionContext,
) -> Result<(), String> {
    platform::execute_action(action, ctx).map(|_| ())
}

pub fn execute_action(action: &ControlAction) -> Result<(), String> {
    let mut ctx = ExecutionContext::default();
    platform::execute_action(action, &mut ctx).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_hints_cover_common_multistep_windows_apps() {
        assert!(app_window_hints("notepad").contains(&"notepad"));
        assert!(app_window_hints("calculator").contains(&"calculator"));
        assert!(app_window_hints("paint").contains(&"paint"));
        assert!(app_window_hints("chrome").contains(&"chrome"));
        assert!(app_window_hints("vscode").contains(&"visual studio code"));
        assert!(app_window_hints("unknown_app").is_empty());
    }

    #[test]
    fn title_matcher_resolves_common_app_aliases() {
        assert!(title_matches_query(
            "planner.rs - Decibeat - Visual Studio Code",
            "VS Code"
        ));
        assert!(title_matches_query(
            "planner.rs - Decibeat - Visual Studio Code",
            "vscode"
        ));
        assert!(title_matches_query("Untitled - Notepad", "notepad"));
        assert!(title_matches_query("Calculator", "calc"));
        assert!(title_matches_query("Administrator: Command Prompt", "cmd"));
        assert!(!title_matches_query("Untitled - Notepad", "VS Code"));
    }
}
