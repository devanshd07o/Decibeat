//! Safe Windows UI Automation helpers for Mode 3 Computer Use.
//! - Read-only `inspect_active_ui`: skips password fields, redacts secrets, caps output.
//! - Non-destructive `invoke_ui_element`: blocks delete/remove/uninstall/format/power buttons.

const BLOCKED_UI_LABELS: &[&str] = &[
    "delete",
    "remove",
    "uninstall",
    "format",
    "empty recycle",
    "reset pc",
    "factory reset",
    "erase",
    "wipe",
    "permanently",
    "shut down",
    "shutdown",
    "restart",
    "sign out",
    "log out",
    "discard",
    "clear all",
];

pub fn is_blocked_ui_label(label: &str) -> bool {
    let low = label.trim().to_ascii_lowercase();
    if low.is_empty() {
        return true;
    }
    BLOCKED_UI_LABELS.iter().any(|bad| low.contains(bad))
}

#[cfg(windows)]
mod platform {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationInvokePattern,
        IUIAutomationSelectionItemPattern, TreeScope_Descendants, UIA_ButtonControlTypeId,
        UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId, UIA_EditControlTypeId,
        UIA_HyperlinkControlTypeId, UIA_InvokePatternId, UIA_ListItemControlTypeId,
        UIA_MenuItemControlTypeId, UIA_SelectionItemPatternId, UIA_TabItemControlTypeId,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    use super::super::rag::redact_sensitive_title;
    use super::is_blocked_ui_label;

    struct ComApartment;
    impl Drop for ComApartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    fn control_kind(type_id: i32) -> Option<&'static str> {
        match type_id {
            x if x == UIA_ButtonControlTypeId.0 => Some("button"),
            x if x == UIA_TabItemControlTypeId.0 => Some("tab"),
            x if x == UIA_MenuItemControlTypeId.0 => Some("menu"),
            x if x == UIA_HyperlinkControlTypeId.0 => Some("link"),
            x if x == UIA_EditControlTypeId.0 => Some("edit"),
            x if x == UIA_CheckBoxControlTypeId.0 => Some("checkbox"),
            x if x == UIA_ComboBoxControlTypeId.0 => Some("dropdown"),
            x if x == UIA_ListItemControlTypeId.0 => Some("item"),
            _ => None,
        }
    }

    pub fn inspect_active_ui(max_items: usize) -> Result<String, String> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return Err("No active window to inspect.".to_string());
        }
        unsafe {
            let init_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let _guard = init_ok.then_some(ComApartment);
            let auto: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|_| "UI Automation unavailable.".to_string())?;
            let root = auto
                .ElementFromHandle(hwnd)
                .map_err(|_| "Could not inspect active window.".to_string())?;
            let cond = auto
                .CreateTrueCondition()
                .map_err(|_| "UI Automation condition failed.".to_string())?;
            let els = root
                .FindAll(TreeScope_Descendants, &cond)
                .map_err(|_| "Could not read UI controls.".to_string())?;
            let total = els.Length().unwrap_or(0).min(240);
            let cap = max_items.clamp(5, 30);
            let mut items = Vec::new();
            for i in 0..total {
                if items.len() >= cap {
                    break;
                }
                let Ok(el) = els.GetElement(i) else {
                    continue;
                };
                if el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false) {
                    continue;
                }
                let Ok(cid) = el.CurrentControlType() else {
                    continue;
                };
                let Some(kind) = control_kind(cid.0) else {
                    continue;
                };
                let Ok(name_bstr) = el.CurrentName() else {
                    continue;
                };
                let raw = name_bstr.to_string();
                let clean = redact_sensitive_title(&raw);
                if clean.is_empty() || clean.len() > 64 {
                    continue;
                }
                let entry = format!("{kind}: {clean}");
                if !items.contains(&entry) {
                    items.push(entry);
                }
            }
            if items.is_empty() {
                return Ok(
                    "No labeled interactive UI controls detected in active window.".to_string(),
                );
            }
            Ok(format!("Active UI controls:\n- {}", items.join("\n- ")))
        }
    }

    pub fn invoke_ui_element(name_query: &str) -> Result<String, String> {
        let needle = name_query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return Err("Missing UI element name.".to_string());
        }
        if is_blocked_ui_label(&needle) {
            return Err("Clicking destructive/delete/power UI controls is blocked.".to_string());
        }
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return Err("No active window found.".to_string());
        }
        unsafe {
            let init_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let _guard = init_ok.then_some(ComApartment);
            let auto: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|_| "UI Automation unavailable.".to_string())?;
            let root = auto
                .ElementFromHandle(hwnd)
                .map_err(|_| "Could not access active window UI.".to_string())?;
            let cond = auto
                .CreateTrueCondition()
                .map_err(|_| "UI Automation condition failed.".to_string())?;
            let els = root
                .FindAll(TreeScope_Descendants, &cond)
                .map_err(|_| "Could not scan UI controls.".to_string())?;
            let total = els.Length().unwrap_or(0).min(300);

            for i in 0..total {
                let Ok(el) = els.GetElement(i) else {
                    continue;
                };
                if el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false) {
                    continue;
                }
                let Ok(name_bstr) = el.CurrentName() else {
                    continue;
                };
                let label = name_bstr.to_string();
                let low = label.trim().to_ascii_lowercase();
                if low != needle && !low.contains(&needle) {
                    continue;
                }
                if is_blocked_ui_label(&label) {
                    return Err("Refusing to click a destructive/delete UI control.".to_string());
                }
                if let Ok(inv) =
                    el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                {
                    inv.Invoke()
                        .map_err(|_| format!("Could not invoke '{label}'."))?;
                    return Ok(format!("Clicked '{label}'"));
                }
                if let Ok(sel) = el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                    UIA_SelectionItemPatternId,
                ) {
                    sel.Select()
                        .map_err(|_| format!("Could not select '{label}'."))?;
                    return Ok(format!("Selected '{label}'"));
                }
            }
            Err(format!("No clickable UI control matching '{name_query}'."))
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn inspect_active_ui(_max_items: usize) -> Result<String, String> {
        Err("UI inspection is currently implemented on Windows only.".to_string())
    }

    pub fn invoke_ui_element(_name_query: &str) -> Result<String, String> {
        Err("UI clicking is currently implemented on Windows only.".to_string())
    }
}

pub fn inspect_active_ui(max_items: usize) -> Result<String, String> {
    platform::inspect_active_ui(max_items)
}

pub fn invoke_ui_element(name_query: &str) -> Result<String, String> {
    platform::invoke_ui_element(name_query)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_destructive_ui_labels() {
        assert!(is_blocked_ui_label("Delete file"));
        assert!(is_blocked_ui_label("Empty Recycle Bin"));
        assert!(is_blocked_ui_label("Uninstall"));
        assert!(is_blocked_ui_label("Format drive"));
        assert!(is_blocked_ui_label("Shut down"));
        assert!(is_blocked_ui_label("Discard changes"));
        assert!(!is_blocked_ui_label("Save"));
        assert!(!is_blocked_ui_label("Downloads"));
        assert!(!is_blocked_ui_label("Open"));
    }
}
