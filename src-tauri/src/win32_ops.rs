//! Native Windows OS integration:
//! - Foreground window detection
//! - Clipboard save/restore + Ctrl+V Unicode text injection (SendInput)
//! - Global hotkey registration thread (RegisterHotKey + MOD_NOREPEAT)

#[derive(Debug, Clone)]
pub struct TargetWindow {
    pub hwnd: isize,
    pub title: String,
    pub process_id: u32,
    pub focused_control: isize,
    // Captured only for AI Action: the precise editor and selection at stop time.
    action_cursor: Option<ActionCursor>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ActionCursor {
    Native {
        start: u32,
        end: u32,
    },
    Accessible {
        runtime_id: Vec<i32>,
        start: i32,
        end: i32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteOutcome {
    Confirmed,
    Unverified,
    AvailableOnClipboard,
    CopiedWithoutPaste,
}

fn same_destination(target: &TargetWindow, hwnd: isize, pid: u32, control: isize) -> bool {
    pid != 0
        && hwnd != 0
        && control != 0
        && target.hwnd == hwnd
        && target.process_id == pid
        && target.focused_control == control
}

// Dictate also works in Electron/Chromium windows where GetGUIThreadInfo can
// return hwndFocus == 0 while the foreground HWND and PID are unchanged.
// Non-zero differing child handles are still rejected.
fn same_dictation_destination(
    target: &TargetWindow,
    hwnd: isize,
    pid: u32,
    control: isize,
) -> bool {
    pid != 0
        && hwnd != 0
        && target.hwnd == hwnd
        && target.process_id == pid
        && (target.focused_control == 0 || control == 0 || target.focused_control == control)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PostPastePlan {
    ConfirmAndRestore,
    KeepOnClipboard,
    LeaveNewerClipboard,
}

// Only restore the prior clipboard when insertion was explicitly confirmed.
// When Ctrl+V was sent or blocked without confirmation, preserve our text on
// the clipboard unless the user already copied something newer.
fn post_paste_plan(confirmed: bool, clipboard_still_ours: bool) -> PostPastePlan {
    if confirmed {
        PostPastePlan::ConfirmAndRestore
    } else if clipboard_still_ours {
        PostPastePlan::KeepOnClipboard
    } else {
        PostPastePlan::LeaveNewerClipboard
    }
}

fn windows_lines(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n")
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
    ModeResearch,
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
    pub mode_research: String,
}

impl From<&crate::settings::AppSettings> for HotkeyBindings {
    fn from(cfg: &crate::settings::AppSettings) -> Self {
        Self {
            refined: cfg.hotkey.clone(),
            raw: cfg.raw_hotkey.clone(),
            toggle_lang: cfg.toggle_lang_hotkey.clone(),
            cycle_lang: cfg.cycle_lang_hotkey.clone(),
            mode_dictate: cfg.mode_dictate_hotkey.clone(),
            mode_action: cfg.mode_action_hotkey.clone(),
            mode_control: cfg.mode_control_hotkey.clone(),
            mode_research: cfg.mode_research_hotkey.clone(),
        }
    }
}

static HOTKEY_CONFLICTS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
pub fn hotkey_conflicts() -> Vec<String> {
    HOTKEY_CONFLICTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

#[cfg(windows)]
mod platform {
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::thread;
    use std::time::Duration;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        GetLastError, GlobalFree, ERROR_ALREADY_EXISTS, HANDLE, HGLOBAL, HWND,
    };
    use windows::Win32::System::DataExchange::{
        CloseClipboard, CountClipboardFormats, EmptyClipboard, EnumClipboardFormats,
        GetClipboardData, GetClipboardSequenceNumber, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, RegisterHotKey, SendInput, UnregisterHotKey, HOT_KEY_MODIFIERS, INPUT,
        INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
        MOD_SHIFT, VIRTUAL_KEY, VK_CONTROL, VK_F10, VK_F8, VK_F9, VK_LWIN, VK_MENU, VK_RWIN,
        VK_SHIFT, VK_V,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetMessageW,
        GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, PostMessageW,
        PostThreadMessageW, GUITHREADINFO, MSG, WM_APP, WM_HOTKEY, WM_QUIT,
    };

    use super::{ActionCursor, HotkeyAction, HotkeyBindings, TargetWindow};

    const CF_UNICODETEXT: u32 = 13;
    const HOTKEY_ID_REFINED: i32 = 1;
    const HOTKEY_ID_RAW: i32 = 2;
    const HOTKEY_ID_TOGGLE_LANG: i32 = 3;
    const HOTKEY_ID_CYCLE_LANG: i32 = 4;
    const HOTKEY_ID_MODE_DICTATE: i32 = 5;
    const HOTKEY_ID_MODE_ACTION: i32 = 6;
    const HOTKEY_ID_MODE_CONTROL: i32 = 7;
    const HOTKEY_ID_MODE_RESEARCH: i32 = 8;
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

    pub fn signal_existing_instance_with_view(control: bool) {
        let class_name: Vec<u16> = "DecibeatBeatOrb\0".encode_utf16().collect();
        if let Ok(hwnd) = unsafe { FindWindowW(PCWSTR(class_name.as_ptr()), PCWSTR::null()) } {
            if !hwnd.0.is_null() {
                unsafe {
                    let _ = PostMessageW(
                        Some(hwnd),
                        WM_OPEN_DASHBOARD,
                        windows::Win32::Foundation::WPARAM(usize::from(control)),
                        windows::Win32::Foundation::LPARAM(0),
                    );
                }
            }
        }
    }

    pub fn signal_existing_instance_to_open() {
        signal_existing_instance_with_view(false);
    }

    /// Registers `decibeat://` under HKCU for unpackaged Windows builds.
    /// MSIX packages declare the protocol natively in AppxManifest.xml.
    pub fn register_protocol_handler() -> Result<(), String> {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
        use winreg::RegKey;

        if crate::autostart::is_packaged() {
            return Ok(());
        }
        let exe = std::env::current_exe()
            .map_err(|err| format!("Failed to resolve executable path: {err}"))?;
        let exe_str = exe
            .to_str()
            .ok_or_else(|| "Executable path contains non-UTF-8 characters.".to_string())?;
        if exe_str.contains('"') || exe_str.contains('\0') {
            return Err("Executable path contains invalid characters.".to_string());
        }

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (root, _) = hkcu
            .create_subkey_with_flags(r"Software\Classes\decibeat", KEY_SET_VALUE)
            .map_err(|err| format!("Failed to register decibeat:// protocol: {err}"))?;
        root.set_value("", &"URL:Decibeat Protocol")
            .map_err(|err| format!("Failed to set protocol description: {err}"))?;
        root.set_value("URL Protocol", &"")
            .map_err(|err| format!("Failed to mark URL Protocol: {err}"))?;

        let (icon_key, _) = root
            .create_subkey_with_flags("DefaultIcon", KEY_SET_VALUE)
            .map_err(|err| format!("Failed to register protocol icon: {err}"))?;
        icon_key
            .set_value("", &format!("\"{exe_str}\",0"))
            .map_err(|err| format!("Failed to set protocol icon value: {err}"))?;

        let (cmd_key, _) = root
            .create_subkey_with_flags(r"shell\open\command", KEY_SET_VALUE)
            .map_err(|err| format!("Failed to register protocol command: {err}"))?;
        cmd_key
            .set_value("", &format!("\"{exe_str}\" \"%1\""))
            .map_err(|err| format!("Failed to set protocol command value: {err}"))?;
        Ok(())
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

    fn focus_identity(hwnd: HWND) -> (u32, isize) {
        let mut pid = 0;
        let tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let focus = if tid != 0 && unsafe { GetGUIThreadInfo(tid, &mut info) }.is_ok() {
            info.hwndFocus.0 as isize
        } else {
            0
        };
        (pid, focus)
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
        let (process_id, focused_control) = focus_identity(hwnd);
        Some(TargetWindow {
            hwnd: hwnd.0 as isize,
            title,
            process_id,
            focused_control,
            action_cursor: None,
        })
    }

    // Do not fall back to a stale recording-start cursor for a generated reply.
    pub fn capture_action_destination() -> Option<TargetWindow> {
        let mut target = capture_foreground_window()?;
        if !is_external_window(target.hwnd) || target.focused_control == 0 {
            return None;
        }
        // The native selection query has a Win32 timeout; accessible queries
        // use the same bounded, read-only worker at capture and injection time.
        target.action_cursor = Some(capture_action_cursor(&target)?);
        let current = unsafe { GetForegroundWindow() };
        let (pid, control) = focus_identity(current);
        super::same_destination(&target, current.0 as isize, pid, control).then_some(target)
    }

    fn capture_action_cursor(target: &TargetWindow) -> Option<ActionCursor> {
        let field = HWND(target.focused_control as *mut std::ffi::c_void);
        match native_editable(field) {
            Some(true) => {
                let (start, end) = edit_selection(field)?;
                Some(ActionCursor::Native { start, end })
            }
            Some(false) => None,
            None => {
                let pid = target.process_id;
                bounded_accessibility_probe(move || accessible_cursor(pid)).flatten()
            }
        }
    }

    // UIA calls across processes cannot always be cancelled. Never let one
    // stalled provider hold Refining indefinitely, and never accumulate
    // detached threads. A stalled probe temporarily disables only accessible
    // automatic insertion; the native path and copy-only fallback still work.
    // These workers ONLY observe, never inject or modify the clipboard.
    static UIA_PROBE_RUNNING: AtomicBool = AtomicBool::new(false);

    fn bounded_accessibility_probe<T: Send + 'static>(
        operation: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        if UIA_PROBE_RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return None;
        }
        struct ProbeGuard;
        impl Drop for ProbeGuard {
            fn drop(&mut self) {
                UIA_PROBE_RUNNING.store(false, Ordering::Release);
            }
        }
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("decibeat-uia-probe".into())
            .spawn(move || {
                let guard = ProbeGuard;
                let result = operation();
                // Release before publishing so the next normal check can start.
                drop(guard);
                let _ = tx.send(result);
            });
        if worker.is_err() {
            UIA_PROBE_RUNNING.store(false, Ordering::Release);
            return None;
        }
        rx.recv_timeout(Duration::from_millis(700)).ok()
    }

    pub fn clipboard_sequence() -> Option<u32> {
        Some(unsafe { GetClipboardSequenceNumber() })
    }

    // A later user copy wins. Sequence checking occurs while the clipboard is
    // open, not in a separate, racy check before writing.
    pub fn copy_text_if_unchanged(text: &str, sequence: Option<u32>) -> Result<(), String> {
        if text.trim().is_empty() || text.contains('\0') {
            return Err("Invalid text.".into());
        }
        let expected = sequence.ok_or("Clipboard identity unavailable.")?;
        write_clipboard_utf16(
            &super::windows_lines(text)
                .encode_utf16()
                .collect::<Vec<_>>(),
            Some(expected),
        )
        .map(|_| ())
    }

    pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
        write_clipboard_utf16(
            &super::windows_lines(text)
                .encode_utf16()
                .collect::<Vec<_>>(),
            None,
        )
        .map(|_| ())
    }

    pub fn read_clipboard_text(max_chars: usize) -> Option<String> {
        let mut units = read_clipboard_utf16()?;
        if let Some(nul) = units.iter().position(|&c| c == 0) {
            units.truncate(nul);
        }
        let text = String::from_utf16_lossy(&units);
        let limit = max_chars.max(1);
        let clipped: String = text.chars().take(limit).collect();
        (!clipped.trim().is_empty()).then_some(clipped)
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

    // Temporary Action paste must preserve the prior clipboard. Rich data cannot
    // be reconstructed from a Unicode string, so use copy-only instead of
    // temporarily replacing such a clipboard and falsely claiming restoration.
    enum ClipboardSnapshot {
        Empty,
        Plain(Vec<u16>),
    }

    fn recoverable_clipboard() -> Result<ClipboardSnapshot, String> {
        let count = unsafe {
            OpenClipboard(None).map_err(|_| "Clipboard is busy.")?;
            let count = CountClipboardFormats();
            let mut format = 0;
            let mut plain = true;
            loop {
                format = EnumClipboardFormats(format);
                if format == 0 {
                    break;
                }
                // CF_TEXT, CF_OEMTEXT, CF_UNICODETEXT, CF_LOCALE.
                if !matches!(format, 1 | 7 | 13 | 16) {
                    plain = false;
                    break;
                }
            }
            let _ = CloseClipboard();
            if !plain {
                return Err("Clipboard has non-text formats.".into());
            }
            count
        };
        if count == 0 {
            Ok(ClipboardSnapshot::Empty)
        } else {
            read_clipboard_utf16()
                .map(ClipboardSnapshot::Plain)
                .ok_or_else(|| "Clipboard text is unavailable.".into())
        }
    }

    fn restore_action_clipboard(previous: ClipboardSnapshot, sequence: u32) {
        match previous {
            ClipboardSnapshot::Plain(prev) => {
                let _ = write_clipboard_utf16(&prev, Some(sequence));
            }
            ClipboardSnapshot::Empty => unsafe {
                let owner = crate::overlay::clipboard_owner();
                let mut pid = 0;
                if !owner.0.is_null()
                    && GetWindowThreadProcessId(owner, Some(&mut pid)) != 0
                    && pid == std::process::id()
                    && OpenClipboard(Some(owner)).is_ok()
                {
                    if GetClipboardSequenceNumber() == sequence {
                        let _ = EmptyClipboard();
                    }
                    let _ = CloseClipboard();
                }
            },
        }
    }

    fn write_clipboard_utf16(units: &[u16], expected_sequence: Option<u32>) -> Result<u32, String> {
        let with_null: Vec<u16> = if units.last() == Some(&0) {
            units.to_vec()
        } else {
            units.iter().copied().chain(std::iter::once(0)).collect()
        };
        let byte_len = with_null.len() * 2;

        unsafe {
            let owner = crate::overlay::clipboard_owner();
            let mut pid = 0;
            if owner.0.is_null()
                || GetWindowThreadProcessId(owner, Some(&mut pid)) == 0
                || pid != std::process::id()
            {
                return Err("Decibeat's clipboard window is unavailable.".into());
            }
            let mut opened = false;
            for _ in 0..8 {
                if OpenClipboard(Some(owner)).is_ok() {
                    opened = true;
                    break;
                }
                thread::sleep(Duration::from_millis(15));
            }
            if !opened {
                return Err("Clipboard is busy — could not open for pasting.".to_string());
            }

            let res = (|| {
                if expected_sequence.is_some_and(|n| GetClipboardSequenceNumber() != n) {
                    return Err("Clipboard changed.".into());
                }
                let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len)
                    .map_err(|err| format!("Failed to allocate clipboard memory: {err}"))?;
                let dest = GlobalLock(hmem) as *mut u16;
                if dest.is_null() {
                    let _ = GlobalFree(Some(hmem));
                    return Err("Failed to lock clipboard memory".to_string());
                }
                ptr::copy_nonoverlapping(with_null.as_ptr(), dest, with_null.len());
                let _ = GlobalUnlock(hmem);
                if EmptyClipboard().is_err() {
                    let _ = GlobalFree(Some(hmem));
                    return Err("Couldn't prepare the clipboard.".into());
                }
                // On success Windows owns hmem; on failure free it to avoid leaking.
                if let Err(err) = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hmem.0))) {
                    let _ = GlobalFree(Some(hmem));
                    return Err(format!("Failed to set clipboard Unicode text: {err}"));
                }
                Ok(GetClipboardSequenceNumber())
            })();
            let _ = CloseClipboard();
            res
        }
    }

    fn send_ctrl_v() -> Result<(), String> {
        send_chord(VK_V, true)
    }
    fn send_chord(key: VIRTUAL_KEY, ctrl: bool) -> Result<(), String> {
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
            make_key(key, Default::default()),
            make_key(key, KEYEVENTF_KEYUP),
            make_key(VK_CONTROL, KEYEVENTF_KEYUP),
        ];
        let inputs = if ctrl { &inputs[..] } else { &inputs[1..3] };
        let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent != inputs.len() as u32 {
            return Err(
                "Windows could not deliver the shortcut (target window may be elevated)."
                    .to_string(),
            );
        }
        Ok(())
    }

    // Runtime identity distinguishes fields in browser/modern apps that share an
    // HWND. Copy the COM SAFEARRAY safely and destroy it on every path.
    fn runtime_id(
        field: &windows::Win32::UI::Accessibility::IUIAutomationElement,
    ) -> Option<Vec<i32>> {
        use windows::Win32::System::Com::SAFEARRAY;
        #[link(name = "oleaut32")]
        unsafe extern "system" {
            #[link_name = "SafeArrayGetElement"]
            fn safe_array_get_element(
                array: *mut SAFEARRAY,
                index: *const i32,
                value: *mut std::ffi::c_void,
            ) -> windows::core::HRESULT;
            #[link_name = "SafeArrayDestroy"]
            fn safe_array_destroy(array: *mut SAFEARRAY) -> windows::core::HRESULT;
        }
        struct OwnedArray(*mut SAFEARRAY);
        impl Drop for OwnedArray {
            fn drop(&mut self) {
                unsafe {
                    let _ = safe_array_destroy(self.0);
                }
            }
        }
        unsafe {
            let array = field.GetRuntimeId().ok()?;
            if array.is_null() {
                return None;
            }
            let _owned = OwnedArray(array);
            let header = &*array;
            if header.cDims != 1 || header.cbElements != 4 {
                return None;
            }
            let bound = header.rgsabound[0];
            if !(1..=128).contains(&bound.cElements) {
                return None;
            }
            let mut parts = Vec::with_capacity(bound.cElements as usize);
            for offset in 0..bound.cElements {
                let index = bound.lLbound.checked_add(offset as i32)?;
                let mut value = 0i32;
                safe_array_get_element(array, &index, (&mut value as *mut i32).cast())
                    .ok()
                    .ok()?;
                parts.push(value);
            }
            Some(parts)
        }
    }

    // Neither field contents nor names are saved. A usable accessible cursor
    // requires explicit text-editability and a single measurable selection.
    fn accessible_cursor(pid: u32) -> Option<ActionCursor> {
        use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Accessibility::*;
        struct Apartment(bool);
        impl Drop for Apartment {
            fn drop(&mut self) {
                if self.0 {
                    unsafe { CoUninitialize() }
                }
            }
        }
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            if hr.is_err() && hr != RPC_E_CHANGED_MODE {
                return None;
            }
            let _apartment = Apartment(hr.is_ok());
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let field = automation.GetFocusedElement().ok()?;
            if field.CurrentProcessId().ok()? as u32 != pid
                || field.CurrentIsPassword().ok()?.as_bool()
                || !field.CurrentIsEnabled().ok()?.as_bool()
                || !field.CurrentHasKeyboardFocus().ok()?.as_bool()
            {
                return None;
            }
            let value: IUIAutomationValuePattern =
                field.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
            if value.CurrentIsReadOnly().ok()?.as_bool() {
                return None;
            }
            let pattern: IUIAutomationTextPattern =
                field.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            let selections = pattern.GetSelection().ok()?;
            if selections.Length().ok()? != 1 {
                return None;
            }
            let range = selections.GetElement(0).ok()?;
            let document = pattern.DocumentRange().ok()?;
            // UIA reports characters moved; unlike GetText(-1), this reads no
            // unrelated editor content. Unknown/truncated offsets fail closed.
            const CAP: i32 = 1_000_000;
            let offset = |endpoint| -> Option<i32> {
                let copy = range.Clone().ok()?;
                let already_at_start = copy
                    .CompareEndpoints(endpoint, &document, TextPatternRangeEndpoint_Start)
                    .ok()?
                    == 0;
                let moved = copy
                    .MoveEndpointByUnit(endpoint, TextUnit_Character, -CAP)
                    .ok()?;
                if moved > 0 || moved <= -CAP || (moved == 0 && !already_at_start) {
                    return None;
                }
                if copy
                    .CompareEndpoints(endpoint, &document, TextPatternRangeEndpoint_Start)
                    .ok()?
                    != 0
                {
                    return None;
                }
                Some(-moved)
            };
            Some(ActionCursor::Accessible {
                runtime_id: runtime_id(&field)?,
                start: offset(TextPatternRangeEndpoint_Start)?,
                end: offset(TextPatternRangeEndpoint_End)?,
            })
        }
    }

    // Check only the expected span immediately before the caret. Never log editor content.
    fn matches_paste(
        text: &str,
        protected: &mut bool,
        expected_runtime: Option<&[i32]>,
        whole: bool,
    ) -> Option<bool> {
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
                *protected = true;
                return None;
            }
            if let Some(expected) = expected_runtime {
                if runtime_id(&field)?.as_slice() != expected {
                    return None;
                }
            }
            let pattern: IUIAutomationTextPattern =
                field.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            if whole {
                let limit = i32::try_from(text.encode_utf16().count())
                    .ok()?
                    .checked_add(2)?;
                let actual = pattern
                    .DocumentRange()
                    .ok()?
                    .GetText(limit)
                    .ok()?
                    .to_string();
                return Some(super::windows_lines(&actual) == super::windows_lines(text));
            }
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

    // Action's clipboard-backed path also bounds preflight and post-paste
    // verification. No actual input operation ever runs on the probe worker.
    fn action_matches_paste(
        text: &str,
        protected: &mut bool,
        expected_runtime: Option<&[i32]>,
    ) -> Option<bool> {
        let text = text.to_owned();
        let expected = expected_runtime.map(<[i32]>::to_vec);
        let (matched, password) = bounded_accessibility_probe(move || {
            let mut password = false;
            let matched = matches_paste(&text, &mut password, expected.as_deref(), false);
            (matched, password)
        })?;
        *protected = password;
        matched
    }

    // Edit and RichEdit accept Unicode replacements directly, without a clipboard
    // round trip. Do not replay a timed-out edit: Windows may still deliver it.
    const EM_GETSEL: u32 = 0x00b0;
    const EM_REPLACESEL: u32 = 0x00c2;
    fn edit_message(edit: HWND, msg: u32, wp: usize, lp: isize) -> Option<usize> {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            SendMessageTimeoutW, SMTO_ABORTIFHUNG, SMTO_BLOCK,
        };
        let mut result = 0;
        let sent = unsafe {
            SendMessageTimeoutW(
                edit,
                msg,
                WPARAM(wp),
                LPARAM(lp),
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                500,
                Some(&mut result),
            )
        };
        (sent.0 != 0).then_some(result)
    }

    fn edit_selection(edit: HWND) -> Option<(u32, u32)> {
        let (mut start, mut end) = (u32::MAX, u32::MAX);
        edit_message(
            edit,
            EM_GETSEL,
            (&mut start as *mut u32) as usize,
            (&mut end as *mut u32) as isize,
        )?;
        (start != u32::MAX && end != u32::MAX).then_some((start, end))
    }

    // None = a different control implementation, Some(false) = known protected
    // or read-only edit. Never fall through from the latter to global Ctrl+V.
    fn native_editable(edit: HWND) -> Option<bool> {
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongW, ES_PASSWORD, ES_READONLY, GWL_STYLE, WS_DISABLED,
        };
        if edit.0.is_null() {
            return None;
        }
        let mut name = [0u16; 64];
        let n = unsafe { GetClassNameW(edit, &mut name) };
        if n <= 0 {
            return None;
        }
        let class = String::from_utf16_lossy(&name[..n as usize]).to_ascii_lowercase();
        if !matches!(
            class.as_str(),
            "edit" | "richedit20w" | "richedit50w" | "richeditd2dpt" | "richeditd2d"
        ) {
            return None;
        }
        let style = unsafe { GetWindowLongW(edit, GWL_STYLE) };
        Some(style & (ES_PASSWORD | ES_READONLY | WS_DISABLED.0 as i32) == 0)
    }

    #[cfg(test)]
    fn native_edit(
        edit: HWND,
        text: &str,
        focused: impl Fn() -> bool,
    ) -> Option<Result<super::PasteOutcome, String>> {
        native_edit_expected(edit, text, focused, None)
    }

    fn native_edit_expected(
        edit: HWND,
        text: &str,
        focused: impl Fn() -> bool,
        expected_selection: Option<(u32, u32)>,
    ) -> Option<Result<super::PasteOutcome, String>> {
        if !native_editable(edit)? {
            return Some(Err("The selected field cannot receive text.".into()));
        }
        let (start, end) = edit_selection(edit)?;
        if expected_selection.is_some_and(|original| original != (start, end)) {
            return Some(Err("The editor selection changed.".into()));
        }
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        if !focused() {
            return Some(Err("Destination changed.".into()));
        }
        // Recheck position after the foreground check; a click within the same
        // editor must not redirect a generated reply to the new selection.
        if expected_selection.is_some() && edit_selection(edit) != expected_selection {
            return Some(Err("The editor selection changed.".into()));
        }
        // EM_GETSEL is an external query: recheck foreground after it returns.
        if expected_selection.is_some() && !focused() {
            return Some(Err("Destination changed.".into()));
        }
        if edit_message(edit, EM_REPLACESEL, 1, wide.as_ptr() as isize).is_none() {
            return Some(if expected_selection.is_some() {
                Ok(super::PasteOutcome::Unverified)
            } else {
                Err("Windows could not confirm the edit.".into())
            });
        }
        // The message may already have been delivered. Loss of focus now is
        // unconfirmed, never a reason to send the same text again.
        if expected_selection.is_some() && !focused() {
            return Some(Ok(super::PasteOutcome::Unverified));
        }
        let expected = (wide.len() - 1) as u32;
        let normalized = expected - text.matches("\r\n").count() as u32;
        let accepted = edit_selection(edit).is_some_and(|(a, b)| {
            a == b && (a == start.saturating_add(expected) || a == start.saturating_add(normalized))
        }) && (expected_selection.is_none() || focused());
        Some(if accepted {
            Ok(super::PasteOutcome::Confirmed)
        } else if expected_selection.is_some() {
            Ok(super::PasteOutcome::Unverified)
        } else {
            Err("The editor did not confirm the full reply.".into())
        })
    }

    fn same_editor(a: &TargetWindow, b: &TargetWindow) -> bool {
        use super::ActionCursor::*;
        super::same_destination(a, b.hwnd, b.process_id, b.focused_control)
            && match (&a.action_cursor, &b.action_cursor) {
                (Some(Native { .. }), Some(Native { .. })) => true,
                (
                    Some(Accessible { runtime_id: x, .. }),
                    Some(Accessible { runtime_id: y, .. }),
                ) => x == y,
                _ => false,
            }
    }

    fn unmodified() -> bool {
        [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
            .iter()
            .all(|key| unsafe { GetAsyncKeyState(key.0 as i32) >= 0 })
    }

    fn current_field(reference: &TargetWindow) -> Option<TargetWindow> {
        capture_action_destination().filter(|now| same_editor(reference, now))
    }

    // Refresh selection only in the same verified editor after our own writing.
    pub fn refresh_action_destination(reference: &TargetWindow) -> Option<TargetWindow> {
        current_field(reference).filter(|now| {
            now.title.trim_start_matches('*') == reference.title.trim_start_matches('*')
        })
    }

    // Compare a bounded span locally. Never log, persist or send the field contents.
    pub fn draft_matches(reference: &TargetWindow, text: &str) -> bool {
        let Some(now) = current_field(reference) else {
            return false;
        };
        match now.action_cursor {
            Some(super::ActionCursor::Native { .. }) => {
                let field = HWND(now.focused_control as *mut _);
                native_field_matches(field, text)
            }
            Some(super::ActionCursor::Accessible { runtime_id, .. }) => {
                let expected = text.to_string();
                bounded_accessibility_probe(move || {
                    matches_paste(&expected, &mut false, Some(&runtime_id), true)
                }) == Some(Some(true))
            }
            None => false,
        }
    }

    fn native_field_matches(field: HWND, text: &str) -> bool {
        let mut buf = vec![0u16; super::windows_lines(text).encode_utf16().count() + 3];
        let Some(n) = edit_message(field, 0x000D, buf.len(), buf.as_mut_ptr() as isize) else {
            return false;
        };
        n < buf.len() - 1
            && super::windows_lines(&String::from_utf16_lossy(&buf[..n]))
                == super::windows_lines(text)
    }

    pub fn can_revise(previous: &TargetWindow, field: &TargetWindow, text: &str) -> bool {
        same_editor(previous, field)
            && previous.title.trim_start_matches('*') == field.title.trim_start_matches('*')
            && draft_matches(field, text)
    }

    pub fn select_previous(
        previous: &TargetWindow,
        field: &TargetWindow,
        text: &str,
    ) -> Option<TargetWindow> {
        if !can_revise(previous, field, text) || !unmodified() {
            return None;
        }
        let now = current_field(field)?;
        if field.action_cursor != now.action_cursor || field.title != now.title {
            return None;
        }
        match field.action_cursor.as_ref()? {
            super::ActionCursor::Native { .. } => {
                edit_message(HWND(field.focused_control as *mut _), 0xb1, 0, -1)?;
            }
            super::ActionCursor::Accessible { .. } => {
                use windows::Win32::UI::Input::KeyboardAndMouse::VK_A;
                send_chord(VK_A, true).ok()?;
                thread::sleep(Duration::from_millis(80));
            }
        }
        let selected = current_field(field)?;
        let (start, end) = match selected.action_cursor.as_ref()? {
            super::ActionCursor::Native { start, end } => (*start as usize, *end as usize),
            super::ActionCursor::Accessible { start, end, .. } => (*start as usize, *end as usize),
        };
        let simple = text.replace("\r\n", "\n");
        if start != 0
            || ![
                simple.chars().count(),
                simple.encode_utf16().count(),
                super::windows_lines(text).encode_utf16().count(),
            ]
            .contains(&end)
            || !draft_matches(field, text)
        {
            return None;
        }
        Some(selected)
    }

    pub fn review_enter(field: &TargetWindow, text: &str, session: u64) -> &'static str {
        use windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN;
        use windows::Win32::UI::WindowsAndMessaging::{
            MessageBoxW, IDYES, MB_DEFBUTTON2, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
        };
        let valid = || crate::auth::control_session() == Some(session);
        let Some(before) = current_field(field) else {
            return "Not sent · Check the draft";
        };
        if !valid()
            || text.chars().count() > 900
            || !draft_matches(&before, text)
            || before.title != field.title
            || !crate::computer_use::writing::chat_title(&before.title)
        {
            return "Not sent · Review manually";
        }
        let start = std::time::Instant::now();
        let message=format!("Check the open chat in {}.\n\n{}\n\nPress Enter here? This may send the message immediately.",before.title,text);
        let prompt: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
        let approved = unsafe {
            MessageBoxW(
                None,
                PCWSTR(prompt.as_ptr()),
                windows::core::w!("Decibeat · Review before Enter"),
                MB_YESNO | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST,
            )
        } == IDYES;
        if !approved {
            return "Cancelled · Draft kept";
        }
        thread::sleep(Duration::from_millis(160));
        if start.elapsed() > Duration::from_secs(60) || !valid() || !draft_matches(&before, text) {
            return "Not sent · Review manually";
        }
        let Some(now) = current_field(&before) else {
            return "Not sent · Focus changed";
        };
        if now.action_cursor != before.action_cursor
            || now.title != before.title
            || !unmodified()
            || !valid()
            || unsafe { GetForegroundWindow() }.0 as isize != before.hwnd
        {
            return "Not sent · Target changed";
        }
        if send_chord(VK_RETURN, false).is_ok() {
            "Enter pressed · Check chat"
        } else {
            "Check chat · No retry"
        }
    }

    pub fn inject_text(
        text: &str,
        target: Option<&TargetWindow>,
        action: bool,
        expected_clipboard_sequence: Option<u32>,
    ) -> Result<super::PasteOutcome, String> {
        use super::PasteOutcome;
        if text.is_empty() || text.contains('\0') {
            return Err("Invalid text.".into());
        }
        let win = target.ok_or("No destination window.")?;
        let hwnd = HWND(win.hwnd as *mut std::ffi::c_void);
        let focused = || {
            let current = unsafe { GetForegroundWindow() };
            if current != hwnd || !is_external_window(win.hwnd) {
                return false;
            }
            let (pid, control) = focus_identity(current);
            if action {
                super::same_destination(win, current.0 as isize, pid, control)
            } else {
                super::same_dictation_destination(win, current.0 as isize, pid, control)
            }
        };
        if !focused() {
            return Err("Destination changed.".into());
        }
        let text = super::windows_lines(text);
        let field = HWND(win.focused_control as *mut std::ffi::c_void);
        let cursor = if action {
            Some(
                win.action_cursor
                    .as_ref()
                    .ok_or("No verified editor cursor.")?,
            )
        } else {
            None
        };
        let expected_native = match cursor {
            Some(ActionCursor::Native { start, end }) => Some((*start, *end)),
            _ => None,
        };
        if !action || expected_native.is_some() {
            if let Some(result) = native_edit_expected(field, &text, focused, expected_native) {
                return result;
            }
            if action {
                return Err("The native editor is no longer available.".into());
            }
        }
        let expected_runtime = match cursor {
            Some(ActionCursor::Accessible { runtime_id, .. }) => Some(runtime_id.as_slice()),
            _ => None,
        };
        // Be conservative when UIA can't establish a usable text field. The
        // caller can put a safe generated result on the clipboard for manual paste.
        let cursor_still_matches = || {
            focused() && (!action || (capture_action_cursor(win).as_ref() == cursor && focused()))
        };
        if action && !cursor_still_matches() {
            return Err("Destination or selection changed.".into());
        }
        let mut protected = false;
        // Bound UIA queries for both modes so sluggish Electron/Chromium trees
        // never stall Refining indefinitely.
        let before = action_matches_paste(&text, &mut protected, expected_runtime);
        if protected || (action && before != Some(false)) {
            return Err("No unambiguous editable destination.".into());
        }
        // Wait for a stop shortcut to be released instead of synthesizing key-up
        // events for keys the user is holding. Dictate waits longer because
        // Ctrl+Alt+Space releases often exceed 450 ms.
        let modifiers_down = || {
            [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
                .iter()
                .any(|vk| unsafe { GetAsyncKeyState(vk.0 as i32) < 0 })
        };
        let modifier_polls = if action { 30 } else { 80 };
        for _ in 0..modifier_polls {
            if !modifiers_down() {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        if !cursor_still_matches() || modifiers_down() {
            return Err("Destination or shortcut changed.".into());
        }
        let previous_action = if action {
            Some(recoverable_clipboard()?)
        } else {
            None
        };
        let previous = if action { None } else { read_clipboard_utf16() };
        let expected_sequence = if action {
            Some(expected_clipboard_sequence.ok_or("Clipboard identity unavailable.")?)
        } else {
            None
        };
        let seq =
            write_clipboard_utf16(&text.encode_utf16().collect::<Vec<_>>(), expected_sequence)?;
        // Check the same cursor *after* preparing the clipboard, immediately
        // before the sole Ctrl+V dispatch.
        if !cursor_still_matches()
            || modifiers_down()
            || unsafe { GetClipboardSequenceNumber() } != seq
            || !focused()
        {
            return Ok(if unsafe { GetClipboardSequenceNumber() } == seq {
                PasteOutcome::CopiedWithoutPaste
            } else {
                // User copied newer data; the caller must not overwrite it.
                PasteOutcome::Unverified
            });
        }
        let sent = send_ctrl_v();
        let mut confirmed = false;
        if sent.is_ok() && before == Some(false) {
            for delay in [65, 135, 250] {
                thread::sleep(Duration::from_millis(delay));
                if !focused() {
                    break;
                }
                let matched = action_matches_paste(&text, &mut protected, expected_runtime);
                if matched == Some(true) && focused() {
                    confirmed = true;
                    break;
                }
            }
        }
        // A delivered Ctrl+V is not proof of insertion. Never automatically send
        // it twice. Keep unconfirmed text on the clipboard unless the user has
        // already copied something newer.
        let still_ours = unsafe { GetClipboardSequenceNumber() } == seq;
        match super::post_paste_plan(confirmed, still_ours) {
            super::PostPastePlan::KeepOnClipboard => {
                return Ok(if sent.is_err() {
                    PasteOutcome::CopiedWithoutPaste
                } else {
                    PasteOutcome::AvailableOnClipboard
                });
            }
            super::PostPastePlan::LeaveNewerClipboard => return Ok(PasteOutcome::Unverified),
            super::PostPastePlan::ConfirmAndRestore => {}
        }
        if let Some(snapshot) = previous_action {
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(650));
                restore_action_clipboard(snapshot, seq);
            });
        } else if let Some(prev) = previous {
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(650));
                if unsafe { GetClipboardSequenceNumber() } == seq {
                    let _ = write_clipboard_utf16(&prev, Some(seq));
                }
            });
        }
        Ok(PasteOutcome::Confirmed)
    }

    #[test]
    fn cursor_rejects_another_window_process_or_control() {
        let original = TargetWindow {
            hwnd: 11,
            process_id: 22,
            focused_control: 33,
            title: String::new(),
            action_cursor: None,
        };
        assert!(super::same_destination(&original, 11, 22, 33));
        for (w, p, c) in [
            (12, 22, 33),
            (11, 23, 33),
            (11, 22, 34),
            (11, 22, 0),
            (0, 0, 0),
        ] {
            assert!(!super::same_destination(&original, w, p, c));
        }
        let mut missing = original.clone();
        missing.focused_control = 0;
        assert!(!super::same_destination(&missing, 11, 22, 0));
        // Dictate allows missing child hwndFocus (common in Electron/Chromium)
        // when the foreground window and PID match, but still rejects another
        // non-zero child control, window, or process.
        assert!(super::same_dictation_destination(&missing, 11, 22, 0));
        assert!(super::same_dictation_destination(&original, 11, 22, 0));
        assert!(super::same_dictation_destination(&missing, 11, 22, 33));
        assert!(!super::same_dictation_destination(&original, 11, 22, 34));
        assert!(!super::same_dictation_destination(&missing, 12, 22, 0));
        assert!(!super::same_dictation_destination(&missing, 11, 23, 0));
    }

    #[test]
    fn post_paste_plan_never_wipes_unconfirmed_clipboard() {
        use super::{post_paste_plan, PostPastePlan};
        assert_eq!(
            post_paste_plan(true, true),
            PostPastePlan::ConfirmAndRestore
        );
        assert_eq!(
            post_paste_plan(true, false),
            PostPastePlan::ConfirmAndRestore
        );
        assert_eq!(post_paste_plan(false, true), PostPastePlan::KeepOnClipboard);
        assert_eq!(
            post_paste_plan(false, false),
            PostPastePlan::LeaveNewerClipboard
        );
    }

    #[test]
    fn bounded_uia_probe_refuses_second_worker_when_provider_stalls() {
        let (release, blocked) = std::sync::mpsc::channel::<()>();
        let first = bounded_accessibility_probe(move || {
            let _ = blocked.recv();
            1
        });
        assert_eq!(first, None);
        // The first probe is still blocked and the second operation must not run.
        assert_eq!(
            bounded_accessibility_probe(|| panic!("second probe ran")),
            None::<()>
        );
        release.send(()).unwrap();
        for _ in 0..100 {
            if !UIA_PROBE_RUNNING.load(Ordering::Acquire) {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        // The worker can recover after the external provider eventually returns.
        assert_eq!(bounded_accessibility_probe(|| 2), Some(2));
    }

    #[test]
    fn accessible_cursor_distinguishes_fields_and_selections_sharing_hwnd() {
        let original = ActionCursor::Accessible {
            runtime_id: vec![1, 2, 3],
            start: 2,
            end: 2,
        };
        assert_eq!(original, original.clone());
        assert_ne!(
            original,
            ActionCursor::Accessible {
                runtime_id: vec![1, 2, 4],
                start: 2,
                end: 2
            },
        );
        assert_ne!(
            original,
            ActionCursor::Accessible {
                runtime_id: vec![1, 2, 3],
                start: 1,
                end: 4
            },
        );
    }

    #[test]
    fn cursor_inserts_multiline_email_once_without_touching_the_clipboard() {
        check_cursor_in_editor(windows::core::w!("EDIT"));
    }

    #[test]
    fn cursor_inserts_in_another_process() {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, PeekMessageW, ES_MULTILINE, PM_REMOVE, WINDOW_STYLE,
            WS_POPUP,
        };
        const FIXTURE: &str = "DECIBEAT_TEST_ISOLATED_EDITOR";
        const EMAIL: &str = "Hello,\r\nमीटिंग कल है।\r\nThanks!";
        if std::env::var_os(FIXTURE).is_some() {
            // A private, invisible editor with its own message pump. Never give
            // this window foreground focus, open a document, or use the clipboard.
            let edit = unsafe {
                CreateWindowExW(
                    Default::default(),
                    w!("EDIT"),
                    w!("before|after"),
                    WS_POPUP | WINDOW_STYLE(ES_MULTILINE as u32),
                    0,
                    0,
                    500,
                    300,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .unwrap();
            edit_message(edit, 0xb1, 7, 7).unwrap();
            println!("fixture={}", edit.0 as isize);
            let start = std::time::Instant::now();
            let mut buffer = [0u16; 256];
            let expected = format!("before|{EMAIL}after");
            let mut received = None;
            while start.elapsed() < Duration::from_secs(5) {
                let _ = unsafe { PeekMessageW(&mut MSG::default(), None, 0, 0, PM_REMOVE) };
                let n = unsafe { GetWindowTextW(edit, &mut buffer) };
                if String::from_utf16_lossy(&buffer[..n as usize]) == expected {
                    if received
                        .get_or_insert_with(std::time::Instant::now)
                        .elapsed()
                        > Duration::from_millis(250)
                    {
                        unsafe { DestroyWindow(edit).unwrap() };
                        return;
                    }
                } else {
                    assert!(received.is_none(), "the editor changed after insertion");
                }
                thread::sleep(Duration::from_millis(3));
            }
            panic!("did not receive the expected synthetic text");
        }
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "win32_ops::platform::cursor_inserts_in_another_process",
                "--nocapture",
            ])
            .env(FIXTURE, "1")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let raw: isize = (&mut output)
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.split_once("fixture=")?.1.trim().parse().ok())
            .unwrap();
        let edit = HWND(raw as *mut _);
        let belongs_to_child = || {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(edit, Some(&mut pid)) };
            pid == child.id()
        };
        assert!(belongs_to_child());
        let result = native_edit(edit, EMAIL, belongs_to_child);
        let status = child.wait().unwrap();
        assert_eq!(result, Some(Ok(super::PasteOutcome::Confirmed)));
        assert!(status.success());
    }

    #[test]
    fn cursor_rich_edit_inserts_multiline_email_once() {
        use windows::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
        let library = unsafe {
            LoadLibraryExW(
                windows::core::w!("msftedit.dll"),
                None,
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        }
        .expect("load the Windows RichEdit control");
        check_cursor_in_editor(windows::core::w!("RichEdit50W"));
        unsafe { windows::Win32::Foundation::FreeLibrary(library).unwrap() };
    }

    #[cfg(test)]
    fn check_cursor_in_editor(class: windows::core::PCWSTR) {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, ES_MULTILINE, WINDOW_STYLE, WS_POPUP,
        };
        // Real native Windows edit control, never made visible or given global focus.
        // All messages below target this test's own window on this thread.
        let edit = unsafe {
            CreateWindowExW(
                Default::default(),
                class,
                w!("before|after"),
                WS_POPUP | WINDOW_STYLE(ES_MULTILINE as u32),
                0,
                0,
                500,
                300,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create an isolated Windows editor");
        let read = || {
            let mut buf = [0u16; 256];
            let len = unsafe { GetWindowTextW(edit, &mut buf) };
            String::from_utf16_lossy(&buf[..len as usize])
        };
        const EM_SETSEL: u32 = 0xb1;
        edit_message(edit, EM_SETSEL, 7, 7).unwrap();
        assert_eq!(edit_selection(edit), Some((7, 7)));
        let email = super::windows_lines("Hello team,\nमीटिंग कल है।\r\nThanks!");
        assert_eq!(email, "Hello team,\r\nमीटिंग कल है।\r\nThanks!");
        assert!(native_edit(edit, &email, || false).unwrap().is_err());
        assert_eq!(read(), "before|after");
        assert!(native_edit_expected(edit, &email, || true, Some((0, 0)))
            .unwrap()
            .is_err());
        assert_eq!(read(), "before|after");
        // Simulate losing foreground during the second native selection check.
        let calls = std::cell::Cell::new(0);
        let focus_until_selection_check = || {
            calls.set(calls.get() + 1);
            calls.get() == 1
        };
        assert!(
            native_edit_expected(edit, &email, focus_until_selection_check, Some((7, 7)))
                .unwrap()
                .is_err()
        );
        assert_eq!(read(), "before|after");
        assert_eq!(
            native_edit(edit, &email, || true),
            Some(Ok(super::PasteOutcome::Confirmed))
        );
        assert_eq!(read(), format!("before|{email}after"));
        edit_message(edit, EM_SETSEL, 0, 6).unwrap();
        assert_eq!(
            native_edit(edit, "Intro", || true),
            Some(Ok(super::PasteOutcome::Confirmed))
        );
        assert_eq!(read(), format!("Intro|{email}after"));
        assert!(native_field_matches(edit, &format!("Intro|{email}after")));
        assert!(!native_field_matches(edit, &format!("Intro|{email}")));
        assert!(!native_field_matches(
            edit,
            &format!("Changed|{email}after")
        ));
        // Simulate foreground loss just after dispatch. The fixture receives
        // the text exactly once, but the returned outcome must be unverified.
        edit_message(edit, EM_SETSEL, 0, 0).unwrap();
        let calls = std::cell::Cell::new(0);
        let focus_through_dispatch = || {
            calls.set(calls.get() + 1);
            calls.get() <= 2
        };
        assert_eq!(
            native_edit_expected(edit, "!", focus_through_dispatch, Some((0, 0))),
            Some(Ok(super::PasteOutcome::Unverified))
        );
        assert_eq!(read(), format!("!Intro|{email}after"));
        const EM_SETREADONLY: u32 = 0xcf;
        edit_message(edit, EM_SETREADONLY, 1, 0).unwrap();
        assert!(native_edit(edit, "blocked", || true).unwrap().is_err());
        assert_eq!(read(), format!("!Intro|{email}after"));
        edit_message(edit, EM_SETREADONLY, 0, 0).unwrap();
        // Replace the full verified draft in one edit without a destructive clear.
        assert!(native_field_matches(edit, &format!("!Intro|{email}after")));
        edit_message(edit, EM_SETSEL, 0, -1).unwrap();
        assert_eq!(
            native_edit(edit, "Friday at 4 PM", || true),
            Some(Ok(super::PasteOutcome::Confirmed))
        );
        assert_eq!(read(), "Friday at 4 PM");
        unsafe { DestroyWindow(edit).unwrap() };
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

    type BindingRequest = (HotkeyBindings, std::sync::mpsc::Sender<Result<(), String>>);
    static REBIND: std::sync::Mutex<Option<BindingRequest>> = std::sync::Mutex::new(None);

    fn register_bindings(b: &HotkeyBindings) -> Vec<String> {
        let keys = [
            (HOTKEY_ID_REFINED, &b.refined),
            (HOTKEY_ID_RAW, &b.raw),
            (HOTKEY_ID_TOGGLE_LANG, &b.toggle_lang),
            (HOTKEY_ID_CYCLE_LANG, &b.cycle_lang),
            (HOTKEY_ID_MODE_DICTATE, &b.mode_dictate),
            (HOTKEY_ID_MODE_ACTION, &b.mode_action),
            (HOTKEY_ID_MODE_CONTROL, &b.mode_control),
            (HOTKEY_ID_MODE_RESEARCH, &b.mode_research),
        ];
        // Release the whole previous set before assigning a key to a different mode.
        for (id, _) in keys {
            let _ = unsafe { UnregisterHotKey(None, id) };
        }
        keys.into_iter()
            .filter_map(|(id, spec)| {
                if spec.is_empty() {
                    return None;
                }
                let registered = parse_hotkey(spec)
                    .is_ok_and(|(mods, vk)| unsafe { RegisterHotKey(None, id, mods, vk).is_ok() });
                (!registered).then(|| spec.clone())
            })
            .collect()
    }

    fn update_bindings(current: &mut HotkeyBindings, next: HotkeyBindings) -> Result<(), String> {
        try_bindings(current, next, register_bindings)
    }

    fn try_bindings(
        current: &mut HotkeyBindings,
        next: HotkeyBindings,
        register: impl Fn(&HotkeyBindings) -> Vec<String>,
    ) -> Result<(), String> {
        let previous = super::hotkey_conflicts();
        let conflicts = register(&next);
        let mut status = super::HOTKEY_CONFLICTS
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(key) = conflicts.iter().find(|key| !previous.contains(key)) {
            *status = register(current);
            return Err(format!("Windows couldn’t register {key}. Choose a different shortcut or close the app using it."));
        }
        *current = next;
        *status = conflicts;
        Ok(())
    }

    #[test]
    fn recording_shortcut_conflict_restores_previous_binding() {
        let mut current = HotkeyBindings::from(&crate::settings::AppSettings::default());
        let mut next = current.clone();
        next.refined = "F9".into();
        let occupied = |b: &HotkeyBindings| {
            if b.refined == "F9" {
                vec!["F9".into()]
            } else {
                vec![]
            }
        };
        assert!(try_bindings(&mut current, next.clone(), occupied)
            .unwrap_err()
            .contains("F9"));
        assert_eq!(current.refined, "Ctrl+Alt+Space");
        assert!(super::hotkey_conflicts().is_empty());
        try_bindings(&mut current, next, |_| vec![]).unwrap();
        assert_eq!(current.refined, "F9");
    }

    #[test]
    #[ignore = "temporarily registers the Windows recording shortcut"]
    fn recording_shortcut_windows_registration_and_conflict() {
        let mut current = HotkeyBindings::from(&crate::settings::AppSettings::default());
        for key in [
            &mut current.raw,
            &mut current.toggle_lang,
            &mut current.cycle_lang,
            &mut current.mode_dictate,
            &mut current.mode_action,
            &mut current.mode_control,
            &mut current.mode_research,
        ] {
            key.clear();
        }
        let (mods, vk) = parse_hotkey(&current.refined).unwrap();
        unsafe { RegisterHotKey(None, HOTKEY_ID_REFINED, mods, vk) }
            .expect("Windows could not register Ctrl+Alt+Space");
        assert!(unsafe { RegisterHotKey(None, 99, mods, vk) }.is_err());
        unsafe { UnregisterHotKey(None, HOTKEY_ID_REFINED).unwrap() };
        unsafe { RegisterHotKey(None, 99, mods, vk).unwrap() };
        let next = current.clone();
        current.refined.clear();
        assert!(update_bindings(&mut current, next.clone()).is_err());
        assert!(current.refined.is_empty());
        unsafe { UnregisterHotKey(None, 99).unwrap() };
        update_bindings(&mut current, next).unwrap();
        unsafe { UnregisterHotKey(None, HOTKEY_ID_REFINED).unwrap() };
    }

    pub fn spawn_hotkey_listener<F>(initial: HotkeyBindings, on_trigger: F) -> Result<(), String>
    where
        F: Fn(HotkeyAction) + Send + 'static,
    {
        let (ready, started) = std::sync::mpsc::channel();
        thread::Builder::new()
            .name("decibeat-hotkey".to_string())
            .spawn(move || {
                let tid = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
                let mut current = initial;
                *super::HOTKEY_CONFLICTS
                    .lock()
                    .unwrap_or_else(|p| p.into_inner()) = register_bindings(&current);
                HOTKEY_THREAD_ID.store(tid, Ordering::SeqCst);
                let _ = ready.send(());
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
                            HOTKEY_ID_MODE_RESEARCH => on_trigger(HotkeyAction::ModeResearch),
                            _ => {}
                        }
                    } else if msg.message == WM_REBIND_HOTKEY {
                        let mut pending = REBIND.lock().unwrap_or_else(|p| p.into_inner());
                        if let Some((next, response)) = pending.take() {
                            let _ = response.send(update_bindings(&mut current, next));
                        }
                    }
                }
                HOTKEY_THREAD_ID.store(0, Ordering::SeqCst);

                for id in [
                    HOTKEY_ID_REFINED,
                    HOTKEY_ID_RAW,
                    HOTKEY_ID_TOGGLE_LANG,
                    HOTKEY_ID_CYCLE_LANG,
                    HOTKEY_ID_MODE_DICTATE,
                    HOTKEY_ID_MODE_ACTION,
                    HOTKEY_ID_MODE_CONTROL,
                    HOTKEY_ID_MODE_RESEARCH,
                ] {
                    let _ = unsafe { UnregisterHotKey(None, id) };
                }
            })
            .map_err(|err| format!("Failed to spawn hotkey listener thread: {err}"))?;
        started
            .recv()
            .map_err(|_| "Windows shortcut listener stopped.".to_string())
    }

    pub fn rebind_hotkeys(bindings: HotkeyBindings) -> Result<(), String> {
        let tid = HOTKEY_THREAD_ID.load(Ordering::SeqCst);
        let (respond, result) = std::sync::mpsc::channel();
        let busy = "Windows shortcuts are unavailable. Try again in a moment.";
        {
            let mut pending = REBIND.lock().unwrap_or_else(|p| p.into_inner());
            if tid == 0 || pending.is_some() {
                return Err(busy.into());
            }
            *pending = Some((bindings, respond));
            if unsafe {
                PostThreadMessageW(
                    tid,
                    WM_REBIND_HOTKEY,
                    Default::default(),
                    Default::default(),
                )
            }
            .is_err()
            {
                pending.take();
                return Err(busy.into());
            }
        }
        match result.recv_timeout(Duration::from_secs(2)) {
            Ok(response) => response,
            Err(_) => {
                let mut pending = REBIND.lock().unwrap_or_else(|p| p.into_inner());
                if let Ok(response) = result.try_recv() {
                    return response;
                }
                pending.take();
                Err(busy.into())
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

    pub fn capture_action_destination() -> Option<TargetWindow> {
        None
    }

    pub fn clipboard_sequence() -> Option<u32> {
        None
    }

    pub fn copy_text_if_unchanged(_text: &str, _sequence: Option<u32>) -> Result<(), String> {
        Err("Clipboard copy is currently implemented on Windows only".to_string())
    }

    pub fn copy_text_to_clipboard(_text: &str) -> Result<(), String> {
        Err("Clipboard copy is currently implemented on Windows only".to_string())
    }

    pub fn read_clipboard_text(_max_chars: usize) -> Option<String> {
        None
    }

    pub fn inject_text(
        _text: &str,
        _target: Option<&TargetWindow>,
        _action: bool,
        _expected_clipboard_sequence: Option<u32>,
    ) -> Result<super::PasteOutcome, String> {
        Err("Native text injection is currently implemented on Windows only".to_string())
    }

    pub fn spawn_hotkey_listener<F>(_initial: HotkeyBindings, _on_trigger: F) -> Result<(), String>
    where
        F: Fn(HotkeyAction) + Send + 'static,
    {
        Ok(())
    }

    pub fn rebind_hotkeys(_bindings: HotkeyBindings) -> Result<(), String> {
        Ok(())
    }

    pub fn stop_hotkey_listener() {}
}

pub fn capture_foreground_window() -> Option<TargetWindow> {
    platform::capture_foreground_window()
}

pub fn is_external_window(raw_hwnd: isize) -> bool {
    platform::is_external_window(raw_hwnd)
}

pub fn capture_action_destination() -> Option<TargetWindow> {
    platform::capture_action_destination()
}

pub fn clipboard_sequence() -> Option<u32> {
    platform::clipboard_sequence()
}

pub fn copy_text_if_unchanged(text: &str, sequence: Option<u32>) -> Result<(), String> {
    platform::copy_text_if_unchanged(text, sequence)
}

pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    platform::copy_text_to_clipboard(text)
}

pub fn read_clipboard_text(max_chars: usize) -> Option<String> {
    platform::read_clipboard_text(max_chars)
}

pub fn inject_text(
    text: &str,
    target: Option<&TargetWindow>,
    action: bool,
) -> Result<PasteOutcome, String> {
    platform::inject_text(text, target, action, None)
}

pub fn inject_action_text(
    text: &str,
    target: Option<&TargetWindow>,
    expected_clipboard_sequence: Option<u32>,
) -> Result<PasteOutcome, String> {
    platform::inject_text(text, target, true, expected_clipboard_sequence)
}

pub fn spawn_hotkey_listener<F>(initial: HotkeyBindings, on_trigger: F) -> Result<(), String>
where
    F: Fn(HotkeyAction) + Send + 'static,
{
    platform::spawn_hotkey_listener(initial, on_trigger)
}

pub fn rebind_hotkeys(bindings: HotkeyBindings) -> Result<(), String> {
    platform::rebind_hotkeys(bindings)
}

pub fn stop_hotkey_listener() {
    platform::stop_hotkey_listener();
}

/// Checks whether a command-line argument is Decibeat's fixed OAuth return link.
pub fn is_auth_callback_arg(arg: &str) -> bool {
    let clean = arg.trim().to_ascii_lowercase();
    clean == "decibeat://auth-callback"
        || clean.starts_with("decibeat://auth-callback/")
        || clean.starts_with("decibeat://auth-callback?")
}

#[cfg(windows)]
pub use platform::{
    acquire_single_instance, register_protocol_handler, signal_existing_instance_to_open,
    signal_existing_instance_with_view, InstanceGuard, WM_OPEN_DASHBOARD,
};

#[cfg(not(windows))]
pub struct InstanceGuard;

#[cfg(not(windows))]
pub fn acquire_single_instance() -> Option<InstanceGuard> {
    Some(InstanceGuard)
}

#[cfg(not(windows))]
pub fn signal_existing_instance_to_open() {}

#[cfg(not(windows))]
pub fn signal_existing_instance_with_view(_control: bool) {}

#[cfg(not(windows))]
pub fn register_protocol_handler() -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
pub use platform::{
    can_revise, draft_matches, refresh_action_destination, review_enter, select_previous,
};
#[cfg(not(windows))]
pub fn refresh_action_destination(_: &TargetWindow) -> Option<TargetWindow> {
    None
}
#[cfg(not(windows))]
pub fn can_revise(_: &TargetWindow, _: &TargetWindow, _: &str) -> bool {
    false
}
#[cfg(not(windows))]
pub fn draft_matches(_: &TargetWindow, _: &str) -> bool {
    false
}
#[cfg(not(windows))]
pub fn select_previous(_: &TargetWindow, _: &TargetWindow, _: &str) -> Option<TargetWindow> {
    None
}
#[cfg(not(windows))]
pub fn review_enter(_: &TargetWindow, _: &str, _: u64) -> &'static str {
    "Not sent"
}

#[cfg(test)]
mod protocol_tests {
    use super::is_auth_callback_arg;

    #[test]
    fn accepts_only_decibeat_auth_callback_uri() {
        assert!(is_auth_callback_arg("decibeat://auth-callback"));
        assert!(is_auth_callback_arg("DECIBEAT://auth-callback/"));
        assert!(is_auth_callback_arg("decibeat://auth-callback?status=ok"));
        assert!(!is_auth_callback_arg("decibeat://auth-callback-evil"));
        assert!(!is_auth_callback_arg("https://example.com"));
        assert!(!is_auth_callback_arg("--background"));
    }
}
