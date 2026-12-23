//! Win32 layered HWND lifecycle, animation spring loop, hit-testing, and docking.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GetDC,
    GetDeviceCaps, GetMonitorInfoW, GetPixel, GetTextExtentPoint32W, MonitorFromPoint,
    MonitorFromWindow, ReleaseDC, SelectObject, SetBkColor, SetBkMode, SetTextColor, AC_SRC_ALPHA,
    AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER,
    DT_LEFT, DT_NOCLIP, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FF_SWISS, LOGPIXELSX,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, OPAQUE, OUT_DEFAULT_PRECIS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_ESCAPE, VK_LBUTTON,
};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, SHQueryUserNotificationState, ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP,
    ABM_GETTASKBARPOS, APPBARDATA, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowRect, GetWindowThreadProcessId,
    KillTimer, LoadCursorW, PostMessageW, RegisterClassW, SetTimer, SetWindowPos, SetWindowTextW,
    ShowWindow, TranslateMessage, UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW, HTCLIENT,
    HWND_TOPMOST, IDC_ARROW, MSG, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_APP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_NCHITTEST, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use super::super::{OverlayAction, OverlayMode, PET_SIZE};
use super::dock::Dock;
use super::palette::{luminance, next_dark_bg};
use super::render::{
    is_vertical_edge, render_frame, render_hud_chip_backdrop, render_toast_backdrop,
    target_dimensions, BUMP_THICK, CAPSULE_SIZE,
};
use super::reply;
use super::switcher::{self, SwitcherItem, SwitcherState};
use crate::audio::AudioMeter;
use crate::settings::{HandleEdge, HandleStyle, LanguageMode, VoiceMode};

const TIMER_ANIM: usize = 1;
const TIMER_FULLSCREEN: usize = 2;
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const WM_SYNC_STATE: u32 = WM_APP + 21;
const WM_SET_VISIBLE: u32 = WM_APP + 22;
const WM_SET_CONFIG: u32 = WM_APP + 25;
const WM_REFRESH: u32 = WM_APP + 26;
const WM_SHOW_TOAST: u32 = WM_APP + 27;
const WM_SWITCHER_STATE: u32 = WM_APP + 28;
const WM_SHOW_REPLY: u32 = WM_APP + 29;
const CLR_INVALID: u32 = 0xFFFF_FFFF;
const TOAST_HOLD_MS: u64 = 1250;
const HUD_CHIP_HOLD_MS: u64 = 1400;
const TOAST_FADE_MS: f32 = 240.0;
const TOAST_H: i32 = 34;
const TIP_H: i32 = 30;

unsafe fn display_dpi_scale() -> f32 {
    let hdc = GetDC(None);
    if hdc.0.is_null() {
        return 1.0;
    }
    let dpi = GetDeviceCaps(Some(hdc), LOGPIXELSX);
    let _ = ReleaseDC(None, hdc);
    (dpi as f32 / 96.0).clamp(1.0, 2.5)
}

static PENDING_TOAST: Mutex<Option<String>> = Mutex::new(None);
static PENDING_REPLY: Mutex<Option<(String, String, bool)>> = Mutex::new(None);

static OVERLAY_HWND: AtomicUsize = AtomicUsize::new(0);

// The overlay is a persistent native window even when the dashboard is closed.
pub(crate) fn clipboard_owner() -> HWND {
    HWND(OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void)
}
static OVERLAY_MODE: AtomicU8 = AtomicU8::new(0);
static OVERLAY_VISIBLE: AtomicBool = AtomicBool::new(true);
static OVERLAY_STYLE: AtomicU8 = AtomicU8::new(0);
static OVERLAY_EDGE: AtomicU8 = AtomicU8::new(0);
static OVERLAY_AUTOHIDE_FS: AtomicBool = AtomicBool::new(true);
static SWITCHER_MODE: AtomicU8 = AtomicU8::new(0);
static SWITCHER_ACTION_READY: AtomicBool = AtomicBool::new(false);
static SWITCHER_CONTROL_READY: AtomicBool = AtomicBool::new(false);
static SWITCHER_RESEARCH_READY: AtomicBool = AtomicBool::new(true);
static SWITCHER_LANG: AtomicU8 = AtomicU8::new(0);

fn encode_lang(l: LanguageMode) -> u8 {
    match l {
        LanguageMode::HinglishRoman => 0,
        LanguageMode::HinglishDevanagari => 1,
        LanguageMode::English => 2,
        LanguageMode::Hindi => 3,
    }
}

fn decode_lang(v: u8) -> LanguageMode {
    match v {
        1 => LanguageMode::HinglishDevanagari,
        2 => LanguageMode::English,
        3 => LanguageMode::Hindi,
        _ => LanguageMode::HinglishRoman,
    }
}

fn current_switcher_state() -> SwitcherState {
    SwitcherState {
        active_mode: match SWITCHER_MODE.load(Ordering::SeqCst) {
            1 => VoiceMode::Action,
            2 => VoiceMode::ComputerUse,
            3 => VoiceMode::Research,
            _ => VoiceMode::Dictate,
        },
        action_ready: SWITCHER_ACTION_READY.load(Ordering::SeqCst),
        control_ready: SWITCHER_CONTROL_READY.load(Ordering::SeqCst),
        research_ready: SWITCHER_RESEARCH_READY.load(Ordering::SeqCst),
        lang: decode_lang(SWITCHER_LANG.load(Ordering::SeqCst)),
    }
}

fn encode_mode(m: OverlayMode) -> u8 {
    match m {
        OverlayMode::Idle => 0,
        OverlayMode::Recording => 1,
        OverlayMode::Refining => 2,
        OverlayMode::Done => 3,
        OverlayMode::Error => 4,
    }
}

fn decode_mode(v: u8) -> OverlayMode {
    match v {
        1 => OverlayMode::Recording,
        2 => OverlayMode::Refining,
        3 => OverlayMode::Done,
        4 => OverlayMode::Error,
        _ => OverlayMode::Idle,
    }
}

fn encode_style(s: HandleStyle) -> u8 {
    match s {
        HandleStyle::Bump => 0,
        HandleStyle::Capsule => 1,
    }
}

fn decode_style(v: u8) -> HandleStyle {
    if v == 1 {
        HandleStyle::Capsule
    } else {
        HandleStyle::Bump
    }
}

fn encode_edge(e: HandleEdge) -> u8 {
    match e {
        HandleEdge::Top => 0,
        HandleEdge::Bottom => 1,
        HandleEdge::Left => 2,
        HandleEdge::Right => 3,
    }
}

fn decode_edge(v: u8) -> HandleEdge {
    match v {
        1 => HandleEdge::Bottom,
        2 => HandleEdge::Left,
        3 => HandleEdge::Right,
        _ => HandleEdge::Top,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct HudPillKey {
    mode: u8,
    voice_mode: u8,
    idle_hover: bool,
    pet_hovered: bool,
    dark_bg: bool,
    x: i32,
    y: i32,
    pet_id: Option<usize>,
}

struct OverlayCtx {
    meter: AudioMeter,
    callback: Box<dyn Fn(OverlayAction) + Send>,
    dock: Option<Dock>,
    started: Instant,
    hover_t: f32,
    hover_vel: f32,
    hovered: bool,
    tracking_leave: bool,
    hidden_by_fs: bool,
    flash_until: Option<Instant>,
    dragging: bool,
    drag_moved: bool,
    drag_start_cursor: (i32, i32),
    drag_start_win: (i32, i32),
    last_w: i32,
    last_h: i32,
    cur_x: i32,
    cur_y: i32,
    anchor_x: i32,
    anchor_y: i32,
    edge: HandleEdge,
    style: HandleStyle,
    auto_hide_fs: bool,
    dark_bg: bool,
    toast: Option<(String, Instant)>,
    main_hwnd: HWND,
    switcher_hwnd: HWND,
    tip_hwnd: HWND,
    reply_hwnd: HWND,
    reply_state: Option<(String, String, Instant, bool, u64)>, // (title, body, until, hovered, hold_ms)
    reply_pos: (i32, i32, i32, i32),
    switcher_open: bool,
    switcher_pinned: bool,
    over_trigger_since: Option<Instant>,
    outside_since: Option<Instant>,
    switcher_hover: Option<usize>,
    switcher_tracking: bool,
    switcher_pos: (i32, i32, i32, i32),
    hud_chip_until: Option<Instant>,
    chip_hovered: bool,
    pet_hovered: bool,
    chip_hold_suppress: bool,
    hud_pill_key: Option<HudPillKey>,
}

thread_local! {
    static CTX: Cell<*mut OverlayCtx> = const { Cell::new(ptr::null_mut()) };
}

fn detect_taskbar_from_rects(mon: RECT, work: RECT) -> Option<HandleEdge> {
    if work.bottom < mon.bottom {
        Some(HandleEdge::Bottom)
    } else if work.top > mon.top {
        Some(HandleEdge::Top)
    } else if work.left > mon.left {
        Some(HandleEdge::Left)
    } else if work.right < mon.right {
        Some(HandleEdge::Right)
    } else {
        None
    }
}

fn avoid_taskbar(edge: HandleEdge, taskbar: Option<HandleEdge>) -> HandleEdge {
    if Some(edge) != taskbar {
        return edge;
    }
    match edge {
        HandleEdge::Bottom => HandleEdge::Top,
        HandleEdge::Top => HandleEdge::Bottom,
        HandleEdge::Left => HandleEdge::Right,
        HandleEdge::Right => HandleEdge::Left,
    }
}

unsafe fn primary_work_and_taskbar() -> (RECT, Option<HandleEdge>) {
    let sw = GetSystemMetrics(SM_CXSCREEN).max(1);
    let sh = GetSystemMetrics(SM_CYSCREEN).max(1);
    let fallback = RECT {
        left: 0,
        top: 0,
        right: sw,
        bottom: sh,
    };
    let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
    let (mon, work) = if !hmon.0.is_null() {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            (info.rcMonitor, info.rcWork)
        } else {
            (fallback, fallback)
        }
    } else {
        (fallback, fallback)
    };
    let edge = detect_taskbar_from_rects(mon, work).or_else(|| {
        // Auto-hide taskbars leave rcWork == rcMonitor; query Shell directly as fallback.
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            ..Default::default()
        };
        if SHAppBarMessage(ABM_GETTASKBARPOS, &mut abd) != 0 {
            match abd.uEdge {
                ABE_LEFT => Some(HandleEdge::Left),
                ABE_TOP => Some(HandleEdge::Top),
                ABE_RIGHT => Some(HandleEdge::Right),
                ABE_BOTTOM => Some(HandleEdge::Bottom),
                _ => None,
            }
        } else {
            None
        }
    });
    (work, edge)
}

pub fn taskbar_edge() -> Option<HandleEdge> {
    unsafe { primary_work_and_taskbar().1 }
}

unsafe fn anchored_pos(ctx: &OverlayCtx, w: i32, h: i32) -> (i32, i32) {
    let (work, tb) = primary_work_and_taskbar();
    if ctx.style == HandleStyle::Capsule {
        let x = ctx
            .cur_x
            .clamp(work.left + 8, (work.right - w - 8).max(work.left + 8));
        let y = ctx
            .cur_y
            .clamp(work.top + 8, (work.bottom - h - 8).max(work.top + 8));
        return (x, y);
    }
    let edge = avoid_taskbar(ctx.edge, tb);
    let margin = 120;
    match edge {
        HandleEdge::Top => (
            ctx.anchor_x.clamp(
                work.left + margin,
                (work.right - margin).max(work.left + margin),
            ) - w / 2,
            work.top,
        ),
        HandleEdge::Bottom => (
            ctx.anchor_x.clamp(
                work.left + margin,
                (work.right - margin).max(work.left + margin),
            ) - w / 2,
            (work.bottom - h).max(work.top),
        ),
        HandleEdge::Left => (
            work.left,
            ctx.anchor_y.clamp(
                work.top + margin,
                (work.bottom - margin).max(work.top + margin),
            ) - h / 2,
        ),
        HandleEdge::Right => (
            (work.right - w).max(work.left),
            ctx.anchor_y.clamp(
                work.top + margin,
                (work.bottom - margin).max(work.top + margin),
            ) - h / 2,
        ),
    }
}

