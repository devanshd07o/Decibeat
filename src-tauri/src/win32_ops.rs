//! Native Windows OS integration:
//! - Foreground window detection
//! - Clipboard save/restore + Ctrl+V Unicode text injection (SendInput)
//! - Global hotkey registration thread (RegisterHotKey + MOD_NOREPEAT)

#[derive(Debug, Clone)]
pub struct TargetWindow {
    pub hwnd: isize,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    DictateRefined,
    DictateRaw,
    ToggleEnglishHinglish,
    CycleLanguage,
    ModeDictate,
    ModeAction,
    ModeControl,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyBindings {
    pub refined: String,
    pub raw: String,
    pub toggle_lang: String,
    pub cycle_lang: String,
    pub mode_dictate: String,
    pub mode_action: String,
    pub mode_control: String,
}

#[cfg(windows)]
mod platform {
    use std::ptr;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread;
    use std::time::Duration;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        GetLastError, GlobalFree, ERROR_ALREADY_EXISTS, HANDLE, HGLOBAL, HWND,
    };
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
        OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, SendInput, UnregisterHotKey, HOT_KEY_MODIFIERS, INPUT, INPUT_0,
        INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
        VIRTUAL_KEY, VK_CONTROL, VK_F10, VK_F8, VK_F9, VK_V,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetClassNameW, GetForegroundWindow, GetMessageW, GetWindowTextLengthW,
        GetWindowTextW, GetWindowThreadProcessId, PostMessageW, PostThreadMessageW,
        SetForegroundWindow, MSG, WM_APP, WM_HOTKEY, WM_QUIT,
    };

    use super::{HotkeyAction, HotkeyBindings, TargetWindow};

    const CF_UNICODETEXT: u32 = 13;
    const HOTKEY_ID_REFINED: i32 = 1;
    const HOTKEY_ID_RAW: i32 = 2;
    const HOTKEY_ID_TOGGLE_LANG: i32 = 3;
    const HOTKEY_ID_CYCLE_LANG: i32 = 4;
    const HOTKEY_ID_MODE_DICTATE: i32 = 5;
    const HOTKEY_ID_MODE_ACTION: i32 = 6;
    const HOTKEY_ID_MODE_CONTROL: i32 = 7;
    const VK_OEM_MINUS_CODE: u32 = 0xBD;
    const WM_REBIND_HOTKEY: u32 = WM_APP + 11;
    pub const WM_OPEN_DASHBOARD: u32 = WM_APP + 23;
    const SINGLE_INSTANCE_MUTEX: &str = "Local\\DecibeatSingleInstanceMutex\0";

    /// Holds the named mutex alive for the entire process lifetime.
    pub struct InstanceGuard(HANDLE);

    impl Drop for InstanceGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }

    pub fn acquire_single_instance() -> Option<InstanceGuard> {
        let name: Vec<u16> = SINGLE_INSTANCE_MUTEX.encode_utf16().collect();
        let handle = match unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) } {
            Ok(h) => h,
            Err(_) => return None,
        };
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(handle);
            }
            return None;
        }
        Some(InstanceGuard(handle))
    }

    pub fn signal_existing_instance_to_open() {
        let class_name: Vec<u16> = "DecibeatBeatOrb\0".encode_utf16().collect();
        if let Ok(hwnd) = unsafe { FindWindowW(PCWSTR(class_name.as_ptr()), PCWSTR::null()) } {
            if !hwnd.0.is_null() {
                unsafe {
                    let _ = PostMessageW(
                        Some(hwnd),
                        WM_OPEN_DASHBOARD,
                        windows::Win32::Foundation::WPARAM(0),
                        windows::Win32::Foundation::LPARAM(0),
                    );
                }
            }
        }
    }

    static HOTKEY_THREAD_ID: AtomicU32 = AtomicU32::new(0);

    pub fn is_external_window(raw_hwnd: isize) -> bool {
        if raw_hwnd == 0 {
            return false;
        }
        let hwnd = HWND(raw_hwnd as *mut std::ffi::c_void);
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == 0 || pid == std::process::id() {
            return false;
        }
        let mut cls_buf = [0u16; 64];
        let cls_len = unsafe { GetClassNameW(hwnd, &mut cls_buf) };
        if cls_len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
            if matches!(
                cls.as_str(),
                "Shell_TrayWnd" | "Progman" | "WorkerW" | "NotifyIconOverflowWindow"
            ) {
                return false;
            }
        }
        true
    }

    pub fn capture_foreground_window() -> Option<TargetWindow> {
        // SAFETY: Win32 query only, no memory mutation.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return None;
        }
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        let title = if len > 0 {
            let mut buf = vec![0u16; (len as usize) + 1];
            let copied = unsafe { GetWindowTextW(hwnd, &mut buf) };
            String::from_utf16_lossy(&buf[..copied.max(0) as usize])
        } else {
            String::new()
        };
        Some(TargetWindow {
            hwnd: hwnd.0 as isize,
            title,
        })
    }

    pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
        write_clipboard_utf16(&text.encode_utf16().collect::<Vec<_>>())
    }

    fn read_clipboard_utf16() -> Option<Vec<u16>> {
        // SAFETY: OpenClipboard paired with CloseClipboard on every path; GlobalLock paired with GlobalUnlock.
        unsafe {
            if OpenClipboard(None).is_err() {
                return None;
            }
            let result = (|| {
                let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
                let hglobal = HGLOBAL(handle.0);
                let size_bytes = GlobalSize(hglobal);
                if size_bytes < 2 {
                    return None;
                }
                let ptr = GlobalLock(hglobal) as *const u16;
                if ptr.is_null() {
                    return None;
                }
                let units = size_bytes / 2;
                let data = std::slice::from_raw_parts(ptr, units).to_vec();
                let _ = GlobalUnlock(hglobal);
                Some(data)
            })();
            let _ = CloseClipboard();
            result
        }
    }

    fn write_clipboard_utf16(units: &[u16]) -> Result<(), String> {
        let with_null: Vec<u16> = if units.last() == Some(&0) {
            units.to_vec()
        } else {
            units.iter().copied().chain(std::iter::once(0)).collect()
        };
        let byte_len = with_null.len() * 2;

        unsafe {
            let mut opened = false;
            for _ in 0..8 {
                if OpenClipboard(None).is_ok() {
                    opened = true;
                    break;
                }
                thread::sleep(Duration::from_millis(15));
            }
            if !opened {
                return Err("Clipboard is busy — could not open for pasting.".to_string());
            }

            let res = (|| {
                EmptyClipboard().map_err(|err| format!("Failed to empty clipboard: {err}"))?;
                let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len)
                    .map_err(|err| format!("Failed to allocate clipboard memory: {err}"))?;
                let dest = GlobalLock(hmem) as *mut u16;
                if dest.is_null() {
                    let _ = GlobalFree(Some(hmem));
                    return Err("Failed to lock clipboard memory".to_string());
                }
                ptr::copy_nonoverlapping(with_null.as_ptr(), dest, with_null.len());
                let _ = GlobalUnlock(hmem);
                // On success Windows owns hmem; on failure free it to avoid leaking.
                if let Err(err) = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hmem.0))) {
                    let _ = GlobalFree(Some(hmem));
                    return Err(format!("Failed to set clipboard Unicode text: {err}"));
                }
                Ok(())
            })();
            let _ = CloseClipboard();
            res
        }
    }

    fn send_ctrl_v() -> Result<(), String> {
        let make_key =
            |vk: VIRTUAL_KEY,
             flags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS| {
                INPUT {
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
                }
            };
        let inputs = [
            make_key(VK_CONTROL, Default::default()),
            make_key(VK_V, Default::default()),
            make_key(VK_V, KEYEVENTF_KEYUP),
            make_key(VK_CONTROL, KEYEVENTF_KEYUP),
        ];
        // SAFETY: inputs is a valid stack array matching len passed to SendInput.
        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent != inputs.len() as u32 {
            return Err(
                "SendInput failed to inject Ctrl+V (target window may be elevated).".to_string(),
            );
        }
        Ok(())
    }

    // Check only the expected span immediately before the caret. Never log editor content.
    fn matches_paste(text: &str) -> Option<bool> {
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Accessibility::*;
        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {
                unsafe { CoUninitialize() }
            }
        }
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
            let _apartment = Apartment;
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let field = automation.GetFocusedElement().ok()?;
            if field.CurrentIsPassword().ok()?.as_bool() {
                return None;
            }
            let pattern: IUIAutomationTextPattern =
                field.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            let range = pattern.GetSelection().ok()?.GetElement(0).ok()?;
            let start = TextPatternRangeEndpoint_Start;
            let end = TextPatternRangeEndpoint_End;
            if range.CompareEndpoints(start, &range, end).ok()? != 0 {
                return Some(false);
            }
            let len = i32::try_from(text.chars().count()).ok()?;
            range
                .MoveEndpointByUnit(start, TextUnit_Character, -len)
                .ok()?;
            let actual = range.GetText(len.saturating_mul(2)).ok()?.to_string();
            Some(
                actual.replace("\r\n", "\n").replace('\r', "\n")
                    == text.replace("\r\n", "\n").replace('\r', "\n"),
            )
        }
    }

    pub fn inject_text(text: &str, target: Option<&TargetWindow>) -> Result<bool, String> {
        if text.is_empty() {
            return Ok(false);
        }
        let win = target.ok_or("No destination window.")?;
        let hwnd = HWND(win.hwnd as *mut std::ffi::c_void);
        if unsafe { GetForegroundWindow() } != hwnd {
            unsafe {
                let _ = SetForegroundWindow(hwnd);
            }
            thread::sleep(Duration::from_millis(45));
        }
        let focused = || unsafe { GetForegroundWindow() == hwnd && !hwnd.0.is_null() };
        if !focused() {
            return Err("Destination window unavailable.".into());
        }
        let before = matches_paste(text);
        if !focused() {
            return Err("Destination changed.".into());
        }
        let previous = read_clipboard_utf16();
        write_clipboard_utf16(&text.encode_utf16().collect::<Vec<_>>())?;
        let seq = unsafe { GetClipboardSequenceNumber() };
        let sent = if focused() {
            send_ctrl_v()
        } else {
            Err("Destination changed.".into())
        };
        if let Some(prev) = previous {
            if sent.is_err() {
                if unsafe { GetClipboardSequenceNumber() } == seq {
                    let _ = write_clipboard_utf16(&prev);
                }
            } else {
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(650));
                    if unsafe { GetClipboardSequenceNumber() } == seq {
                        let _ = write_clipboard_utf16(&prev);
                    }
                });
            }
        }
        sent?;
        if before == Some(false) {
            for delay in [65, 135] {
                thread::sleep(Duration::from_millis(delay));
                if !focused() {
                    break;
                }
                if matches_paste(text) == Some(true) && focused() {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn parse_hotkey(spec: &str) -> Result<(HOT_KEY_MODIFIERS, u32), String> {
        match spec {
            "Ctrl+Shift+Space" => Ok((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, 0x20)),
            "Ctrl+Alt+Space" => Ok((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x20)),
            "Ctrl+Alt+D" => Ok((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(b'D'))),
            "Alt+D" => Ok((MOD_ALT | MOD_NOREPEAT, u32::from(b'D'))),
            "Ctrl+Alt+R" => Ok((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(b'R'))),
            "Ctrl+Alt+L" => Ok((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(b'L'))),
            "Ctrl+Alt+G" => Ok((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(b'G'))),
            "Ctrl+Shift+R" => Ok((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'R'))),
            "Ctrl+Shift+L" => Ok((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'L'))),
            "Ctrl+Shift+E" => Ok((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'E'))),
            "Ctrl+Shift+1" => Ok((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'1'))),
            "Ctrl+Shift+2" => Ok((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'2'))),
            "Ctrl+Shift+3" => Ok((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'3'))),
            "Ctrl+Shift+4" => Ok((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'4'))),
            "Ctrl+Shift+-" => Ok((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, VK_OEM_MINUS_CODE)),
            "F8" => Ok((MOD_NOREPEAT, u32::from(VK_F8.0))),
            "F9" => Ok((MOD_NOREPEAT, u32::from(VK_F9.0))),
            "F10" => Ok((MOD_NOREPEAT, u32::from(VK_F10.0))),
            other => Err(format!("Unsupported hotkey preset: {other}")),
        }
    }

    pub fn spawn_hotkey_listener<F>(initial: HotkeyBindings, on_trigger: F) -> Result<(), String>
    where
        F: Fn(HotkeyAction) + Send + 'static,
    {
        thread::Builder::new()
            .name("decibeat-hotkey".to_string())
            .spawn(move || {
                let tid = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
                HOTKEY_THREAD_ID.store(tid, Ordering::SeqCst);

                let register_one = |id: i32, spec: &str| {
                    let _ = unsafe { UnregisterHotKey(None, id) };
                    let trimmed = spec.trim();
                    if trimmed.is_empty() {
                        return;
                    }
                    match parse_hotkey(trimmed) {
                        Ok((mods, vk)) => {
                            if let Err(err) = unsafe { RegisterHotKey(None, id, mods, vk) } {
                                eprintln!("[decibeat] Failed to register hotkey {trimmed}: {err}");
                            }
                        }
                        Err(err) => eprintln!("[decibeat] {err}"),
                    }
                };
                let register_all = |b: &HotkeyBindings| {
                    register_one(HOTKEY_ID_REFINED, &b.refined);
                    register_one(HOTKEY_ID_RAW, &b.raw);
                    register_one(HOTKEY_ID_TOGGLE_LANG, &b.toggle_lang);
                    register_one(HOTKEY_ID_CYCLE_LANG, &b.cycle_lang);
                    register_one(HOTKEY_ID_MODE_DICTATE, &b.mode_dictate);
                    register_one(HOTKEY_ID_MODE_ACTION, &b.mode_action);
                    register_one(HOTKEY_ID_MODE_CONTROL, &b.mode_control);
                };

                register_all(&initial);

                let mut msg = MSG::default();
                loop {
                    let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
                    if ret.0 <= 0 {
                        break;
                    }
                    if msg.message == WM_HOTKEY {
                        match msg.wParam.0 as i32 {
                            HOTKEY_ID_REFINED => on_trigger(HotkeyAction::DictateRefined),
                            HOTKEY_ID_RAW => on_trigger(HotkeyAction::DictateRaw),
                            HOTKEY_ID_TOGGLE_LANG => {
                                on_trigger(HotkeyAction::ToggleEnglishHinglish)
                            }
                            HOTKEY_ID_CYCLE_LANG => on_trigger(HotkeyAction::CycleLanguage),
                            HOTKEY_ID_MODE_DICTATE => on_trigger(HotkeyAction::ModeDictate),
                            HOTKEY_ID_MODE_ACTION => on_trigger(HotkeyAction::ModeAction),
                            HOTKEY_ID_MODE_CONTROL => on_trigger(HotkeyAction::ModeControl),
                            _ => {}
                        }
                    } else if msg.message == WM_REBIND_HOTKEY {
                        let ptr = msg.lParam.0 as *mut HotkeyBindings;
                        if !ptr.is_null() {
                            let bindings = unsafe { Box::from_raw(ptr) };
                            register_all(&bindings);
                        }
                    }
                }

                for id in [
                    HOTKEY_ID_REFINED,
                    HOTKEY_ID_RAW,
                    HOTKEY_ID_TOGGLE_LANG,
                    HOTKEY_ID_CYCLE_LANG,
                    HOTKEY_ID_MODE_DICTATE,
                    HOTKEY_ID_MODE_ACTION,
                    HOTKEY_ID_MODE_CONTROL,
                ] {
                    let _ = unsafe { UnregisterHotKey(None, id) };
                }
            })
            .map_err(|err| format!("Failed to spawn hotkey listener thread: {err}"))?;
        Ok(())
    }

    pub fn rebind_hotkeys(bindings: HotkeyBindings) {
        let tid = HOTKEY_THREAD_ID.load(Ordering::SeqCst);
        if tid == 0 {
            return;
        }
        let boxed = Box::into_raw(Box::new(bindings));
        unsafe {
            if PostThreadMessageW(
                tid,
                WM_REBIND_HOTKEY,
                windows::Win32::Foundation::WPARAM(0),
                windows::Win32::Foundation::LPARAM(boxed as isize),
            )
            .is_err()
            {
                let _ = Box::from_raw(boxed);
            }
        }
    }

    pub fn stop_hotkey_listener() {
        let tid = HOTKEY_THREAD_ID.load(Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(
                    tid,
                    WM_QUIT,
                    windows::Win32::Foundation::WPARAM(0),
                    windows::Win32::Foundation::LPARAM(0),
                );
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{HotkeyAction, HotkeyBindings, TargetWindow};

    pub fn capture_foreground_window() -> Option<TargetWindow> {
        None
    }

    pub fn is_external_window(_raw_hwnd: isize) -> bool {
        false
    }

    pub fn copy_text_to_clipboard(_text: &str) -> Result<(), String> {
        Err("Clipboard copy is currently implemented on Windows only".to_string())
    }

    pub fn inject_text(_text: &str, _target: Option<&TargetWindow>) -> Result<bool, String> {
        Err("Native text injection is currently implemented on Windows only".to_string())
    }

    pub fn spawn_hotkey_listener<F>(_initial: HotkeyBindings, _on_trigger: F) -> Result<(), String>
    where
        F: Fn(HotkeyAction) + Send + 'static,
    {
        Ok(())
    }

    pub fn rebind_hotkeys(_bindings: HotkeyBindings) {}

    pub fn stop_hotkey_listener() {}
}

pub fn capture_foreground_window() -> Option<TargetWindow> {
    platform::capture_foreground_window()
}

pub fn is_external_window(raw_hwnd: isize) -> bool {
    platform::is_external_window(raw_hwnd)
}

pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    platform::copy_text_to_clipboard(text)
}

pub fn inject_text(text: &str, target: Option<&TargetWindow>) -> Result<bool, String> {
    platform::inject_text(text, target)
}

pub fn spawn_hotkey_listener<F>(initial: HotkeyBindings, on_trigger: F) -> Result<(), String>
where
    F: Fn(HotkeyAction) + Send + 'static,
{
    platform::spawn_hotkey_listener(initial, on_trigger)
}

pub fn rebind_hotkeys(bindings: HotkeyBindings) {
    platform::rebind_hotkeys(bindings);
}

pub fn stop_hotkey_listener() {
    platform::stop_hotkey_listener();
}

#[cfg(windows)]
pub use platform::{
    acquire_single_instance, signal_existing_instance_to_open, InstanceGuard, WM_OPEN_DASHBOARD,
};

#[cfg(not(windows))]
pub struct InstanceGuard;

#[cfg(not(windows))]
pub fn acquire_single_instance() -> Option<InstanceGuard> {
    Some(InstanceGuard)
}

#[cfg(not(windows))]
pub fn signal_existing_instance_to_open() {}
