//! Native Win32 3D Liquid-Jelly Floating Handle ("Edge Bump" + optional "Floating Button").
//! Rendered with supersampled SDF + premultiplied BGRA DIB, 4-edge drag-and-drop snapping,
//! background-adaptive contrast, pet-inspired jewel palettes, and fullscreen/video auto-hide.

use crate::settings::{HandleEdge, HandleStyle, LanguageMode, VoiceMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayMode {
    Idle,
    Recording,
    Refining,
    Done,
    Error,
}

#[derive(Debug, Clone, Copy)]
pub enum OverlayAction {
    ToggleRecord,
    StopRecord,
    CancelRecord,
    Navigate(&'static str),
    SetMode(VoiceMode),
    CycleLanguage,
    Moved(i32, i32),
    EdgeChanged(HandleEdge, i32, i32),
}

pub(crate) static PET_SIZE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(76);

pub fn set_pet_size(size: u8) {
    PET_SIZE.store(size, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(windows)]
pub(crate) use platform::clipboard_owner;

#[cfg(windows)]
mod platform {
    mod dock;
    mod palette;
    mod render;
    mod reply;
    mod switcher;
    mod win32;
    pub(crate) use win32::clipboard_owner;
    pub use win32::{
        refresh, set_config, set_mode, set_switcher_state, set_visible, show_ai_reply, show_reply,
        show_toast, spawn_overlay, taskbar_edge,
    };
}

#[cfg(not(windows))]
mod platform {
    use super::{OverlayAction, OverlayMode};
    use crate::audio::AudioMeter;
    use crate::settings::{HandleEdge, HandleStyle, LanguageMode, VoiceMode};

    pub fn spawn_overlay<F>(
        _meter: AudioMeter,
        _visible: bool,
        _style: HandleStyle,
        _edge: HandleEdge,
        _auto_hide_fs: bool,
        _initial_pos: (Option<i32>, Option<i32>),
        _callback: F,
    ) -> Result<(), String>
    where
        F: Fn(OverlayAction) + Send + 'static,
    {
        Ok(())
    }

    pub fn set_mode(_mode: OverlayMode) {}
    pub fn set_visible(_visible: bool) {}
    pub fn set_config(_style: HandleStyle, _edge: HandleEdge, _auto_hide_fs: bool) {}
    pub fn refresh() {}
    pub fn show_toast(_label: &str) {}
    pub fn show_reply(_title: &str, _body: &str) {}
    pub fn show_ai_reply(_title: &str, _body: &str) {}
    pub fn set_switcher_state(
        _mode: VoiceMode,
        _action_ready: bool,
        _control_ready: bool,
        _research_ready: bool,
        _lang: LanguageMode,
    ) {
    }
    pub fn taskbar_edge() -> Option<HandleEdge> {
        None
    }
}

pub fn spawn_overlay<F>(
    meter: crate::audio::AudioMeter,
    visible: bool,
    style: HandleStyle,
    edge: HandleEdge,
    auto_hide_fs: bool,
    initial_pos: (Option<i32>, Option<i32>),
    callback: F,
) -> Result<(), String>
where
    F: Fn(OverlayAction) + Send + 'static,
{
    platform::spawn_overlay(
        meter,
        visible,
        style,
        edge,
        auto_hide_fs,
        initial_pos,
        callback,
    )
}

pub fn set_mode(mode: OverlayMode) {
    platform::set_mode(mode);
}

pub fn set_visible(visible: bool) {
    platform::set_visible(visible);
}

pub fn set_config(style: HandleStyle, edge: HandleEdge, auto_hide_fs: bool) {
    platform::set_config(style, edge, auto_hide_fs);
}

pub fn refresh() {
    platform::refresh();
}

pub fn show_toast(label: &str) {
    platform::show_toast(label);
}

pub fn show_reply(title: &str, body: &str) {
    platform::show_reply(title, body);
}

pub fn show_ai_reply(title: &str, body: &str) {
    platform::show_ai_reply(title, body);
}

pub fn set_switcher_state(
    mode: VoiceMode,
    action_ready: bool,
    control_ready: bool,
    research_ready: bool,
    lang: LanguageMode,
) {
    platform::set_switcher_state(mode, action_ready, control_ready, research_ready, lang);
}

pub fn taskbar_edge() -> Option<HandleEdge> {
    platform::taskbar_edge()
}