/// Composites 4x-supersampled GDI text into premultiplied BGRA `[b, g, r, a]`.
#[allow(clippy::too_many_arguments)]
unsafe fn composite_text_mask(
    pixels: &mut [u8],
    out_w: i32,
    out_h: i32,
    label: &str,
    font_px: i32,
    rect_1x: RECT,
    fg: (f32, f32, f32),
    fade: f32,
) -> i32 {
    composite_text_mask_styled(
        pixels, out_w, out_h, label, font_px, 500, rect_1x, fg, fade, true,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn composite_text_mask_styled(
    pixels: &mut [u8],
    out_w: i32,
    out_h: i32,
    label: &str,
    font_px: i32,
    ascii_weight: i32,
    rect_1x: RECT,
    fg: (f32, f32, f32),
    fade: f32,
    nudge_ascii_up: bool,
) -> i32 {
    const TEXT_SS: i32 = 4;
    let hdc = CreateCompatibleDC(None);
    if hdc.0.is_null() {
        return 0;
    }
    let is_ascii = label.is_ascii();
    let font_name: Vec<u16> = if is_ascii {
        "Segoe UI Variable Text\0".encode_utf16().collect()
    } else {
        "Nirmala UI\0".encode_utf16().collect()
    };
    let weight = if is_ascii { ascii_weight } else { 400 };
    let hfont = CreateFontW(
        -font_px * TEXT_SS,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        ANTIALIASED_QUALITY,
        (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
        PCWSTR(font_name.as_ptr()),
    );
    let old_font = SelectObject(hdc, hfont.into());

    let wide: Vec<u16> = label.encode_utf16().collect();
    let mut text_sz = SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, &wide, &mut text_sz);
    let text_w_1x = (text_sz.cx + TEXT_SS - 1) / TEXT_SS;

    if !pixels.is_empty() {
        let ss_w = out_w * TEXT_SS;
        let ss_h = out_h * TEXT_SS;
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: ss_w,
                biHeight: -ss_h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut mask_ptr: *mut c_void = ptr::null_mut();
        if let Ok(hbmp) = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut mask_ptr, None, 0)
        {
            let old_bmp = SelectObject(hdc, hbmp.into());
            let _ = SetBkMode(hdc, OPAQUE);
            let _ = SetBkColor(hdc, COLORREF(0x0000_0000));
            let _ = SetTextColor(hdc, COLORREF(0x00FF_FFFF));
            let mut rect = RECT {
                left: rect_1x.left * TEXT_SS,
                top: rect_1x.top * TEXT_SS
                    + if is_ascii && nudge_ascii_up {
                        -TEXT_SS
                    } else {
                        0
                    },
                right: rect_1x.right * TEXT_SS,
                bottom: rect_1x.bottom * TEXT_SS,
            };
            let mut draw_buf = wide;
            let _ = DrawTextW(
                hdc,
                &mut draw_buf,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
            );
            if !mask_ptr.is_null() {
                let mask_slice =
                    std::slice::from_raw_parts(mask_ptr as *const u8, (ss_w * ss_h * 4) as usize);
                let alpha_scale = fade.clamp(0.0, 1.0);
                let inv_area = 1.0 / ((TEXT_SS * TEXT_SS) as f32 * 255.0);
                for oy in 0..out_h {
                    for ox in 0..out_w {
                        let mut sum = 0u32;
                        for dy in 0..TEXT_SS {
                            let sy = (oy * TEXT_SS + dy) * ss_w;
                            for dx in 0..TEXT_SS {
                                let sx = (sy + ox * TEXT_SS + dx) as usize * 4;
                                sum += u32::from(
                                    mask_slice[sx]
                                        .max(mask_slice[sx + 1])
                                        .max(mask_slice[sx + 2]),
                                );
                            }
                        }
                        let sa = (sum as f32 * inv_area * alpha_scale).clamp(0.0, 1.0);
                        if sa > 0.005 {
                            let idx = ((oy * out_w + ox) * 4) as usize;
                            let inv = 1.0 - sa;
                            let dst_b = pixels[idx] as f32 / 255.0;
                            let dst_g = pixels[idx + 1] as f32 / 255.0;
                            let dst_r = pixels[idx + 2] as f32 / 255.0;
                            let dst_a = pixels[idx + 3] as f32 / 255.0;
                            pixels[idx] =
                                ((fg.2 * sa + dst_b * inv) * 255.0).clamp(0.0, 255.0) as u8;
                            pixels[idx + 1] =
                                ((fg.1 * sa + dst_g * inv) * 255.0).clamp(0.0, 255.0) as u8;
                            pixels[idx + 2] =
                                ((fg.0 * sa + dst_r * inv) * 255.0).clamp(0.0, 255.0) as u8;
                            pixels[idx + 3] = ((sa + dst_a * inv) * 255.0).clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            }
            let _ = SelectObject(hdc, old_bmp);
            let _ = DeleteObject(hbmp.into());
        }
    }

    let _ = SelectObject(hdc, old_font);
    let _ = DeleteObject(hfont.into());
    let _ = DeleteDC(hdc);
    text_w_1x
}

unsafe fn present_layered(hwnd: HWND, px: i32, py: i32, w: i32, h: i32, pixels: &[u8]) {
    let hdc_mem = CreateCompatibleDC(None);
    if hdc_mem.0.is_null() {
        return;
    }
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits_ptr: *mut c_void = ptr::null_mut();
    let hbmp = match CreateDIBSection(Some(hdc_mem), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) {
        Ok(b) => b,
        Err(_) => {
            let _ = DeleteDC(hdc_mem);
            return;
        }
    };
    if !bits_ptr.is_null() {
        ptr::copy_nonoverlapping(pixels.as_ptr(), bits_ptr as *mut u8, pixels.len());
    }
    let old_obj = SelectObject(hdc_mem, hbmp.into());
    let pt_dst = POINT { x: px, y: py };
    let size = SIZE { cx: w, cy: h };
    let pt_src = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let _ = UpdateLayeredWindow(
        hwnd,
        None,
        Some(&pt_dst),
        Some(&size),
        Some(hdc_mem),
        Some(&pt_src),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );
    let _ = SelectObject(hdc_mem, old_obj);
    let _ = DeleteObject(hbmp.into());
    let _ = DeleteDC(hdc_mem);
}

unsafe fn render_micro_pill(
    label: &str,
    out_h: i32,
    font_px: i32,
    pet_id: Option<usize>,
    dark_bg: bool,
    fade: f32,
) -> (i32, i32, Vec<u8>) {
    let mut empty = [];
    let text_w = composite_text_mask(
        &mut empty,
        0,
        0,
        label,
        font_px,
        RECT::default(),
        (0., 0., 0.),
        1.0,
    );
    let out_w = (text_w + 34).clamp(76, 196);
    let (mut pixels, aura) = render_toast_backdrop(out_w, out_h, pet_id, dark_bg, fade);
    let rect = RECT {
        left: 0,
        top: 0,
        right: out_w,
        bottom: out_h,
    };
    composite_text_mask(
        &mut pixels,
        out_w,
        out_h,
        label,
        font_px,
        rect,
        aura.ink,
        fade,
    );
    (out_w, out_h, pixels)
}

unsafe fn hide_switcher(ctx: &mut OverlayCtx) {
    ctx.switcher_open = false;
    ctx.switcher_pinned = false;
    ctx.outside_since = None;
    ctx.switcher_hover = None;
    ctx.switcher_tracking = false;
    if !ctx.tip_hwnd.0.is_null() {
        let _ = ShowWindow(ctx.tip_hwnd, SW_HIDE);
    }
    ctx.hud_pill_key = None;
    if !ctx.switcher_hwnd.0.is_null() {
        let _ = ShowWindow(ctx.switcher_hwnd, SW_HIDE);
    }
}

unsafe fn switcher_scale_for(k: f32) -> f32 {
    let dpi_boost = (display_dpi_scale() / 1.25).clamp(1.0, 1.8);
    switcher::pill_scale(k, dpi_boost)
}

/// Positions the switcher with a consistent gap, flipping sides when near monitor/taskbar edges.
fn compute_switcher_pos(
    main_rect: RECT,
    sw: i32,
    sh: i32,
    anchor_1x: (i32, i32),
    edge: HandleEdge,
    gap: i32,
    work: RECT,
) -> (i32, i32) {
    let abs_ax = main_rect.left + anchor_1x.0;
    let abs_ay = main_rect.top + anchor_1x.1;
    let margin = 6;
    let (px, py) = match edge {
        HandleEdge::Top => {
            let below = main_rect.bottom + gap;
            let above = main_rect.top - gap - sh;
            let y = if below + sh <= work.bottom - margin || above < work.top + margin {
                below
            } else {
                above
            };
            (abs_ax - sw / 2, y)
        }
        HandleEdge::Bottom => {
            let above = main_rect.top - gap - sh;
            let below = main_rect.bottom + gap;
            let y = if above >= work.top + margin || below + sh > work.bottom - margin {
                above
            } else {
                below
            };
            (abs_ax - sw / 2, y)
        }
        HandleEdge::Left => {
            let right = main_rect.right + gap;
            let left = main_rect.left - gap - sw;
            let x = if right + sw <= work.right - margin || left < work.left + margin {
                right
            } else {
                left
            };
            (x, abs_ay - sh / 2)
        }
        HandleEdge::Right => {
            let left = main_rect.left - gap - sw;
            let right = main_rect.right + gap;
            let x = if left >= work.left + margin || right + sw > work.right - margin {
                left
            } else {
                right
            };
            (x, abs_ay - sh / 2)
        }
    };
    (
        px.clamp(
            work.left + margin,
            (work.right - sw - margin).max(work.left + margin),
        ),
        py.clamp(
            work.top + margin,
            (work.bottom - sh - margin).max(work.top + margin),
        ),
    )
}

unsafe fn paint_switcher(ctx: &mut OverlayCtx) {
    if !ctx.switcher_open || ctx.switcher_hwnd.0.is_null() {
        return;
    }
    let Some(dock) = ctx.dock else {
        hide_switcher(ctx);
        return;
    };
    let state = current_switcher_state();
    let pet_id = (PET_SIZE.load(Ordering::Relaxed) > 0).then(crate::pets::active);
    let (_, _, _, _, k) = dock.chip_layout();
    let scale = switcher_scale_for(k);
    let mut rendered = switcher::render_pill_backdrop_scaled(
        state,
        ctx.edge,
        pet_id,
        ctx.dark_bg,
        ctx.switcher_hover,
        scale,
    );
    let (sw, sh, aura) = (rendered.w, rendered.h, rendered.aura);

    // Update accessible window name without stealing focus.
    let acc_wide: Vec<u16> = format!("{}\0", state.accessible_name())
        .encode_utf16()
        .collect();
    let _ = SetWindowTextW(ctx.switcher_hwnd, PCWSTR(acc_wide.as_ptr()));

    // Active mode label (horizontal edges only) in crisp contrast ink inside the active pill.
    if let Some((lx, ly, lw)) = rendered.active_label_rect {
        let on_accent = if ctx.dark_bg {
            (0.03, 0.06, 0.12)
        } else {
            (1.0, 1.0, 1.0)
        };
        let label_font = (12.0 * scale).round() as i32;
        let label_h = (24.0 * scale).round() as i32;
        let label_rect = RECT {
            left: lx,
            top: ly - label_h / 2,
            right: lx + lw,
            bottom: ly + label_h / 2,
        };
        composite_text_mask_styled(
            &mut rendered.pixels,
            sw,
            sh,
            state.active_mode_label(),
            label_font,
            650,
            label_rect,
            on_accent,
            1.0,
            false,
        );
    }

    // Semibold language badge: full label (e.g. "Hinglish") on horizontal edges, compact on vertical.
    let badge = state.lang_label_for(ctx.edge);
    let (bx, by, _bw_slot) = rendered.lang_slot;
    let badge_font = (12.0 * scale).round() as i32;
    let badge_h = (24.0 * scale).round() as i32;
    let mut empty = [];
    let badge_w = composite_text_mask_styled(
        &mut empty,
        0,
        0,
        badge,
        badge_font,
        600,
        RECT::default(),
        (0., 0., 0.),
        1.0,
        false,
    );
    let badge_rect = RECT {
        left: bx - badge_w / 2,
        top: by - badge_h / 2,
        right: bx - badge_w / 2 + badge_w + 2,
        bottom: by + badge_h / 2,
    };
    composite_text_mask_styled(
        &mut rendered.pixels,
        sw,
        sh,
        badge,
        badge_font,
        600,
        badge_rect,
        aura.ink,
        1.0,
        false,
    );

    let (work, _) = primary_work_and_taskbar();
    let mut main_rect = RECT::default();
    let _ = GetWindowRect(ctx.main_hwnd, &mut main_rect);
    let gap = (8.0 * scale).round() as i32;
    let (cx, cy) = compute_switcher_pos(
        main_rect,
        sw,
        sh,
        dock.switcher_anchor_1x(),
        ctx.edge,
        gap,
        work,
    );
    ctx.switcher_pos = (cx, cy, sw, sh);
    present_layered(ctx.switcher_hwnd, cx, cy, sw, sh, &rendered.pixels);
    let _ = ShowWindow(ctx.switcher_hwnd, SW_SHOWNOACTIVATE);

    if let Some(hidx) = ctx.switcher_hover {
        let items = state.items();
        if let Some(&item) = items.get(hidx) {
            let label = state.tooltip_for(item);
            let (tw, th, tpx) = render_micro_pill(label, TIP_H, 14, pet_id, ctx.dark_bg, 1.0);
            let (_, _, spans, _) = switcher::layout_metrics_scaled(state, &items, ctx.edge, scale);
            let sc = spans.get(hidx).map(|(c, _)| *c).unwrap_or(sw / 2);
            let (tx, ty) = match ctx.edge {
                HandleEdge::Top => (cx + sc - tw / 2, cy + sh + 4),
                HandleEdge::Bottom => (cx + sc - tw / 2, cy - th - 4),
                HandleEdge::Left => (cx + sw + 4, cy + sc - th / 2),
                HandleEdge::Right => (cx - tw - 4, cy + sc - th / 2),
            };
            let tcx = tx.clamp(work.left + 6, (work.right - tw - 6).max(work.left + 6));
            let tcy = ty.clamp(work.top + 6, (work.bottom - th - 6).max(work.top + 6));
            present_layered(ctx.tip_hwnd, tcx, tcy, tw, th, &tpx);
            let _ = ShowWindow(ctx.tip_hwnd, SW_SHOWNOACTIVATE);
            return;
        }
    }
    let _ = ShowWindow(ctx.tip_hwnd, SW_HIDE);
}

unsafe fn render_language_toast(
    label: &str,
    pet_id: Option<usize>,
    dark_bg: bool,
    fade: f32,
) -> (i32, i32, Vec<u8>) {
    render_micro_pill(label, TOAST_H, 15, pet_id, dark_bg, fade)
}

unsafe fn paint_hwnd(hwnd: HWND, ctx: &mut OverlayCtx) {
    let mode = decode_mode(OVERLAY_MODE.load(Ordering::SeqCst));
    let t = ctx.started.elapsed().as_secs_f32();
    let active_toast = if mode == OverlayMode::Idle {
        ctx.toast.as_ref().and_then(|(label, until)| {
            let now = Instant::now();
            if now >= *until {
                None
            } else {
                let rem_ms = until.duration_since(now).as_secs_f32() * 1000.0;
                let fade = (rem_ms / TOAST_FADE_MS).clamp(0.0, 1.0);
                Some((label.clone(), fade))
            }
        })
    } else {
        None
    };

    let pet_id = (PET_SIZE.load(Ordering::Relaxed) > 0).then(crate::pets::active);
    let (w, h, pixels, toast_pos) = if let Some((label, fade)) = active_toast {
        let (tw, th, tpx) = render_language_toast(&label, pet_id, ctx.dark_bg, fade);
        let (work, _) = primary_work_and_taskbar();
        let center_x = if ctx.style == HandleStyle::Bump && !is_vertical_edge(ctx.edge) {
            ctx.anchor_x
        } else {
            work.left + (work.right - work.left) / 2
        };
        let tx = (center_x - tw / 2).clamp(work.left + 8, (work.right - tw - 8).max(work.left + 8));
        let ty = work.top + 6;
        (tw, th, tpx, Some((tx, ty)))
    } else {
        if mode == OverlayMode::Idle && ctx.hover_t == 0. {
            ctx.dock = None;
        } else if mode == OverlayMode::Idle || ctx.dock.is_none() {
            ctx.dock = Dock::current(ctx.style, ctx.edge);
        }
        let rms = ctx.meter.current_rms();
        let (fw, fh, fpx) = if let Some(dock) = ctx.dock {
            dock.render(mode, t, rms, ctx.hover_t.min(1.), ctx.dark_bg)
        } else {
            render_frame(
                mode,
                ctx.style,
                ctx.edge,
                ctx.hover_t,
                t,
                rms,
                &ctx.meter.snapshot_waveform(),
                pet_id,
                ctx.dark_bg,
            )
        };
        (fw, fh, fpx, None)
    };

    let (px, py) = if let Some((tx, ty)) = toast_pos {
        (tx, ty)
    } else if ctx.dragging && ctx.drag_moved {
        (ctx.cur_x, ctx.cur_y)
    } else {
        anchored_pos(ctx, w, h)
    };
    ctx.last_w = w;
    ctx.last_h = h;
    if toast_pos.is_none()
        && !ctx.dragging
        && (mode != OverlayMode::Idle || ctx.style == HandleStyle::Capsule)
    {
        ctx.cur_x = px;
        ctx.cur_y = py;
    }

    present_layered(hwnd, px, py, w, h, &pixels);
    paint_hud_status_pill(ctx, mode, px, py, w, h, pet_id);
}

fn should_show_hud_chip(mode: OverlayMode, chip_hovered: bool, _chip_hold_active: bool) -> bool {
    match mode {
        OverlayMode::Idle => chip_hovered,
        OverlayMode::Recording | OverlayMode::Refining | OverlayMode::Done | OverlayMode::Error => {
            true
        }
    }
}

fn hud_status_label(
    mode: OverlayMode,
    voice_mode: VoiceMode,
    chip_hovered: bool,
    chip_hold_active: bool,
    pet_hovered: bool,
) -> Option<&'static str> {
    if !should_show_hud_chip(mode, chip_hovered, chip_hold_active) {
        return None;
    }
    match mode {
        OverlayMode::Idle if pet_hovered => Some("Click to start listening"),
        OverlayMode::Idle => Some(match voice_mode {
            VoiceMode::Dictate => "Dictate · Ready",
            VoiceMode::Action => "AI Action · Ready",
            VoiceMode::ComputerUse => "Control · Ready",
            VoiceMode::Research => "Quick Notes · Ready",
        }),
        OverlayMode::Recording if pet_hovered => Some("Click to stop listening"),
        OverlayMode::Recording => Some(match voice_mode {
            VoiceMode::Dictate => "Dictate · Listening",
            VoiceMode::Action => "AI Action · Listening",
            VoiceMode::ComputerUse => "Control · Listening",
            VoiceMode::Research => "Quick Notes · Listening",
        }),
        OverlayMode::Refining => Some(match voice_mode {
            VoiceMode::Action => "Thinking…",
            VoiceMode::ComputerUse => "Planning…",
            VoiceMode::Research => "Saving…",
            VoiceMode::Dictate => "Cleaning…",
        }),
        OverlayMode::Done => Some("Done"),
        OverlayMode::Error => Some("Failed"),
    }
}

fn hud_chip_dot(mode: OverlayMode, voice_mode: VoiceMode) -> (f32, f32, f32) {
    match mode {
        OverlayMode::Done => (0.20, 0.78, 0.50),
        OverlayMode::Error => (0.92, 0.36, 0.36),
        _ => match voice_mode {
            VoiceMode::Dictate => (0.10, 0.72, 0.70),
            VoiceMode::Action => (0.28, 0.64, 0.98),
            VoiceMode::ComputerUse => (0.95, 0.68, 0.22),
            VoiceMode::Research => (0.22, 0.78, 0.56),
        },
    }
}

fn compute_hud_chip_pos(
    host: RECT,
    chip_size: (i32, i32),
    dock_info: Option<((i32, i32), i32, i32)>, // ((cx_1x, cy_1x), reach_1x, gap_1x)
    edge: HandleEdge,
    work: RECT,
) -> (i32, i32) {
    let (tw, th) = chip_size;
    let w = host.right - host.left;
    let h = host.bottom - host.top;
    let (tx, ty) = if let Some(((cx_1x, cy_1x), reach_1x, gap_1x)) = dock_info {
        match edge {
            // Keep labels on the inward side, perpendicular to the line of buttons.
            HandleEdge::Top => (
                host.left + cx_1x - tw / 2,
                host.top + cy_1x + reach_1x + gap_1x,
            ),
            HandleEdge::Left => (host.right + gap_1x, host.top + cy_1x - th / 2),
            HandleEdge::Right => (host.left - tw - gap_1x, host.top + cy_1x - th / 2),
            HandleEdge::Bottom => (
                host.left + cx_1x - tw / 2,
                host.top + cy_1x - reach_1x - th - gap_1x,
            ),
        }
    } else {
        let above = host.top - th - 8;
        let ty = if above >= work.top + 6 {
            above
        } else {
            host.top + h + 8
        };
        (host.left + (w - tw) / 2, ty)
    };
    (
        tx.clamp(work.left + 6, (work.right - tw - 6).max(work.left + 6)),
        ty.clamp(work.top + 6, (work.bottom - th - 6).max(work.top + 6)),
    )
}

unsafe fn render_hud_chip(
    label: &str,
    dark_bg: bool,
    pet_id: Option<usize>,
    dot_rgb: (f32, f32, f32),
    chip_h: i32,
    font_px: i32,
    scale: f32,
) -> (i32, i32, Vec<u8>) {
    let mut empty = [];
    let text_w = composite_text_mask_styled(
        &mut empty,
        0,
        0,
        label,
        font_px,
        600,
        RECT::default(),
        (0., 0., 0.),
        1.0,
        false,
    );
    let left_pad = (26.0 * scale).round() as i32;
    let right_pad = (15.0 * scale).round() as i32;
    let out_w = (text_w + left_pad + right_pad).max((76.0 * scale).round() as i32);
    let (mut pixels, ink) =
        render_hud_chip_backdrop(out_w, chip_h, dark_bg, pet_id, dot_rgb, scale);
    let rect = RECT {
        left: left_pad,
        top: 0,
        right: out_w - right_pad,
        bottom: chip_h,
    };
    composite_text_mask_styled(
        &mut pixels,
        out_w,
        chip_h,
        label,
        font_px,
        600,
        rect,
        ink,
        1.0,
        false,
    );
    (out_w, chip_h, pixels)
}

unsafe fn paint_hud_status_pill(
    ctx: &mut OverlayCtx,
    mode: OverlayMode,
    px: i32,
    py: i32,
    w: i32,
    h: i32,
    pet_id: Option<usize>,
) {
    if ctx.switcher_open || ctx.tip_hwnd.0.is_null() {
        return;
    }
    if mode == OverlayMode::Idle && (ctx.toast.is_some() || ctx.dock.is_none()) {
        if ctx.hud_pill_key.take().is_some() {
            let _ = ShowWindow(ctx.tip_hwnd, SW_HIDE);
        }
        return;
    }
    let state = current_switcher_state();
    let chip_hold_active = ctx.hud_chip_until.is_some_and(|u| Instant::now() < u);
    let Some(label) = hud_status_label(
        mode,
        state.active_mode,
        ctx.chip_hovered,
        chip_hold_active,
        ctx.pet_hovered,
    ) else {
        if ctx.hud_pill_key.take().is_some() {
            let _ = ShowWindow(ctx.tip_hwnd, SW_HIDE);
        }
        return;
    };
    let mode_byte = encode_mode(mode);
    let voice_byte = SWITCHER_MODE.load(Ordering::SeqCst);
    let key = HudPillKey {
        mode: mode_byte,
        voice_mode: voice_byte,
        idle_hover: mode == OverlayMode::Idle,
        pet_hovered: ctx.pet_hovered,
        dark_bg: ctx.dark_bg,
        x: px,
        y: py,
        pet_id,
    };
    if ctx.hud_pill_key == Some(key) {
        return;
    }
    ctx.hud_pill_key = Some(key);
    let dpi = display_dpi_scale();
    let (dock_info, chip_h, font_px, scale) = if let Some(dock) = ctx.dock {
        let (reach, gap, base_h, base_font, k) = dock.chip_layout();
        let dpi_boost = (dpi / 1.25).clamp(1.0, 1.8);
        (
            Some((dock.switcher_anchor_1x(), reach, gap)),
            (base_h as f32 * dpi_boost).round() as i32,
            (base_font as f32 * dpi_boost).round() as i32,
            k * dpi_boost,
        )
    } else {
        let k = dpi.clamp(1.0, 2.0);
        (
            None,
            (30.0 * k).round() as i32,
            (14.0 * k).round() as i32,
            k,
        )
    };
    let dot_rgb = hud_chip_dot(mode, state.active_mode);
    let (tw, th, tpx) =
        render_hud_chip(label, ctx.dark_bg, pet_id, dot_rgb, chip_h, font_px, scale);
    let (work, _) = primary_work_and_taskbar();
    let host = RECT {
        left: px,
        top: py,
        right: px + w,
        bottom: py + h,
    };
    let (tcx, tcy) = compute_hud_chip_pos(host, (tw, th), dock_info, ctx.edge, work);
    // At extreme scale / narrow work areas, never clamp a label over the controls.
    if dock_info.is_some() && is_vertical_edge(ctx.edge) && tcx < host.right && tcx + tw > host.left
    {
        let _ = ShowWindow(ctx.tip_hwnd, SW_HIDE);
        return;
    }
    present_layered(ctx.tip_hwnd, tcx, tcy, tw, th, &tpx);
    let _ = ShowWindow(ctx.tip_hwnd, SW_SHOWNOACTIVATE);
}

unsafe fn dashboard_focused() -> bool {
    let mut pid = 0;
    GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
    pid == std::process::id()
}

unsafe fn foreground_covers_monitor() -> bool {
    let fg = GetForegroundWindow();
    if fg.0.is_null() {
        return false;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(fg, Some(&mut pid));
    if pid == std::process::id() {
        return false;
    }
    let mut cls_buf = [0u16; 64];
    let cls_len = GetClassNameW(fg, &mut cls_buf);
    if cls_len > 0 {
        let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
        if matches!(
            cls.as_str(),
            "Shell_TrayWnd" | "Progman" | "WorkerW" | "NotifyIconOverflowWindow"
        ) {
            return false;
        }
    }
    let mut win_rect = RECT::default();
    if GetWindowRect(fg, &mut win_rect).is_err() {
        return false;
    }
    let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
    if hmon.0.is_null() {
        return false;
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(hmon, &mut info).as_bool() {
        return false;
    }
    let mon = info.rcMonitor;
    win_rect.left <= mon.left + 1
        && win_rect.top <= mon.top + 1
        && win_rect.right >= mon.right - 1
        && win_rect.bottom >= mon.bottom - 1
}

unsafe fn should_hide_for_fullscreen() -> bool {
    if let Ok(state) = SHQueryUserNotificationState() {
        if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE {
            return true;
        }
    }
    foreground_covers_monitor()
}

/// Samples screen pixels immediately adjacent to the handle so our own layered window
/// never pollutes the luminance reading. Uses hysteresis to prevent mid-tone flicker.
unsafe fn sample_adjacent_dark_bg(ctx: &OverlayCtx) -> bool {
    let sw = GetSystemMetrics(SM_CXSCREEN).max(1);
    let sh = GetSystemMetrics(SM_CYSCREEN).max(1);
    let hdc = GetDC(None);
    if hdc.0.is_null() {
        return ctx.dark_bg;
    }
    let (wx, wy) = anchored_pos(ctx, ctx.last_w, ctx.last_h);
    let mut samples: [(i32, i32); 5] = [(0, 0); 5];
    if ctx.style == HandleStyle::Capsule {
        let sy = (wy - 4).clamp(0, sh - 1);
        for (i, slot) in samples.iter_mut().enumerate() {
            let sx = (wx + (ctx.last_w * (i as i32 + 1)) / 6).clamp(0, sw - 1);
            *slot = (sx, sy);
        }
    } else {
        match ctx.edge {
            HandleEdge::Top => {
                let sy = (wy + ctx.last_h + 3).clamp(0, sh - 1);
                for (i, slot) in samples.iter_mut().enumerate() {
                    *slot = (
                        (wx + (ctx.last_w * (i as i32 + 1)) / 6).clamp(0, sw - 1),
                        sy,
                    );
                }
            }
            HandleEdge::Bottom => {
                let sy = (wy - 4).clamp(0, sh - 1);
                for (i, slot) in samples.iter_mut().enumerate() {
                    *slot = (
                        (wx + (ctx.last_w * (i as i32 + 1)) / 6).clamp(0, sw - 1),
                        sy,
                    );
                }
            }
            HandleEdge::Left => {
                let sx = (wx + ctx.last_w + 3).clamp(0, sw - 1);
                for (i, slot) in samples.iter_mut().enumerate() {
                    *slot = (
                        sx,
                        (wy + (ctx.last_h * (i as i32 + 1)) / 6).clamp(0, sh - 1),
                    );
                }
            }
            HandleEdge::Right => {
                let sx = (wx - 4).clamp(0, sw - 1);
                for (i, slot) in samples.iter_mut().enumerate() {
                    *slot = (
                        sx,
                        (wy + (ctx.last_h * (i as i32 + 1)) / 6).clamp(0, sh - 1),
                    );
                }
            }
        }
    }

    let mut total = 0.0f32;
    let mut count = 0u32;
    for (sx, sy) in samples {
        let color = GetPixel(hdc, sx, sy).0;
        if color != CLR_INVALID {
            let r = (color & 0xFF) as u8;
            let g = ((color >> 8) & 0xFF) as u8;
            let b = ((color >> 16) & 0xFF) as u8;
            total += luminance(r, g, b);
            count += 1;
        }
    }
    let _ = ReleaseDC(None, hdc);
    if count == 0 {
        return ctx.dark_bg;
    }
    next_dark_bg(ctx.dark_bg, total / count as f32)
}

unsafe fn apply_effective_visibility(hwnd: HWND, ctx: &mut OverlayCtx) {
    let user_visible = OVERLAY_VISIBLE.load(Ordering::SeqCst);
    let mode = decode_mode(OVERLAY_MODE.load(Ordering::SeqCst));
    let has_toast = ctx.toast.as_ref().is_some_and(|(_, u)| Instant::now() < *u);
    let show = (user_visible || has_toast)
        && (!ctx.hidden_by_fs || mode != OverlayMode::Idle || has_toast);
    let _ = ShowWindow(hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
    if show {
        paint_hwnd(hwnd, ctx);
    }
}

unsafe fn ensure_anim_timer(hwnd: HWND, ctx: &OverlayCtx) {
    let mode = decode_mode(OVERLAY_MODE.load(Ordering::SeqCst));
    let has_toast = ctx.toast.is_some();
    let has_reply = ctx.reply_state.is_some();
    let target = if ctx.hovered && mode == OverlayMode::Idle && ctx.style == HandleStyle::Bump {
        1.0
    } else {
        0.0
    };
    let needs_anim = mode != OverlayMode::Idle
        || has_toast
        || has_reply
        || ctx.switcher_open
        || ctx.hud_chip_until.is_some()
        || (ctx.hovered && ctx.dock.is_some())
        || ctx.started.elapsed().as_millis() < 450
        || (ctx.hover_t - target).abs() > 0.004
        || ctx.hover_vel.abs() > 0.01;
    if needs_anim {
        let interval = if (has_toast && mode == OverlayMode::Idle)
            || ctx.switcher_open
            || (ctx.dock.is_some() && (ctx.hover_t == 1. || mode != OverlayMode::Idle))
        {
            33
        } else {
            16
        };
        let _ = SetTimer(Some(hwnd), TIMER_ANIM, interval, None);
    } else {
        let _ = KillTimer(Some(hwnd), TIMER_ANIM);
    }
}

unsafe fn snap_to_nearest_edge(cx: i32, cy: i32) -> (HandleEdge, i32, i32) {
    let (work, tb) = primary_work_and_taskbar();
    let candidates = [
        (HandleEdge::Top, (cy - work.top).max(0)),
        (HandleEdge::Bottom, (work.bottom - cy).max(0)),
        (HandleEdge::Left, (cx - work.left).max(0)),
        (HandleEdge::Right, (work.right - cx).max(0)),
    ];
    let best = candidates
        .into_iter()
        .filter(|(edge, _)| Some(*edge) != tb)
        .min_by_key(|(_, dist)| *dist)
        .map(|(edge, _)| edge)
        .unwrap_or(HandleEdge::Top);
    match best {
        HandleEdge::Top => (
            HandleEdge::Top,
            cx.clamp(work.left + 48, (work.right - 48).max(work.left + 48)),
            work.top,
        ),
        HandleEdge::Bottom => (
            HandleEdge::Bottom,
            cx.clamp(work.left + 48, (work.right - 48).max(work.left + 48)),
            (work.bottom - BUMP_THICK).max(work.top),
        ),
        HandleEdge::Left => (
            HandleEdge::Left,
            work.left,
            cy.clamp(work.top + 48, (work.bottom - 48).max(work.top + 48)),
        ),
        HandleEdge::Right => (
            HandleEdge::Right,
            (work.right - BUMP_THICK).max(work.left),
            cy.clamp(work.top + 48, (work.bottom - 48).max(work.top + 48)),
        ),
    }
}

fn on_edge_strip(ctx: &OverlayCtx, local_x: i32, local_y: i32) -> bool {
    match ctx.edge {
        HandleEdge::Top => local_y < BUMP_THICK,
        HandleEdge::Bottom => local_y >= ctx.last_h - BUMP_THICK,
        HandleEdge::Left => local_x < BUMP_THICK,
        HandleEdge::Right => local_x >= ctx.last_w - BUMP_THICK,
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ctx_ptr = CTX.with(Cell::get);
    if ctx_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &mut *ctx_ptr;

    match msg {
        WM_NCHITTEST => LRESULT(HTCLIENT as isize),
        WM_SYNC_STATE => {
            ctx.started = Instant::now();
            let mode = decode_mode(OVERLAY_MODE.load(Ordering::SeqCst));
            match mode {
                OverlayMode::Recording | OverlayMode::Refining => {
                    hide_switcher(ctx);
                    if mode == OverlayMode::Recording {
                        hide_reply(ctx);
                        ctx.hud_chip_until =
                            Some(Instant::now() + Duration::from_millis(HUD_CHIP_HOLD_MS));
                        ctx.chip_hold_suppress = true;
                    } else {
                        ctx.hud_chip_until = None;
                        ctx.chip_hold_suppress = false;
                    }
                    ctx.chip_hovered = false;
                    ctx.hud_pill_key = None;
                    ctx.flash_until = None;
                    ctx.hovered = false;
                    ctx.hover_t = 0.0;
                    ctx.hover_vel = 0.0;
                }
                OverlayMode::Done => {
                    ctx.hud_chip_until = None;
                    ctx.chip_hovered = false;
                    ctx.chip_hold_suppress = false;
                    ctx.hud_pill_key = None;
                    ctx.flash_until = Some(Instant::now() + std::time::Duration::from_millis(950));
                }
                OverlayMode::Error => {
                    ctx.hud_chip_until = None;
                    ctx.chip_hovered = false;
                    ctx.chip_hold_suppress = false;
                    ctx.hud_pill_key = None;
                    ctx.flash_until = Some(Instant::now() + std::time::Duration::from_millis(1600));
                }
                OverlayMode::Idle => {
                    ctx.hud_chip_until = None;
                    ctx.chip_hovered = false;
                    ctx.chip_hold_suppress = false;
                    ctx.flash_until = None;
                    ctx.hud_pill_key = None;
                    if !ctx.switcher_open && !ctx.tip_hwnd.0.is_null() {
                        let _ = ShowWindow(ctx.tip_hwnd, SW_HIDE);
                    }
                }
            }
            apply_effective_visibility(hwnd, ctx);
            ensure_anim_timer(hwnd, ctx);
            LRESULT(0)
        }
        WM_SET_VISIBLE => {
            hide_switcher(ctx);
            ctx.hovered = false;
            ctx.hover_t = 0.;
            ctx.hover_vel = 0.;
            apply_effective_visibility(hwnd, ctx);
            ensure_anim_timer(hwnd, ctx);
            LRESULT(0)
        }
        WM_SET_CONFIG => {
            hide_switcher(ctx);
            let prev_style = ctx.style;
            let prev_edge = ctx.edge;
            let (work, tb) = primary_work_and_taskbar();
            ctx.style = decode_style(OVERLAY_STYLE.load(Ordering::SeqCst));
            ctx.edge = avoid_taskbar(decode_edge(OVERLAY_EDGE.load(Ordering::SeqCst)), tb);
            ctx.auto_hide_fs = OVERLAY_AUTOHIDE_FS.load(Ordering::SeqCst);
            ctx.hovered = false;
            ctx.hover_t = 0.0;
            ctx.hover_vel = 0.0;

            let _ = SetTimer(Some(hwnd), TIMER_FULLSCREEN, 1500, None);
            if !ctx.auto_hide_fs {
                ctx.hidden_by_fs = false;
            }
            if ctx.style != prev_style || ctx.edge != prev_edge {
                if ctx.style == HandleStyle::Bump {
                    if ctx.edge == HandleEdge::Top || ctx.edge == HandleEdge::Bottom {
                        ctx.anchor_x = (work.left + work.right) / 2;
                    } else {
                        ctx.anchor_y = (work.top + work.bottom) / 2;
                    }
                } else {
                    ctx.cur_x = (work.right - CAPSULE_SIZE - 28).max(work.left + 8);
                    ctx.cur_y = (work.bottom - CAPSULE_SIZE - 40).max(work.top + 8);
                }
            }
            ctx.dark_bg = sample_adjacent_dark_bg(ctx);
            apply_effective_visibility(hwnd, ctx);
            ensure_anim_timer(hwnd, ctx);
            LRESULT(0)
        }
        WM_REFRESH => {
            ctx.dock = None;
            ctx.dark_bg = sample_adjacent_dark_bg(ctx);
            apply_effective_visibility(hwnd, ctx);
            ensure_anim_timer(hwnd, ctx);
            LRESULT(0)
        }
        WM_SHOW_TOAST => {
            if let Ok(mut guard) = PENDING_TOAST.lock() {
                if let Some(label) = guard.take() {
                    if ctx.switcher_open {
                        paint_switcher(ctx);
                    } else {
                        ctx.toast =
                            Some((label, Instant::now() + Duration::from_millis(TOAST_HOLD_MS)));
                        ctx.hovered = false;
                        ctx.hover_t = 0.0;
                        ctx.hover_vel = 0.0;
                        ctx.dark_bg = sample_toast_dark_bg(ctx.dark_bg);
                        apply_effective_visibility(hwnd, ctx);
                        ensure_anim_timer(hwnd, ctx);
                    }
                }
            }
            LRESULT(0)
        }
        WM_SHOW_REPLY => {
            if let Ok(mut guard) = PENDING_REPLY.lock() {
                if let Some((title, body, sanitize_error)) = guard.take() {
                    let clean_body = if sanitize_error {
                        reply::friendly_reply(&body)
                    } else {
                        reply::preview_reply(&body)
                    };
                    let hold = reply::hold_duration_ms(&clean_body);
                    ctx.toast = None;
                    ctx.reply_state = Some((
                        title,
                        clean_body,
                        Instant::now() + Duration::from_millis(hold),
                        false,
                        hold,
                    ));
                    ctx.dark_bg = sample_adjacent_dark_bg(ctx);
                    paint_reply(ctx);
                    ensure_anim_timer(hwnd, ctx);
                }
            }
            LRESULT(0)
        }
        WM_SWITCHER_STATE => {
            if ctx.switcher_open {
                paint_switcher(ctx);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_FULLSCREEN {
                if !ctx.dragging && OVERLAY_VISIBLE.load(Ordering::SeqCst) {
                    if ctx.auto_hide_fs {
                        let fs = !dashboard_focused() && should_hide_for_fullscreen();
                        if fs != ctx.hidden_by_fs {
                            ctx.hidden_by_fs = fs;
                            apply_effective_visibility(hwnd, ctx);
                        }
                    }
                    if !ctx.hidden_by_fs
                        && decode_mode(OVERLAY_MODE.load(Ordering::SeqCst)) == OverlayMode::Idle
                    {
                        let next_dark = sample_adjacent_dark_bg(ctx);
                        if next_dark != ctx.dark_bg {
                            ctx.dark_bg = next_dark;
                            paint_hwnd(hwnd, ctx);
                        }
                    }
                }
                return LRESULT(0);
            }
            if wparam.0 == TIMER_ANIM {
                let mode = decode_mode(OVERLAY_MODE.load(Ordering::SeqCst));
                if ctx.switcher_open || ctx.hovered {
                    let mut pt = POINT::default();
                    let mut rect = RECT::default();
                    let valid =
                        GetCursorPos(&mut pt).is_ok() && GetWindowRect(hwnd, &mut rect).is_ok();
                    let over_trigger = valid
                        && mode == OverlayMode::Idle
                        && ctx.toast.is_none()
                        && ctx.dock.is_some_and(|dock| {
                            dock.is_switcher_hit(mode, pt.x - rect.left, pt.y - rect.top)
                        });
                    let esc = (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0;
                    let mouse_down = (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;
                    if !over_trigger {
                        ctx.over_trigger_since = None;
                    } else if !ctx.dragging && !ctx.switcher_open && !mouse_down && !esc {
                        let since = ctx.over_trigger_since.get_or_insert_with(Instant::now);
                        if since.elapsed().as_millis() >= 180 {
                            ctx.switcher_open = true;
                            paint_switcher(ctx);
                        }
                    }
                    if ctx.switcher_open {
                        let (sx, sy, sw, sh) = ctx.switcher_pos;
                        let inside = valid
                            && ((rect.left..rect.right).contains(&pt.x)
                                && (rect.top..rect.bottom).contains(&pt.y)
                                || (sx..sx + sw).contains(&pt.x) && (sy..sy + sh).contains(&pt.y));
                        if inside {
                            ctx.outside_since = None;
                        }
                        let left = !inside
                            && !ctx.switcher_pinned
                            && ctx
                                .outside_since
                                .get_or_insert_with(Instant::now)
                                .elapsed()
                                .as_millis()
                                >= 300;
                        if mode != OverlayMode::Idle || esc || left || (!inside && mouse_down) {
                            hide_switcher(ctx);
                            if !inside {
                                ctx.hovered = false;
                            }
                            // Require leaving the trigger before opening again after Escape.
                            if over_trigger {
                                ctx.over_trigger_since = None;
                                ctx.hovered = false;
                            }
                        }
                    }
                } else {
                    ctx.over_trigger_since = None;
                }
                if ctx.hovered && !ctx.dragging && mode == OverlayMode::Idle && !ctx.switcher_open {
                    let mut pt = POINT::default();
                    let mut rect = RECT::default();
                    if GetCursorPos(&mut pt).is_ok() && GetWindowRect(hwnd, &mut rect).is_ok() {
                        let pad = 8;
                        let inside = pt.x >= rect.left - pad
                            && pt.x <= rect.right + pad
                            && pt.y >= rect.top - pad
                            && pt.y <= rect.bottom + pad;
                        if !inside && !(ctx.dock.is_some() && dashboard_focused()) {
                            ctx.hovered = false;
                        }
                    }
                }
                if let Some((_, until)) = &ctx.toast {
                    if Instant::now() >= *until {
                        ctx.toast = None;
                        apply_effective_visibility(hwnd, ctx);
                    }
                }
                if let Some((_, _, ref mut until, ref mut hovered, hold_ms)) = ctx.reply_state {
                    let mut pt = POINT::default();
                    let (rx, ry, rw, rh) = ctx.reply_pos;
                    let inside = GetCursorPos(&mut pt).is_ok()
                        && pt.x >= rx
                        && pt.x <= rx + rw
                        && pt.y >= ry
                        && pt.y <= ry + rh;
                    *hovered = inside;
                    if inside {
                        // Pause auto-dismiss while reading/hovering over the reply card.
                        *until = Instant::now() + Duration::from_millis(hold_ms.min(2_400));
                    } else if Instant::now() >= *until {
                        hide_reply(ctx);
                    } else {
                        paint_reply(ctx);
                    }
                }
                if let Some(until) = ctx.flash_until {
                    if Instant::now() >= until {
                        ctx.flash_until = None;
                        ctx.started = Instant::now();
                        OVERLAY_MODE.store(encode_mode(OverlayMode::Idle), Ordering::SeqCst);
                        apply_effective_visibility(hwnd, ctx);
                    }
                }

                let prev_chip_hovered = ctx.chip_hovered;
                let prev_pet_hovered = ctx.pet_hovered;
                if !ctx.dragging
                    && !ctx.switcher_open
                    && matches!(mode, OverlayMode::Idle | OverlayMode::Recording)
                {
                    let mut pt = POINT::default();
                    let mut rect = RECT::default();
                    let valid =
                        GetCursorPos(&mut pt).is_ok() && GetWindowRect(hwnd, &mut rect).is_ok();
                    let inside = valid
                        && pt.x >= rect.left
                        && pt.x <= rect.right
                        && pt.y >= rect.top
                        && pt.y <= rect.bottom;
                    let on_pet = inside
                        && ctx.dock.is_some_and(|dock| {
                            dock.is_pet_face_hit(pt.x - rect.left, pt.y - rect.top)
                        });
                    ctx.pet_hovered = on_pet && ctx.toast.is_none();
                    if mode == OverlayMode::Recording {
                        if !inside {
                            ctx.chip_hold_suppress = false;
                            ctx.chip_hovered = false;
                        } else if !ctx.chip_hold_suppress {
                            ctx.chip_hovered = true;
                        }
                    } else {
                        ctx.chip_hovered = inside && ctx.toast.is_none();
                    }
                } else {
                    ctx.chip_hovered = false;
                    ctx.pet_hovered = false;
                }
                let chip_hover_changed =
                    ctx.chip_hovered != prev_chip_hovered || ctx.pet_hovered != prev_pet_hovered;
                let chip_hold_expired = ctx.hud_chip_until.is_some_and(|u| Instant::now() >= u);
                if chip_hold_expired {
                    ctx.hud_chip_until = None;
                }

                if mode == OverlayMode::Idle
                    && ctx.hovered
                    && ctx.hover_t == 1.
                    && ctx.hover_vel == 0.
                    && !chip_hover_changed
                    && !chip_hold_expired
                    && ctx.dock.is_some()
                    && ctx.dock == Dock::current(ctx.style, ctx.edge)
                    && (ctx.started.elapsed().as_secs_f32() % 3.1 - 1.5).abs() > 0.20
                {
                    return LRESULT(0);
                }
                let target =
                    if ctx.hovered && mode == OverlayMode::Idle && ctx.style == HandleStyle::Bump {
                        1.0
                    } else {
                        0.0
                    };
                let dt = 0.016f32;
                let force = (target - ctx.hover_t) * 490.0;
                ctx.hover_vel = (ctx.hover_vel + force * dt) * 0.61;
                ctx.hover_t = (ctx.hover_t + ctx.hover_vel * dt).clamp(0.0, 1.08);
                if (ctx.hover_t - target).abs() <= 0.004 && ctx.hover_vel.abs() <= 0.01 {
                    ctx.hover_t = target;
                    ctx.hover_vel = 0.0;
                }

                paint_hwnd(hwnd, ctx);
                ensure_anim_timer(hwnd, ctx);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let entered = !ctx.tracking_leave;
            if entered {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                ctx.tracking_leave = true;
            }
            if entered
                && ctx.toast.is_none()
                && !ctx.hovered
                && ctx.style == HandleStyle::Bump
                && decode_mode(OVERLAY_MODE.load(Ordering::SeqCst)) == OverlayMode::Idle
            {
                ctx.hovered = true;
                ensure_anim_timer(hwnd, ctx);
            }

            let started_on_strip = on_edge_strip(
                ctx,
                ctx.drag_start_cursor.0 - ctx.drag_start_win.0,
                ctx.drag_start_cursor.1 - ctx.drag_start_win.1,
            );
            if ctx.dragging
                && (ctx.dock.is_none()
                    || (started_on_strip
                        && decode_mode(OVERLAY_MODE.load(Ordering::SeqCst)) == OverlayMode::Idle))
            {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let dx = pt.x - ctx.drag_start_cursor.0;
                let dy = pt.y - ctx.drag_start_cursor.1;
                if dx.abs() > 4 || dy.abs() > 4 {
                    ctx.drag_moved = true;
                }
                if ctx.drag_moved {
                    let (work, _) = primary_work_and_taskbar();
                    ctx.cur_x = (ctx.drag_start_win.0 + dx)
                        .clamp(work.left, (work.right - ctx.last_w).max(work.left));
                    ctx.cur_y = (ctx.drag_start_win.1 + dy)
                        .clamp(work.top, (work.bottom - ctx.last_h).max(work.top));
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        ctx.cur_x,
                        ctx.cur_y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            ctx.tracking_leave = false;
            if !ctx.dragging && ctx.hovered && ctx.dock.is_none() {
                ctx.hovered = false;
                ensure_anim_timer(hwnd, ctx);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mut rect = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rect);
            ctx.dragging = true;
            ctx.drag_moved = false;
            ctx.drag_start_cursor = (pt.x, pt.y);
            ctx.drag_start_win = (rect.left, rect.top);
            let _ = SetCapture(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if ctx.dragging {
                ctx.dragging = false;
                let _ = ReleaseCapture();
                if ctx.drag_moved {
                    if ctx.style == HandleStyle::Bump
                        && decode_mode(OVERLAY_MODE.load(Ordering::SeqCst)) == OverlayMode::Idle
                    {
                        let mid_x = ctx.cur_x + ctx.last_w / 2;
                        let mid_y = ctx.cur_y + ctx.last_h / 2;
                        let (edge, sx, sy) = snap_to_nearest_edge(mid_x, mid_y);
                        ctx.edge = edge;
                        ctx.anchor_x = mid_x;
                        ctx.anchor_y = mid_y;
                        ctx.cur_x = sx;
                        ctx.cur_y = sy;
                        ctx.hovered = false;
                        ctx.hover_t = 0.0;
                        ctx.hover_vel = 0.0;
                        paint_hwnd(hwnd, ctx);
                        (ctx.callback)(OverlayAction::EdgeChanged(edge, sx, sy));
                    } else {
                        (ctx.callback)(OverlayAction::Moved(ctx.cur_x, ctx.cur_y));
                    }
                } else {
                    let local_x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let local_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let mode = decode_mode(OVERLAY_MODE.load(Ordering::SeqCst));
                    if ctx.toast.is_some() {
                        ctx.toast = None;
                        apply_effective_visibility(hwnd, ctx);
                        ensure_anim_timer(hwnd, ctx);
                        return LRESULT(0);
                    }
                    if let Some(dock) = ctx.dock {
                        if dock.is_switcher_hit(mode, local_x, local_y) {
                            if ctx.switcher_pinned {
                                hide_switcher(ctx);
                                ctx.hovered = false;
                            } else {
                                ctx.switcher_open = true;
                                ctx.switcher_pinned = true;
                                ctx.switcher_hover = None;
                                paint_switcher(ctx);
                                ensure_anim_timer(hwnd, ctx);
                            }
                        } else if mode == OverlayMode::Idle
                            && on_edge_strip(ctx, local_x, local_y)
                            && dashboard_focused()
                        {
                            hide_switcher(ctx);
                            ctx.hovered = false;
                            ensure_anim_timer(hwnd, ctx);
                        } else if let Some(action) = dock.action(mode, local_x, local_y) {
                            hide_switcher(ctx);
                            (ctx.callback)(action);
                        }
                        return LRESULT(0);
                    }
                    match mode {
                        OverlayMode::Recording => {
                            let vert = ctx.style == HandleStyle::Bump && is_vertical_edge(ctx.edge);
                            let (pos, len) = if vert {
                                (local_y, ctx.last_h)
                            } else {
                                (local_x, ctx.last_w)
                            };
                            if pos >= len - 28 {
                                (ctx.callback)(OverlayAction::CancelRecord);
                            } else if pos >= len - 52 {
                                (ctx.callback)(OverlayAction::StopRecord);
                            } else {
                                (ctx.callback)(OverlayAction::ToggleRecord);
                            }
                        }
                        OverlayMode::Idle
                            if ctx.style == HandleStyle::Bump && ctx.hover_t >= 0.45 =>
                        {
                            let t = if is_vertical_edge(ctx.edge) {
                                local_y as f32 / ctx.last_h.max(1) as f32
                            } else {
                                local_x as f32 / ctx.last_w.max(1) as f32
                            };
                            if t < 0.28 {
                                (ctx.callback)(OverlayAction::Navigate("studio"));
                            } else if t < 0.60 {
                                (ctx.callback)(OverlayAction::ToggleRecord);
                            } else if t < 0.80 {
                                (ctx.callback)(OverlayAction::Navigate("engine"));
                            } else {
                                (ctx.callback)(OverlayAction::Navigate("archive"));
                            }
                        }
                        _ => {
                            (ctx.callback)(OverlayAction::ToggleRecord);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            (ctx.callback)(OverlayAction::Navigate("studio"));
            LRESULT(0)
        }
        m if m == crate::win32_ops::WM_OPEN_DASHBOARD => {
            let target = if wparam.0 == 1 { "control" } else { "studio" };
            (ctx.callback)(OverlayAction::Navigate(target));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn hide_reply(ctx: &mut OverlayCtx) {
    ctx.reply_state = None;
    if !ctx.reply_hwnd.0.is_null() {
        let _ = ShowWindow(ctx.reply_hwnd, SW_HIDE);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn composite_wrapped_text(
    pixels: &mut [u8],
    out_w: i32,
    out_h: i32,
    text: &str,
    font_px: i32,
    weight: i32,
    rect: RECT,
    fg: (f32, f32, f32),
    alpha_scale: f32,
) -> i32 {
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return 0;
    }
    let face = if text.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c)) {
        "Nirmala UI\0"
    } else {
        "Segoe UI Variable Text\0"
    };
    let face_w: Vec<u16> = face.encode_utf16().collect();
    let hdc = CreateCompatibleDC(None);
    if hdc.0.is_null() {
        return 0;
    }
    let hfont = CreateFontW(
        -font_px,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        ANTIALIASED_QUALITY,
        (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
        PCWSTR(face_w.as_ptr()),
    );
    let old_font = SelectObject(hdc, hfont.into());

    let mut measure = rect;
    let mut wide_mut = wide.clone();
    DrawTextW(
        hdc,
        &mut wide_mut,
        &mut measure,
        DT_LEFT | DT_WORDBREAK | DT_CALCRECT | DT_NOPREFIX,
    );
    let measured_h = (measure.bottom - measure.top).max(font_px);

    if !pixels.is_empty() && out_w > 0 && out_h > 0 {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: out_w,
                biHeight: -out_h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = ptr::null_mut();
        if let Ok(hbmp) = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            if !bits.is_null() {
                let old_bmp = SelectObject(hdc, hbmp.into());
                let byte_len = (out_w * out_h * 4) as usize;
                let mask = std::slice::from_raw_parts_mut(bits as *mut u8, byte_len);
                mask.fill(0);
                let _ = SetBkMode(hdc, OPAQUE);
                let _ = SetBkColor(hdc, COLORREF(0));
                let _ = SetTextColor(hdc, COLORREF(0x00FF_FFFF));
                let mut draw_rc = rect;
                DrawTextW(
                    hdc,
                    &mut wide_mut,
                    &mut draw_rc,
                    DT_LEFT | DT_WORDBREAK | DT_NOPREFIX | DT_NOCLIP,
                );
                for oy in 0..out_h {
                    for ox in 0..out_w {
                        let idx = ((oy * out_w + ox) * 4) as usize;
                        let lum = mask[idx].max(mask[idx + 1]).max(mask[idx + 2]);
                        if lum > 4 {
                            let sa = (lum as f32 / 255.0 * alpha_scale).clamp(0.0, 1.0);
                            let inv = 1.0 - sa;
                            let db = pixels[idx] as f32 / 255.0;
                            let dg = pixels[idx + 1] as f32 / 255.0;
                            let dr = pixels[idx + 2] as f32 / 255.0;
                            let da = pixels[idx + 3] as f32 / 255.0;
                            pixels[idx] = ((fg.2 * sa + db * inv) * 255.0).clamp(0.0, 255.0) as u8;
                            pixels[idx + 1] =
                                ((fg.1 * sa + dg * inv) * 255.0).clamp(0.0, 255.0) as u8;
                            pixels[idx + 2] =
                                ((fg.0 * sa + dr * inv) * 255.0).clamp(0.0, 255.0) as u8;
                            pixels[idx + 3] = ((sa + da * inv) * 255.0).clamp(0.0, 255.0) as u8;
                        }
                    }
                }
                let _ = SelectObject(hdc, old_bmp);
            }
            let _ = DeleteObject(hbmp.into());
        }
    }

    let _ = SelectObject(hdc, old_font);
    let _ = DeleteObject(hfont.into());
    let _ = DeleteDC(hdc);
    measured_h
}

unsafe fn paint_reply(ctx: &mut OverlayCtx) {
    if ctx.reply_hwnd.0.is_null() {
        return;
    }
    let Some((title, body, until, hovered, _)) = ctx.reply_state.clone() else {
        let _ = ShowWindow(ctx.reply_hwnd, SW_HIDE);
        return;
    };
    let rem_ms = until
        .saturating_duration_since(Instant::now())
        .as_secs_f32()
        * 1000.0;
    let fade = if hovered {
        1.0
    } else {
        (rem_ms / 240.0).clamp(0.0, 1.0)
    };
    let dpi = display_dpi_scale();
    let pet_px = f32::from(PET_SIZE.load(Ordering::Relaxed)).max(76.0);
    let ui = (pet_px / 76.0).clamp(1.0, 1.35).max(dpi);
    let (work, _) = primary_work_and_taskbar();
    let work_w = (work.right - work.left).max(360);
    let card_w = ((work_w as f32 * 0.34) as i32)
        .clamp(
            (reply::CARD_MIN_W as f32 * ui).round() as i32,
            (reply::CARD_MAX_W as f32 * ui).round() as i32,
        )
        .min((work_w - 24).max(260));
    let pad_x = (reply::CARD_PAD_X as f32 * ui).round() as i32;
    let pad_y = (reply::CARD_PAD_Y as f32 * ui).round() as i32;
    // Keep reply/clarification questions comfortably readable even at Small pet size / 100% DPI.
    let body_font = ((17.0 * ui).round() as i32).clamp(17, 23);
    let title_font = ((15.0 * ui).round() as i32).clamp(15, 20);
    let inner_w = (card_w - pad_x * 2).max(180);
    let mut empty = [];
    let body_h = composite_wrapped_text(
        &mut empty,
        0,
        0,
        &body,
        body_font,
        400,
        RECT {
            left: 0,
            top: 0,
            right: inner_w,
            bottom: (480.0 * ui).round() as i32,
        },
        (0.0, 0.0, 0.0),
        1.0,
    )
    .clamp((28.0 * ui).round() as i32, (400.0 * ui).round() as i32);
    let header_h = (28.0 * ui).round() as i32;
    let card_h = (pad_y + header_h + 8 + body_h + pad_y)
        .clamp((86.0 * ui).round() as i32, (520.0 * ui).round() as i32);

    let pet_id = (PET_SIZE.load(Ordering::Relaxed) > 0).then(crate::pets::active);
    let (mut pixels, dark_bg) =
        reply::render_card_backdrop(card_w, card_h, pet_id, ctx.dark_bg, fade);
    let title_fg = if dark_bg {
        (0.84, 0.92, 0.95)
    } else {
        (0.08, 0.16, 0.18)
    };
    let body_fg = if dark_bg {
        (0.92, 0.96, 0.98)
    } else {
        (0.07, 0.13, 0.15)
    };
    composite_wrapped_text(
        &mut pixels,
        card_w,
        card_h,
        &title,
        title_font,
        600,
        RECT {
            left: pad_x + 14,
            top: pad_y - 1,
            right: card_w - reply::CLOSE_SIZE - 18,
            bottom: pad_y + header_h,
        },
        title_fg,
        fade,
    );
    composite_wrapped_text(
        &mut pixels,
        card_w,
        card_h,
        &body,
        body_font,
        400,
        RECT {
            left: pad_x,
            top: pad_y + header_h + 4,
            right: card_w - pad_x,
            bottom: card_h - pad_y,
        },
        body_fg,
        fade,
    );

    let mut main_rect = RECT::default();
    let _ = GetWindowRect(ctx.main_hwnd, &mut main_rect);
    let (rx, ry) = reply::anchor_reply_pos(
        (
            main_rect.left,
            main_rect.top,
            main_rect.right,
            main_rect.bottom,
        ),
        card_w,
        card_h,
        ctx.style,
        ctx.edge,
        (work.left, work.top, work.right, work.bottom),
    );
    ctx.reply_pos = (rx, ry, card_w, card_h);
    present_layered(ctx.reply_hwnd, rx, ry, card_w, card_h, &pixels);
    let _ = ShowWindow(ctx.reply_hwnd, SW_SHOWNOACTIVATE);
}

unsafe extern "system" fn reply_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let raw = CTX.with(|slot| slot.get());
    if raw.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &mut *raw;
    match msg {
        WM_NCHITTEST => LRESULT(HTCLIENT as isize),
        WM_LBUTTONUP | WM_RBUTTONUP => {
            hide_reply(ctx);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn switcher_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ctx_ptr = CTX.with(Cell::get);
    if ctx_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &mut *ctx_ptr;

    match msg {
        WM_NCHITTEST => LRESULT(HTCLIENT as isize),
        WM_MOUSEMOVE => {
            if !ctx.switcher_tracking {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                ctx.switcher_tracking = true;
            }
            let lx = (lparam.0 & 0xFFFF) as i16 as i32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let scale = ctx
                .dock
                .map(|dock| switcher_scale_for(dock.chip_layout().4))
                .unwrap_or(1.0);
            let next_hover =
                switcher::hit_test_scaled(current_switcher_state(), ctx.edge, scale, lx, ly)
                    .map(|(idx, _)| idx);
            if next_hover != ctx.switcher_hover {
                ctx.switcher_hover = next_hover;
                paint_switcher(ctx);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            ctx.switcher_tracking = false;
            if ctx.switcher_hover.is_some() {
                ctx.switcher_hover = None;
                paint_switcher(ctx);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let lx = (lparam.0 & 0xFFFF) as i16 as i32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let state = current_switcher_state();
            let scale = ctx
                .dock
                .map(|dock| switcher_scale_for(dock.chip_layout().4))
                .unwrap_or(1.0);
            if let Some((_, item)) = switcher::hit_test_scaled(state, ctx.edge, scale, lx, ly) {
                match item {
                    SwitcherItem::Mode(mode) => {
                        hide_switcher(ctx);
                        (ctx.callback)(OverlayAction::SetMode(mode));
                    }
                    SwitcherItem::Language => {
                        (ctx.callback)(OverlayAction::CycleLanguage);
                    }
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn spawn_overlay<F>(
    meter: AudioMeter,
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
    OVERLAY_VISIBLE.store(visible, Ordering::SeqCst);
    OVERLAY_STYLE.store(encode_style(style), Ordering::SeqCst);
    OVERLAY_EDGE.store(encode_edge(edge), Ordering::SeqCst);
    OVERLAY_AUTOHIDE_FS.store(auto_hide_fs, Ordering::SeqCst);

    thread::Builder::new()
        .name("decibeat-overlay".to_string())
        .spawn(move || unsafe {
            let class_name: Vec<u16> = "DecibeatBeatOrb\0".encode_utf16().collect();
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();

            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinst.into(),
                hCursor: cursor,
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let (work, tb) = primary_work_and_taskbar();
            let edge = avoid_taskbar(edge, tb);
            let (init_w, init_h) = target_dimensions(OverlayMode::Idle, style, edge, 0.0);
            let anchor_x = initial_pos
                .0
                .map(|x| x + init_w / 2)
                .unwrap_or((work.left + work.right) / 2);
            let anchor_y = initial_pos
                .1
                .map(|y| y + init_h / 2)
                .unwrap_or((work.top + work.bottom) / 2);
            let start_x = initial_pos
                .0
                .unwrap_or(work.right - CAPSULE_SIZE - 28)
                .clamp(work.left + 8, (work.right - init_w - 8).max(work.left + 8));
            let start_y = initial_pos
                .1
                .unwrap_or(work.bottom - CAPSULE_SIZE - 40)
                .clamp(work.top + 8, (work.bottom - init_h - 8).max(work.top + 8));

            let ctx = Box::new(OverlayCtx {
                meter,
                callback: Box::new(callback),
                dock: None,
                started: Instant::now(),
                hover_t: 0.0,
                hover_vel: 0.0,
                hovered: false,
                tracking_leave: false,
                hidden_by_fs: false,
                flash_until: None,
                dragging: false,
                drag_moved: false,
                drag_start_cursor: (0, 0),
                drag_start_win: (0, 0),
                last_w: init_w,
                last_h: init_h,
                cur_x: start_x,
                cur_y: start_y,
                anchor_x,
                anchor_y,
                edge,
                style,
                auto_hide_fs,
                dark_bg: false,
                toast: None,
                main_hwnd: HWND(ptr::null_mut()),
                switcher_hwnd: HWND(ptr::null_mut()),
                tip_hwnd: HWND(ptr::null_mut()),
                reply_hwnd: HWND(ptr::null_mut()),
                reply_state: None,
                reply_pos: (0, 0, 0, 0),
                switcher_open: false,
                switcher_pinned: false,
                over_trigger_since: None,
                outside_since: None,
                switcher_hover: None,
                switcher_tracking: false,
                switcher_pos: (0, 0, 0, 0),
                hud_chip_until: None,
                chip_hovered: false,
                pet_hovered: false,
                chip_hold_suppress: false,
                hud_pill_key: None,
            });
            let raw_ctx = Box::into_raw(ctx);
            CTX.with(|slot| slot.set(raw_ctx));

            let sw_class: Vec<u16> = "DecibeatSwitcher\0".encode_utf16().collect();
            let sw_wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(switcher_wnd_proc),
                hInstance: hinst.into(),
                hCursor: cursor,
                lpszClassName: PCWSTR(sw_class.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&sw_wc);

            let hwnd = match CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(ptr::null()),
                WS_POPUP,
                start_x,
                start_y,
                init_w,
                init_h,
                None,
                None,
                Some(hinst.into()),
                None,
            ) {
                Ok(h) => h,
                Err(err) => {
                    eprintln!("[decibeat] Failed to create floating handle: {err}");
                    CTX.with(|slot| slot.set(ptr::null_mut()));
                    let _ = Box::from_raw(raw_ctx);
                    return;
                }
            };
            let switcher_hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(sw_class.as_ptr()),
                PCWSTR(ptr::null()),
                WS_POPUP,
                0,
                0,
                40,
                34,
                Some(hwnd),
                None,
                Some(hinst.into()),
                None,
            )
            .unwrap_or_default();
            let tip_hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT,
                PCWSTR(sw_class.as_ptr()),
                PCWSTR(ptr::null()),
                WS_POPUP,
                0,
                0,
                64,
                TIP_H,
                Some(hwnd),
                None,
                Some(hinst.into()),
                None,
            )
            .unwrap_or_default();

            let reply_class: Vec<u16> = "DecibeatReplyCard\0".encode_utf16().collect();
            let reply_wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(reply_wnd_proc),
                hInstance: hinst.into(),
                hCursor: cursor,
                lpszClassName: PCWSTR(reply_class.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&reply_wc);
            let reply_hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(reply_class.as_ptr()),
                PCWSTR(ptr::null()),
                WS_POPUP,
                0,
                0,
                280,
                96,
                Some(hwnd),
                None,
                Some(hinst.into()),
                None,
            )
            .unwrap_or_default();

            (*raw_ctx).main_hwnd = hwnd;
            (*raw_ctx).switcher_hwnd = switcher_hwnd;
            (*raw_ctx).tip_hwnd = tip_hwnd;
            (*raw_ctx).reply_hwnd = reply_hwnd;
            OVERLAY_HWND.store(hwnd.0 as usize, Ordering::SeqCst);
            (*raw_ctx).dark_bg = sample_adjacent_dark_bg(&*raw_ctx);
            let _ = SetTimer(Some(hwnd), TIMER_FULLSCREEN, 1500, None);
            paint_hwnd(hwnd, &mut *raw_ctx);
            ensure_anim_timer(hwnd, &*raw_ctx);
            let _ = ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            OVERLAY_HWND.store(0, Ordering::SeqCst);
            if !reply_hwnd.0.is_null() {
                let _ = DestroyWindow(reply_hwnd);
            }
            if !tip_hwnd.0.is_null() {
                let _ = DestroyWindow(tip_hwnd);
            }
            if !switcher_hwnd.0.is_null() {
                let _ = DestroyWindow(switcher_hwnd);
            }
            let _ = DestroyWindow(hwnd);
            CTX.with(|slot| slot.set(ptr::null_mut()));
            let _ = Box::from_raw(raw_ctx);
        })
        .map_err(|err| format!("Failed to spawn overlay thread: {err}"))?;
    Ok(())
}

pub fn set_mode(mode: OverlayMode) {
    OVERLAY_MODE.store(encode_mode(mode), Ordering::SeqCst);
    let raw = OVERLAY_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(raw as *mut c_void)),
                WM_SYNC_STATE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

pub fn set_visible(visible: bool) {
    OVERLAY_VISIBLE.store(visible, Ordering::SeqCst);
    let raw = OVERLAY_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(raw as *mut c_void)),
                WM_SET_VISIBLE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

pub fn set_config(style: HandleStyle, edge: HandleEdge, auto_hide_fs: bool) {
    OVERLAY_STYLE.store(encode_style(style), Ordering::SeqCst);
    OVERLAY_EDGE.store(encode_edge(edge), Ordering::SeqCst);
    OVERLAY_AUTOHIDE_FS.store(auto_hide_fs, Ordering::SeqCst);
    let raw = OVERLAY_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(raw as *mut c_void)),
                WM_SET_CONFIG,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

pub fn refresh() {
    let raw = OVERLAY_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(raw as *mut c_void)),
                WM_REFRESH,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

pub fn show_toast(label: &str) {
    if let Ok(mut guard) = PENDING_TOAST.lock() {
        *guard = Some(label.to_string());
    }
    let raw = OVERLAY_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(raw as *mut c_void)),
                WM_SHOW_TOAST,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

pub fn show_reply(title: &str, body: &str) {
    post_reply(title, body, true);
}

pub fn show_ai_reply(title: &str, body: &str) {
    post_reply(title, body, false);
}

fn post_reply(title: &str, body: &str, sanitize_error: bool) {
    if let Ok(mut guard) = PENDING_REPLY.lock() {
        *guard = Some((title.to_string(), body.to_string(), sanitize_error));
    }
    let raw = OVERLAY_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(raw as *mut c_void)),
                WM_SHOW_REPLY,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

pub fn set_switcher_state(
    mode: VoiceMode,
    action_ready: bool,
    control_ready: bool,
    research_ready: bool,
    lang: LanguageMode,
) {
    let encoded_mode = match mode {
        VoiceMode::Action => 1,
        VoiceMode::ComputerUse => 2,
        VoiceMode::Research => 3,
        VoiceMode::Dictate => 0,
    };
    SWITCHER_MODE.store(encoded_mode, Ordering::SeqCst);
    SWITCHER_ACTION_READY.store(action_ready, Ordering::SeqCst);
    SWITCHER_CONTROL_READY.store(control_ready, Ordering::SeqCst);
    SWITCHER_RESEARCH_READY.store(research_ready, Ordering::SeqCst);
    SWITCHER_LANG.store(encode_lang(lang), Ordering::SeqCst);
    let raw = OVERLAY_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(raw as *mut c_void)),
                WM_SWITCHER_STATE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

/// Samples top-center pixels inside `rcWork` (just below the toast pill) for accurate dark/light contrast.
unsafe fn sample_toast_dark_bg(current_dark: bool) -> bool {
    let (work, _) = primary_work_and_taskbar();
    let hdc = GetDC(None);
    if hdc.0.is_null() {
        return current_dark;
    }
    let sy = (work.top + TOAST_H + 16).clamp(work.top, (work.bottom - 1).max(work.top));
    let mut total = 0.0f32;
    let mut count = 0u32;
    let width = (work.right - work.left).max(1);
    for offset in [-60, -30, 0, 30, 60] {
        let sx = (work.left + width / 2 + offset).clamp(work.left, (work.right - 1).max(work.left));
        let color = GetPixel(hdc, sx, sy).0;
        if color != CLR_INVALID {
            total += luminance(
                (color & 0xFF) as u8,
                ((color >> 8) & 0xFF) as u8,
                ((color >> 16) & 0xFF) as u8,
            );
            count += 1;
        }
    }
    let _ = ReleaseDC(None, hdc);
    if count == 0 {
        current_dark
    } else {
        next_dark_bg(current_dark, total / count as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taskbar_detection_and_avoidance() {
        let mon = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        assert_eq!(
            detect_taskbar_from_rects(
                mon,
                RECT {
                    bottom: 1032,
                    ..mon
                }
            ),
            Some(HandleEdge::Bottom)
        );
        assert_eq!(
            detect_taskbar_from_rects(mon, RECT { top: 48, ..mon }),
            Some(HandleEdge::Top)
        );
        assert_eq!(
            detect_taskbar_from_rects(mon, RECT { left: 64, ..mon }),
            Some(HandleEdge::Left)
        );
        assert_eq!(
            detect_taskbar_from_rects(mon, RECT { right: 1856, ..mon }),
            Some(HandleEdge::Right)
        );
        assert_eq!(detect_taskbar_from_rects(mon, mon), None);
        assert_eq!(
            avoid_taskbar(HandleEdge::Bottom, Some(HandleEdge::Bottom)),
            HandleEdge::Top
        );
        assert_eq!(
            avoid_taskbar(HandleEdge::Left, Some(HandleEdge::Bottom)),
            HandleEdge::Left
        );
    }

    #[test]
    fn side_labels_clear_the_entire_pet_dock_and_switcher_at_all_scales() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1366,
            bottom: 728,
        };
        for edge in [HandleEdge::Left, HandleEdge::Right] {
            for (tw, th) in [(150, 28), (192, 40), (320, 64)] {
                for top in [0, 170, 378] {
                    let left = if edge == HandleEdge::Left { 0 } else { 1234 };
                    let host = RECT {
                        left,
                        top,
                        right: left + 132,
                        bottom: top + 350,
                    };
                    let (x, y) =
                        compute_hud_chip_pos(host, (tw, th), Some(((66, 175), 48, 10)), edge, work);
                    assert!(x + tw + 10 <= host.left || x >= host.right + 10);
                    assert!(
                        x >= 6 && x + tw <= work.right - 6 && y >= 6 && y + th <= work.bottom - 6
                    );
                }
            }
        }
    }

    #[test]
    fn hud_chip_hugs_pet_on_all_edges() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        let reach = 48;
        let gap = 14;
        let dock_info = Some(((66, 175), reach, gap));
        let (lx, ly) = compute_hud_chip_pos(
            RECT {
                left: 1788,
                top: 400,
                right: 1920,
                bottom: 750,
            },
            (116, 44),
            dock_info,
            HandleEdge::Right,
            work,
        );
        assert_eq!(lx + 116 + gap, 1788);
        assert_eq!(ly + 22, 400 + 175);

        let (bx, by) = compute_hud_chip_pos(
            RECT {
                left: 785,
                top: 900,
                right: 1135,
                bottom: 1032,
            },
            (116, 44),
            Some(((175, 66), 58, gap)),
            HandleEdge::Bottom,
            work,
        );
        assert_eq!(bx, 785 + 175 - 58);
        assert_eq!(by + 44 + gap, 900 + 66 - 58);

        let (tx, ty) = compute_hud_chip_pos(
            RECT {
                left: 785,
                top: 0,
                right: 1135,
                bottom: 132,
            },
            (116, 44),
            Some(((175, 66), 58, gap)),
            HandleEdge::Top,
            work,
        );
        assert_eq!(tx, 785 + 175 - 58);
        assert_eq!(ty, 66 + 58 + gap);

        let (_cx, cy) = compute_hud_chip_pos(
            RECT {
                left: 500,
                top: 2,
                right: 556,
                bottom: 58,
            },
            (84, 30),
            None,
            HandleEdge::Top,
            work,
        );
        assert_eq!(cy, 2 + 56 + 8);
    }

    #[test]
    fn hud_chip_visibility_and_labels() {
        assert_eq!(
            hud_status_label(OverlayMode::Idle, VoiceMode::Dictate, false, false, false),
            None
        );
        assert_eq!(
            hud_status_label(OverlayMode::Idle, VoiceMode::Dictate, true, false, false),
            Some("Dictate · Ready")
        );
        assert_eq!(
            hud_status_label(OverlayMode::Idle, VoiceMode::Research, true, false, false),
            Some("Quick Notes · Ready")
        );
        assert_eq!(
            hud_status_label(OverlayMode::Idle, VoiceMode::Action, true, false, true),
            Some("Click to start listening")
        );
        assert_eq!(
            hud_status_label(
                OverlayMode::Recording,
                VoiceMode::Dictate,
                false,
                true,
                false
            ),
            Some("Dictate · Listening")
        );
        assert_eq!(
            hud_status_label(
                OverlayMode::Recording,
                VoiceMode::Dictate,
                false,
                false,
                false
            ),
            Some("Dictate · Listening")
        );
        assert_eq!(
            hud_status_label(
                OverlayMode::Recording,
                VoiceMode::Research,
                true,
                false,
                true
            ),
            Some("Click to stop listening")
        );
        assert_eq!(
            hud_status_label(
                OverlayMode::Refining,
                VoiceMode::Action,
                false,
                false,
                false
            ),
            Some("Thinking…")
        );
        assert_eq!(
            hud_status_label(OverlayMode::Done, VoiceMode::Dictate, false, false, false),
            Some("Done")
        );
        assert_eq!(
            hud_status_label(OverlayMode::Error, VoiceMode::Dictate, false, false, false),
            Some("Failed")
        );
    }

    #[test]
    fn switcher_keeps_gap_and_flips_away_from_edges() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        let (x, y) = compute_switcher_pos(
            RECT {
                left: 800,
                top: 0,
                right: 1120,
                bottom: 132,
            },
            280,
            46,
            (160, 66),
            HandleEdge::Top,
            8,
            work,
        );
        assert_eq!((x, y), (820, 140));

        // Near bottom taskbar: Top edge flips above if there's no room below.
        let (_, flip_y) = compute_switcher_pos(
            RECT {
                left: 800,
                top: 900,
                right: 1120,
                bottom: 1020,
            },
            280,
            46,
            (160, 66),
            HandleEdge::Top,
            8,
            work,
        );
        assert_eq!(flip_y, 900 - 8 - 46);

        // Near right edge: Left edge flips left if right side clips taskbar/monitor.
        let (flip_x, _) = compute_switcher_pos(
            RECT {
                left: 1780,
                top: 400,
                right: 1910,
                bottom: 700,
            },
            46,
            172,
            (66, 150),
            HandleEdge::Left,
            8,
            work,
        );
        assert_eq!(flip_x, 1780 - 8 - 46);
    }
}
