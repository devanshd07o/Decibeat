//! Native Win32 3D Liquid-Jelly Floating Handle ("Edge Bump" + optional "3D Box Capsule").
//! Rendered at 2x supersampling into a 32-bit premultiplied BGRA DIB with specular glass highlights,
//! internal lagoon-teal caustic refraction, 4-edge drag-and-drop snapping, jelly hover expansion,
//! and fullscreen video auto-hide (~2 MB RAM, WS_EX_NOACTIVATE, 0% idle CPU when settled).

use crate::settings::{HandleEdge, HandleStyle};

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
    Moved(i32, i32),
    EdgeChanged(HandleEdge, i32, i32),
}

static PET_SIZE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(76);
pub fn set_pet_size(size: u8) {
    PET_SIZE.store(size, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(windows)]
mod platform {
    mod dock;
    use dock::Dock;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
    use std::thread;
    use std::time::Instant;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
        AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    };
    use windows::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
        GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowRect,
        GetWindowThreadProcessId, KillTimer, LoadCursorW, PostMessageW, RegisterClassW, SetTimer,
        SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW,
        HTCLIENT, HWND_TOPMOST, IDC_ARROW, MSG, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
        SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_APP, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };

    use super::{OverlayAction, OverlayMode};
    use crate::audio::{AudioMeter, WAVEFORM_BARS};
    use crate::settings::{HandleEdge, HandleStyle};

    // Compact sizes per user request (sleek low-profile edge bump + compact listening bar)
    const BUMP_LEN: i32 = 92;
    const BUMP_THICK: i32 = 12;
    const EXPAND_LEN: i32 = 184;
    const EXPAND_THICK: i32 = 38;
    const CAPSULE_SIZE: i32 = 44;
    const LISTEN_LEN: i32 = 188;
    const LISTEN_THICK: i32 = 38;
    const REFINE_W: i32 = 96;
    const REFINE_H: i32 = 34;
    const FLASH_W: i32 = 76;
    const FLASH_H: i32 = 34;

    const SS: i32 = 2;
    const GLYPH_SS: usize = 72;
    const GLYPH_RGBA: &[u8] = include_bytes!("orb_glyph_72.bin");

    const TIMER_ANIM: usize = 1;
    const TIMER_FULLSCREEN: usize = 2;
    const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
    const WM_SYNC_STATE: u32 = WM_APP + 21;
    const WM_SET_VISIBLE: u32 = WM_APP + 22;
    const WM_SET_CONFIG: u32 = WM_APP + 25;

    static OVERLAY_HWND: AtomicUsize = AtomicUsize::new(0);
    static OVERLAY_MODE: AtomicU8 = AtomicU8::new(0);
    static OVERLAY_VISIBLE: AtomicBool = AtomicBool::new(true);
    static OVERLAY_STYLE: AtomicU8 = AtomicU8::new(0);
    static OVERLAY_EDGE: AtomicU8 = AtomicU8::new(0);
    static OVERLAY_AUTOHIDE_FS: AtomicBool = AtomicBool::new(true);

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
    }

    static mut CTX_PTR: *mut OverlayCtx = ptr::null_mut();

    fn sd_rounded_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
        let cr = r.min(hw).min(hh).max(0.0);
        let dx = (px - cx).abs() - hw + cr;
        let dy = (py - cy).abs() - hh + cr;
        (dx.max(0.0).hypot(dy.max(0.0))) + dx.max(dy).min(0.0) - cr
    }

    fn point_to_seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
        let abx = bx - ax;
        let aby = by - ay;
        let denom = abx * abx + aby * aby;
        if denom <= 1e-6 {
            return (px - ax).hypot(py - ay);
        }
        let t = (((px - ax) * abx + (py - ay) * aby) / denom).clamp(0.0, 1.0);
        (px - (ax + abx * t)).hypot(py - (ay + aby * t))
    }

    fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
        let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Straight RGBA blend into premultiplied float buffer `[b, g, r, a]`.
    fn blend_pm(dst: &mut [f32; 4], sr: f32, sg: f32, sb: f32, sa: f32) {
        if sa <= 0.001 {
            return;
        }
        let sa = sa.clamp(0.0, 1.0);
        let inv = 1.0 - sa;
        dst[0] = sb * sa + dst[0] * inv;
        dst[1] = sg * sa + dst[1] * inv;
        dst[2] = sr * sa + dst[2] * inv;
        dst[3] = sa + dst[3] * inv;
    }

    /// Bilinear sampler for the 72x72 transparent Voice-to-Nib mark.
    fn sample_glyph(u: f32, v: f32) -> [f32; 4] {
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return [0.0; 4];
        }
        let max_i = (GLYPH_SS - 1) as f32;
        let fx = u * max_i;
        let fy = v * max_i;
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(GLYPH_SS - 1);
        let y1 = (y0 + 1).min(GLYPH_SS - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let read = |x: usize, y: usize| -> [f32; 4] {
            let idx = (y * GLYPH_SS + x) * 4;
            [
                GLYPH_RGBA[idx] as f32 / 255.0,
                GLYPH_RGBA[idx + 1] as f32 / 255.0,
                GLYPH_RGBA[idx + 2] as f32 / 255.0,
                GLYPH_RGBA[idx + 3] as f32 / 255.0,
            ]
        };
        let p00 = read(x0, y0);
        let p10 = read(x1, y0);
        let p01 = read(x0, y1);
        let p11 = read(x1, y1);
        let mut out = [0.0f32; 4];
        for c in 0..4 {
            let top = p00[c] * (1.0 - tx) + p10[c] * tx;
            let bot = p01[c] * (1.0 - tx) + p11[c] * tx;
            out[c] = top * (1.0 - ty) + bot * ty;
        }
        out
    }

    fn blit_glyph_ss(buf: &mut [[f32; 4]], buf_w: i32, buf_h: i32, cx: f32, cy: f32, size: f32) {
        let half = size * 0.5;
        let x0 = (cx - half).floor().max(0.0) as i32;
        let y0 = (cy - half).floor().max(0.0) as i32;
        let x1 = (cx + half).ceil().min(buf_w as f32) as i32;
        let y1 = (cy + half).ceil().min(buf_h as f32) as i32;
        for y in y0..y1 {
            let v = (y as f32 + 0.5 - (cy - half)) / size;
            for x in x0..x1 {
                let u = (x as f32 + 0.5 - (cx - half)) / size;
                let g = sample_glyph(u, v);
                if g[3] > 0.005 {
                    blend_pm(&mut buf[(y * buf_w + x) as usize], g[0], g[1], g[2], g[3]);
                }
            }
        }
    }

    #[derive(Clone, Copy)]
    struct ShellSpec {
        cx: f32,
        cy: f32,
        hw: f32,
        hh: f32,
        rad: f32,
        accent: (f32, f32, f32),
        tinted_rim: bool,
    }

    /// Draws the translucent 3D liquid-jelly shell (specular top sheen + bottom lagoon-teal caustic).
    fn draw_jelly_shell(cell: &mut [f32; 4], px: f32, py: f32, s: ShellSpec) {
        // Soft cool mineral drop shadow
        let d_sh = sd_rounded_rect(px, py - 1.8, s.cx, s.cy, s.hw, s.hh, s.rad);
        if d_sh > -1.0 && d_sh < 5.5 {
            let sh = (1.0 - (d_sh + 1.0) / 6.5).clamp(0.0, 1.0).powi(2) * 0.22;
            blend_pm(cell, 0.05, 0.16, 0.18, sh);
        }

        let d = sd_rounded_rect(px, py, s.cx, s.cy, s.hw, s.hh, s.rad);
        let body_a = (1.0 - d).clamp(0.0, 1.0);
        if body_a > 0.001 {
            let vy = ((py - (s.cy - s.hh)) / (s.hh * 2.0).max(1.0)).clamp(0.0, 1.0);
            // Frosted pearl-celadon translucent gradient
            let br = 0.96 - vy * 0.09;
            let bg = 0.99 - vy * 0.04;
            let bb = 0.99 - vy * 0.03;
            blend_pm(cell, br, bg, bb, body_a * 0.88);

            // Internal bottom lagoon-teal liquid caustic glow
            if vy > 0.45 && d < -1.0 {
                let c_glow = ((vy - 0.45) / 0.55).powi(2) * 0.24;
                blend_pm(cell, s.accent.0, s.accent.1, s.accent.2, c_glow * body_a);
            }

            // Glossy top curved glass specular sheen
            let sheen_d = sd_rounded_rect(
                px,
                py,
                s.cx,
                s.cy - s.hh * 0.12,
                (s.hw - 3.0).max(1.0),
                (s.hh - 3.0).max(1.0),
                (s.rad - 2.0).max(1.0),
            );
            if sheen_d < 0.0 && vy < 0.48 {
                let sheen = (1.0 - vy / 0.48).powf(1.4) * 0.62;
                blend_pm(cell, 1.0, 1.0, 1.0, sheen * body_a);
            }
        }

        // Crisp 3D rim bevel (bright outer glass edge)
        let rim = (1.0 - (d + 0.9).abs() / 1.4).clamp(0.0, 1.0);
        if rim > 0.001 {
            if s.tinted_rim {
                blend_pm(cell, s.accent.0, s.accent.1, s.accent.2, rim * 0.78);
            } else {
                blend_pm(cell, 1.0, 1.0, 1.0, rim * 0.92);
                let dark_rim = (1.0 - (d - 0.2).abs() / 1.1).clamp(0.0, 1.0);
                blend_pm(cell, 0.05, 0.26, 0.27, dark_rim * 0.18);
            }
        }
    }

    fn draw_home_icon(cell: &mut [f32; 4], px: f32, py: f32, cx: f32, cy: f32, c: (f32, f32, f32)) {
        let s1 = point_to_seg(px, py, cx - 9.0, cy - 1.0, cx, cy - 9.0);
        let s2 = point_to_seg(px, py, cx, cy - 9.0, cx + 9.0, cy - 1.0);
        let s3 = point_to_seg(px, py, cx - 6.5, cy - 2.0, cx - 6.5, cy + 8.0);
        let s4 = point_to_seg(px, py, cx + 6.5, cy - 2.0, cx + 6.5, cy + 8.0);
        let s5 = point_to_seg(px, py, cx - 6.5, cy + 8.0, cx + 6.5, cy + 8.0);
        let dm = s1.min(s2).min(s3).min(s4).min(s5);
        if dm < 2.4 {
            blend_pm(cell, c.0, c.1, c.2, (1.0 - dm / 2.4) * 0.92);
        }
    }

    fn draw_gear_icon(cell: &mut [f32; 4], px: f32, py: f32, cx: f32, cy: f32, c: (f32, f32, f32)) {
        let dx = px - cx;
        let dy = py - cy;
        let dist = dx.hypot(dy);
        let ang = dy.atan2(dx);
        let ring = (dist - 6.2).abs();
        let teeth = (dist - (8.8 + (ang * 6.0).cos() * 1.6)).abs();
        let d_min = ring.min(if dist > 6.5 { teeth } else { 99.0 });
        if d_min < 2.2 {
            blend_pm(cell, c.0, c.1, c.2, (1.0 - d_min / 2.2) * 0.90);
        }
        let hole = (dist - 2.4).abs();
        if hole < 1.8 {
            blend_pm(cell, c.0, c.1, c.2, (1.0 - hole / 1.8) * 0.72);
        }
    }

    fn draw_plus_icon(cell: &mut [f32; 4], px: f32, py: f32, cx: f32, cy: f32, c: (f32, f32, f32)) {
        let s1 = point_to_seg(px, py, cx - 6.5, cy, cx + 6.5, cy);
        let s2 = point_to_seg(px, py, cx, cy - 6.5, cx, cy + 6.5);
        let dm = s1.min(s2);
        if dm < 2.2 {
            blend_pm(cell, c.0, c.1, c.2, (1.0 - dm / 2.2) * 0.80);
        }
    }

    fn is_vertical_edge(edge: HandleEdge) -> bool {
        matches!(edge, HandleEdge::Left | HandleEdge::Right)
    }

    fn target_dimensions(
        mode: OverlayMode,
        style: HandleStyle,
        edge: HandleEdge,
        hover_t: f32,
    ) -> (i32, i32) {
        match mode {
            OverlayMode::Recording => {
                if style == HandleStyle::Bump && is_vertical_edge(edge) {
                    (LISTEN_THICK, LISTEN_LEN)
                } else {
                    (LISTEN_LEN, LISTEN_THICK)
                }
            }
            OverlayMode::Refining => (REFINE_W, REFINE_H),
            OverlayMode::Done | OverlayMode::Error => (FLASH_W, FLASH_H),
            OverlayMode::Idle => match style {
                HandleStyle::Capsule => (CAPSULE_SIZE, CAPSULE_SIZE),
                HandleStyle::Bump => {
                    let t = hover_t.clamp(0.0, 1.08);
                    let len = (BUMP_LEN as f32 + (EXPAND_LEN - BUMP_LEN) as f32 * t)
                        .round()
                        .clamp(BUMP_LEN as f32, (EXPAND_LEN + 8) as f32)
                        as i32;
                    let thk = (BUMP_THICK as f32 + (EXPAND_THICK - BUMP_THICK) as f32 * t)
                        .round()
                        .clamp(BUMP_THICK as f32, (EXPAND_THICK + 4) as f32)
                        as i32;
                    if is_vertical_edge(edge) {
                        (thk, len)
                    } else {
                        (len, thk)
                    }
                }
            },
        }
    }

    fn render_frame(
        mode: OverlayMode,
        style: HandleStyle,
        edge: HandleEdge,
        hover_t: f32,
        phase: f32,
        rms: f32,
        waveform: &[f32; WAVEFORM_BARS],
    ) -> (i32, i32, Vec<u8>) {
        let (out_w, out_h) = target_dimensions(mode, style, edge, hover_t);
        let w = out_w * SS;
        let h = out_h * SS;
        let mut ss_buf = vec![[0.0f32; 4]; (w * h) as usize];

        let teal = (0.05f32, 0.49f32, 0.48f32); // #0d7c7b
        let aqua = (0.22f32, 0.74f32, 0.97f32); // #38bdf8
        let coral = (0.06f32, 0.65f32, 0.91f32); // calm ice-cyan (#0ea5e9) — zero reddish tint
        let pine = (0.06f32, 0.13f32, 0.13f32); // #102022
        let slate = (0.28f32, 0.37f32, 0.38f32);

        let cx = w as f32 * 0.5;
        let cy = h as f32 * 0.5;
        let hw = (cx - 4.0).max(2.0);
        let hh = (cy - 4.0).max(2.0);
        let rad = match (mode, style) {
            (OverlayMode::Idle, HandleStyle::Capsule) => 28.0,
            _ => hw.min(hh),
        };

        let accent = match mode {
            OverlayMode::Done => (0.05f32, 0.56f32, 0.51f32),
            OverlayMode::Error => (0.28f32, 0.37f32, 0.42f32),
            _ => teal,
        };
        let tinted_rim = matches!(mode, OverlayMode::Done | OverlayMode::Error);

        let shell = ShellSpec {
            cx,
            cy,
            hw,
            hh,
            rad,
            accent,
            tinted_rim,
        };

        let reveal = smoothstep(0.0, 0.30, phase);
        let sweep = phase * 3.2 - 0.2;
        // Pass 1: 3D liquid-jelly shell
        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5;
                let cell = &mut ss_buf[(y * w + x) as usize];
                draw_jelly_shell(cell, px, py, shell);

                match mode {
                    OverlayMode::Idle if style == HandleStyle::Bump => {
                        let vert = is_vertical_edge(edge);
                        if hover_t < 0.38 {
                            // Low-profile glowing core indicator inside slim edge bump
                            let core_hw = if vert {
                                2.5
                            } else {
                                hw * (0.18 + 0.22 * reveal)
                            };
                            let core_hh = if vert {
                                hh * (0.18 + 0.22 * reveal)
                            } else {
                                2.5
                            };
                            let cd = sd_rounded_rect(px, py, cx, cy, core_hw, core_hh, 3.0);
                            if cd < 1.2 {
                                let ca = (1.0 - cd / 1.2).clamp(0.0, 1.0) * (1.0 - hover_t / 0.38);
                                let mix = if vert {
                                    (py / h as f32).clamp(0.0, 1.0)
                                } else {
                                    (px / w as f32).clamp(0.0, 1.0)
                                };
                                let cr = teal.0 * (1.0 - mix) + aqua.0 * mix;
                                let cg = teal.1 * (1.0 - mix) + aqua.1 * mix;
                                let cb = teal.2 * (1.0 - mix) + aqua.2 * mix;
                                blend_pm(cell, cr, cg, cb, ca);
                                let shine = 1.0 - smoothstep(0.0, 0.14, (mix - sweep).abs());
                                blend_pm(cell, 1.0, 1.0, 1.0, ca * shine * 0.75);
                            }
                        } else {
                            let ia = smoothstep(0.38, 0.78, hover_t);
                            let slots: [(f32, f32); 4] = if vert {
                                [
                                    (cx, h as f32 * 0.16),
                                    (cx, h as f32 * 0.43),
                                    (cx, h as f32 * 0.70),
                                    (cx, h as f32 * 0.87),
                                ]
                            } else {
                                [
                                    (w as f32 * 0.14, cy),
                                    (w as f32 * 0.44, cy),
                                    (w as f32 * 0.72, cy),
                                    (w as f32 * 0.88, cy),
                                ]
                            };
                            // Home icon
                            if (px - slots[0].0).hypot(py - slots[0].1) < 20.0 {
                                let mut tmp = [0.0; 4];
                                draw_home_icon(&mut tmp, px, py, slots[0].0, slots[0].1, slate);
                                blend_pm(cell, tmp[2], tmp[1], tmp[0], tmp[3] * ia);
                            }
                            // Central 3D glossy lagoon-teal orb backdrop
                            let od = (px - slots[1].0).hypot(py - slots[1].1);
                            if od < 26.0 {
                                let oa = (1.0 - (od - 23.0).max(0.0) / 3.0).clamp(0.0, 1.0) * ia;
                                let shine = (1.0
                                    - ((px - slots[1].0 + 7.0).hypot(py - slots[1].1 + 8.0))
                                        / 24.0)
                                    .clamp(0.0, 1.0);
                                let rr = teal.0 + shine * 0.48;
                                let rg = teal.1 + shine * 0.42;
                                let rb = teal.2 + shine * 0.44;
                                blend_pm(cell, rr.min(1.0), rg.min(1.0), rb.min(1.0), oa);
                            }
                            // Settings icon
                            if (px - slots[2].0).hypot(py - slots[2].1) < 20.0 {
                                let mut tmp = [0.0; 4];
                                draw_gear_icon(&mut tmp, px, py, slots[2].0, slots[2].1, slate);
                                blend_pm(cell, tmp[2], tmp[1], tmp[0], tmp[3] * ia);
                            }
                            // Future mode (+) slot
                            if (px - slots[3].0).hypot(py - slots[3].1) < 16.0 {
                                let mut tmp = [0.0; 4];
                                draw_plus_icon(&mut tmp, px, py, slots[3].0, slots[3].1, teal);
                                blend_pm(cell, tmp[2], tmp[1], tmp[0], tmp[3] * ia);
                            }
                        }
                    }
                    OverlayMode::Recording => {
                        let vert = style == HandleStyle::Bump && is_vertical_edge(edge);
                        // Midpoint-symmetric pulsing live dot + obsidian Stop + Cancel X
                        let (dot_x, dot_y, stop_cx, stop_cy, xcx, xcy) = if vert {
                            (cx, 32.0, cx, (h - 76) as f32, cx, (h - 34) as f32)
                        } else {
                            (32.0, cy, (w - 76) as f32, cy, (w - 34) as f32, cy)
                        };
                        let dd = (px - dot_x).hypot(py - dot_y);
                        let pr = 11.0 + rms * 5.0 + (phase * 5.0).sin() * 1.4;
                        if dd < pr + 3.0 {
                            let ha =
                                (1.0 - (dd - 7.0).max(0.0) / (pr - 4.0).max(1.0)).clamp(0.0, 1.0);
                            blend_pm(cell, coral.0, coral.1, coral.2, ha * 0.30);
                        }
                        if dd < 8.5 {
                            blend_pm(
                                cell,
                                coral.0,
                                coral.1,
                                coral.2,
                                (1.0 - (dd - 7.2).max(0.0)).clamp(0.0, 1.0),
                            );
                        }

                        // Compact obsidian-pine Stop square
                        let sbg = sd_rounded_rect(px, py, stop_cx, stop_cy, 18.0, 18.0, 7.0);
                        if sbg < 1.0 {
                            blend_pm(cell, pine.0, pine.1, pine.2, (1.0 - sbg).clamp(0.0, 1.0));
                        }
                        let ssq = sd_rounded_rect(px, py, stop_cx, stop_cy, 6.0, 6.0, 2.0);
                        if ssq < 1.0 {
                            blend_pm(cell, 1.0, 1.0, 1.0, (1.0 - ssq).clamp(0.0, 1.0));
                        }

                        // Cancel X
                        if (px - xcx).abs() <= 10.0 && (py - xcy).abs() <= 10.0 {
                            let s1 =
                                point_to_seg(px, py, xcx - 7.0, xcy - 7.0, xcx + 7.0, xcy + 7.0);
                            let s2 =
                                point_to_seg(px, py, xcx - 7.0, xcy + 7.0, xcx + 7.0, xcy - 7.0);
                            let xa = (1.0 - s1.min(s2) / 2.2).clamp(0.0, 1.0);
                            blend_pm(cell, slate.0, slate.1, slate.2, xa * 0.88);
                        }
                    }
                    OverlayMode::Refining => {
                        let dist = (px - cx).hypot(py - cy);
                        blend_pm(
                            cell,
                            teal.0,
                            teal.1,
                            teal.2,
                            (4.0 + (phase * 7.0).sin() - dist).clamp(0.0, 1.0),
                        );
                        let ring = (1.0 - (dist - 19.0).abs() / 3.0).clamp(0.0, 1.0);
                        if ring > 0.001 {
                            let a1 = ((py - cy).atan2(px - cx) - phase * 5.2)
                                .rem_euclid(std::f32::consts::TAU);
                            let arc1 = smoothstep(0.0, 0.4, a1) * (1.0 - smoothstep(2.2, 2.8, a1));
                            let arc2 = smoothstep(3.2, 3.6, a1) * (1.0 - smoothstep(4.6, 5.1, a1));
                            blend_pm(cell, teal.0, teal.1, teal.2, ring * arc1);
                            blend_pm(cell, coral.0, coral.1, coral.2, ring * arc2 * 0.9);
                        }
                    }
                    OverlayMode::Done => {
                        let s1 = point_to_seg(px, py, cx - 11.0, cy, cx - 3.0, cy + 8.5);
                        let s2 = point_to_seg(px, py, cx - 3.0, cy + 8.5, cx + 12.0, cy - 8.5);
                        let ca = (1.0 - s1.min(s2) / 2.8).clamp(0.0, 1.0);
                        let ink = (cx - 13.0 + 28.0 * reveal - px).clamp(0.0, 1.0);
                        blend_pm(cell, accent.0, accent.1, accent.2, ca * ink);
                    }
                    OverlayMode::Error => {
                        let s1 = point_to_seg(px, py, cx - 8.5, cy - 8.5, cx + 8.5, cy + 8.5);
                        let s2 = point_to_seg(px, py, cx - 8.5, cy + 8.5, cx + 8.5, cy - 8.5);
                        let ea = (1.0 - s1.min(s2) / 2.8).clamp(0.0, 1.0);
                        blend_pm(cell, coral.0, coral.1, coral.2, ea * reveal);
                    }
                    OverlayMode::Idle => {}
                }
            }
        }

        // Pass 2: Blit crisp bilinear Voice-to-Nib glyph
        if mode == OverlayMode::Idle {
            match style {
                HandleStyle::Capsule => blit_glyph_ss(&mut ss_buf, w, h, cx, cy, 48.0),
                HandleStyle::Bump if hover_t >= 0.48 => {
                    let vert = is_vertical_edge(edge);
                    let (gx, gy) = if vert {
                        (cx, h as f32 * 0.43)
                    } else {
                        (w as f32 * 0.44, cy)
                    };
                    blit_glyph_ss(&mut ss_buf, w, h, gx, gy, 32.0);
                }
                _ => {}
            }
        }

        // Pass 3: Orientation-aware 3-harmonic midpoint-centered flowing soundwave
        if mode == OverlayMode::Recording {
            let vert = style == HandleStyle::Bump && is_vertical_edge(edge);
            let max_amp = 21.0f32;
            let s_start = 58.0f32;
            let s_end = if vert {
                (h - 112) as f32
            } else {
                (w - 112) as f32
            };
            let span = (s_end - s_start).max(1.0);

            for is in (s_start as i32)..=(s_end as i32) {
                let t = ((is as f32 - s_start) / span).clamp(0.0, 1.0);
                let pos = t * (WAVEFORM_BARS - 1) as f32;
                let i0 = pos.floor() as usize;
                let i1 = (i0 + 1).min(WAVEFORM_BARS - 1);
                let frac = pos - i0 as f32;
                let level = waveform[i0] * (1.0 - frac) + waveform[i1] * frac;
                let amp = (0.32 + level * 0.55 + rms * 0.65).min(1.0);
                let env = (t * std::f32::consts::PI).sin().powf(0.55);
                let mid = if vert { cx } else { cy };
                let o1 = mid + (phase * 6.0 - t * 12.0).sin() * amp * max_amp * env;
                let o2 = mid - (phase * 4.5 + t * 10.0).cos() * amp * (max_amp * 0.68) * env;
                let o3 = mid + (phase * 7.5 - t * 16.0).sin() * amp * (max_amp * 0.42) * env;
                let r1 = teal.0 * (1.0 - t) + aqua.0 * t;
                let g1 = teal.1 * (1.0 - t) + aqua.1 * t;
                let b1 = teal.2 * (1.0 - t) + aqua.2 * t;

                for ip in (mid as i32 - 26)..=(mid as i32 + 26) {
                    let (ix, iy) = if vert { (ip, is) } else { (is, ip) };
                    if ix >= 0 && ix < w && iy >= 0 && iy < h {
                        let idx = (iy * w + ix) as usize;
                        let p = ip as f32 + 0.5;
                        // Soft wide luminous ribbon glow behind primary wave
                        let dg = (p - o1).abs();
                        if dg < 7.5 {
                            blend_pm(
                                &mut ss_buf[idx],
                                r1,
                                g1,
                                b1,
                                (1.0 - dg / 7.5).powi(2) * 0.22,
                            );
                        }
                        let d3 = (p - o3).abs();
                        if d3 < 2.2 {
                            blend_pm(
                                &mut ss_buf[idx],
                                aqua.0,
                                aqua.1,
                                aqua.2,
                                (1.0 - d3 / 2.2) * 0.36,
                            );
                        }
                        let d2 = (p - o2).abs();
                        if d2 < 2.4 {
                            blend_pm(
                                &mut ss_buf[idx],
                                teal.0,
                                teal.1,
                                teal.2,
                                (1.0 - d2 / 2.4) * 0.50,
                            );
                        }
                        let d1 = (p - o1).abs();
                        if d1 < 3.0 {
                            blend_pm(&mut ss_buf[idx], r1, g1, b1, (1.0 - d1 / 3.0) * 0.98);
                        }
                    }
                }
            }
        }

        downsample(&ss_buf, out_w, out_h)
    }

    fn downsample(ss_buf: &[[f32; 4]], out_w: i32, out_h: i32) -> (i32, i32, Vec<u8>) {
        let w = out_w * SS;
        // 2x2 box downsample into premultiplied BGRA bytes
        let mut pixels = vec![0u8; (out_w * out_h * 4) as usize];
        for oy in 0..out_h {
            for ox_i in 0..out_w {
                let mut acc = [0.0f32; 4];
                for dy in 0..SS {
                    for dx in 0..SS {
                        let sidx = (((oy * SS + dy) * w) + (ox_i * SS + dx)) as usize;
                        acc[0] += ss_buf[sidx][0];
                        acc[1] += ss_buf[sidx][1];
                        acc[2] += ss_buf[sidx][2];
                        acc[3] += ss_buf[sidx][3];
                    }
                }
                let inv = 0.25 * 255.0;
                let didx = ((oy * out_w + ox_i) * 4) as usize;
                pixels[didx] = (acc[0] * inv).clamp(0.0, 255.0) as u8;
                pixels[didx + 1] = (acc[1] * inv).clamp(0.0, 255.0) as u8;
                pixels[didx + 2] = (acc[2] * inv).clamp(0.0, 255.0) as u8;
                pixels[didx + 3] = (acc[3] * inv).clamp(0.0, 255.0) as u8;
            }
        }

        (out_w, out_h, pixels)
    }

    unsafe fn anchored_pos(ctx: &OverlayCtx, w: i32, h: i32) -> (i32, i32) {
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        // Box Capsule floats freely; Edge Bump ALWAYS stays dead-centered around its docked midpoint
        if ctx.style == HandleStyle::Capsule {
            let x = ctx.cur_x.clamp(8, (sw - w - 8).max(8));
            let y = ctx.cur_y.clamp(8, (sh - h - 8).max(8));
            return (x, y);
        }
        match ctx.edge {
            HandleEdge::Top => {
                let margin = if super::PET_SIZE.load(Ordering::Relaxed) > 0 {
                    120
                } else {
                    12 + w / 2
                };
                (
                    ctx.anchor_x.clamp(margin, (sw - margin).max(margin)) - w / 2,
                    0,
                )
            }
            HandleEdge::Bottom => (
                (ctx.anchor_x - w / 2).clamp(12, (sw - w - 12).max(12)),
                (sh - h).max(0),
            ),
            HandleEdge::Left => (0, (ctx.anchor_y - h / 2).clamp(12, (sh - h - 12).max(12))),
            HandleEdge::Right => (
                (sw - w).max(0),
                (ctx.anchor_y - h / 2).clamp(12, (sh - h - 12).max(12)),
            ),
        }
    }

    unsafe fn paint_hwnd(hwnd: HWND, ctx: &mut OverlayCtx) {
        let mode = decode_mode(OVERLAY_MODE.load(Ordering::SeqCst));
        let t = ctx.started.elapsed().as_secs_f32();
        if mode == OverlayMode::Idle && ctx.hover_t == 0. {
            ctx.dock = None;
        } else if mode == OverlayMode::Idle || ctx.dock.is_none() {
            ctx.dock = Dock::current(ctx.style, ctx.edge);
        }
        let rms = ctx.meter.current_rms();
        let (w, h, pixels) = if let Some(dock) = ctx.dock {
            dock.render(mode, t, rms, ctx.hover_t.min(1.))
        } else {
            render_frame(
                mode,
                ctx.style,
                ctx.edge,
                ctx.hover_t,
                t,
                rms,
                &ctx.meter.snapshot_waveform(),
            )
        };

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
        let hbmp =
            match CreateDIBSection(Some(hdc_mem), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) {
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

        let (px, py) = if ctx.dragging && ctx.drag_moved {
            (ctx.cur_x, ctx.cur_y)
        } else {
            anchored_pos(ctx, w, h)
        };
        ctx.last_w = w;
        ctx.last_h = h;
        if !ctx.dragging && (mode != OverlayMode::Idle || ctx.style == HandleStyle::Capsule) {
            // Keep floating pos in sync without clobbering docked anchor
            ctx.cur_x = px;
            ctx.cur_y = py;
        }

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

    unsafe fn dashboard_focused() -> bool {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        pid == std::process::id()
    }

    unsafe fn should_hide_for_fullscreen() -> bool {
        if let Ok(state) = SHQueryUserNotificationState() {
            return state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE;
        }
        false
    }

    unsafe fn apply_effective_visibility(hwnd: HWND, ctx: &mut OverlayCtx) {
        let user_visible = OVERLAY_VISIBLE.load(Ordering::SeqCst);
        let mode = decode_mode(OVERLAY_MODE.load(Ordering::SeqCst));
        let show = user_visible && (!ctx.hidden_by_fs || mode != OverlayMode::Idle);
        let _ = ShowWindow(hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
        if show {
            paint_hwnd(hwnd, ctx);
        }
    }

    unsafe fn ensure_anim_timer(hwnd: HWND, ctx: &OverlayCtx) {
        let mode = decode_mode(OVERLAY_MODE.load(Ordering::SeqCst));
        let target = if ctx.hovered && mode == OverlayMode::Idle && ctx.style == HandleStyle::Bump {
            1.0
        } else {
            0.0
        };
        let needs_anim = mode != OverlayMode::Idle
            || (ctx.hovered && ctx.dock.is_some())
            || ctx.started.elapsed().as_millis() < 450
            || (ctx.hover_t - target).abs() > 0.004
            || ctx.hover_vel.abs() > 0.01;
        if needs_anim {
            let interval = if ctx.dock.is_some() && (ctx.hover_t == 1. || mode != OverlayMode::Idle)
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
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let d_top = cy.max(0);
        let d_bot = (sh - cy).max(0);
        let d_lft = cx.max(0);
        let d_rgt = (sw - cx).max(0);
        let min_d = d_top.min(d_bot).min(d_lft).min(d_rgt);
        if min_d == d_top {
            (HandleEdge::Top, cx.clamp(48, (sw - 48).max(48)), 0)
        } else if min_d == d_bot {
            (
                HandleEdge::Bottom,
                cx.clamp(48, (sw - 48).max(48)),
                sh - BUMP_THICK,
            )
        } else if min_d == d_lft {
            (HandleEdge::Left, 0, cy.clamp(48, (sh - 48).max(48)))
        } else {
            (
                HandleEdge::Right,
                sw - BUMP_THICK,
                cy.clamp(48, (sh - 48).max(48)),
            )
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let ctx_ptr = CTX_PTR;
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
                        ctx.flash_until = None;
                        ctx.hovered = false;
                        ctx.hover_t = 0.0;
                        ctx.hover_vel = 0.0;
                    }
                    OverlayMode::Done => {
                        ctx.flash_until =
                            Some(Instant::now() + std::time::Duration::from_millis(950));
                    }
                    OverlayMode::Error => {
                        ctx.flash_until =
                            Some(Instant::now() + std::time::Duration::from_millis(1600));
                    }
                    OverlayMode::Idle => {
                        ctx.flash_until = None;
                    }
                }
                apply_effective_visibility(hwnd, ctx);
                ensure_anim_timer(hwnd, ctx);
                LRESULT(0)
            }
            WM_SET_VISIBLE => {
                ctx.hovered = false;
                ctx.hover_t = 0.;
                ctx.hover_vel = 0.;
                apply_effective_visibility(hwnd, ctx);
                ensure_anim_timer(hwnd, ctx);
                LRESULT(0)
            }
            WM_SET_CONFIG => {
                ctx.style = decode_style(OVERLAY_STYLE.load(Ordering::SeqCst));
                ctx.edge = decode_edge(OVERLAY_EDGE.load(Ordering::SeqCst));
                ctx.auto_hide_fs = OVERLAY_AUTOHIDE_FS.load(Ordering::SeqCst);
                ctx.hovered = false;
                ctx.hover_t = 0.0;
                ctx.hover_vel = 0.0;

                if ctx.auto_hide_fs {
                    let _ = SetTimer(Some(hwnd), TIMER_FULLSCREEN, 1500, None);
                } else {
                    let _ = KillTimer(Some(hwnd), TIMER_FULLSCREEN);
                    ctx.hidden_by_fs = false;
                }
                let sw = GetSystemMetrics(SM_CXSCREEN);
                let sh = GetSystemMetrics(SM_CYSCREEN);
                if ctx.style == HandleStyle::Bump {
                    if ctx.edge == HandleEdge::Top || ctx.edge == HandleEdge::Bottom {
                        ctx.anchor_x = sw / 2;
                    } else {
                        ctx.anchor_y = sh / 2;
                    }
                } else {
                    ctx.cur_x = (sw - CAPSULE_SIZE - 28).max(8);
                    ctx.cur_y = (sh - CAPSULE_SIZE - 84).max(8);
                }
                apply_effective_visibility(hwnd, ctx);
                ensure_anim_timer(hwnd, ctx);
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == TIMER_FULLSCREEN {
                    if ctx.auto_hide_fs && !ctx.dragging {
                        let fs = !dashboard_focused() && should_hide_for_fullscreen();
                        if fs != ctx.hidden_by_fs {
                            ctx.hidden_by_fs = fs;
                            apply_effective_visibility(hwnd, ctx);
                        }
                    }
                    return LRESULT(0);
                }
                if wparam.0 == TIMER_ANIM {
                    let mode = decode_mode(OVERLAY_MODE.load(Ordering::SeqCst));
                    if ctx.hovered && !ctx.dragging && mode == OverlayMode::Idle {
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
                    if let Some(until) = ctx.flash_until {
                        if Instant::now() >= until {
                            ctx.flash_until = None;
                            ctx.started = Instant::now();
                            OVERLAY_MODE.store(encode_mode(OverlayMode::Idle), Ordering::SeqCst);
                            apply_effective_visibility(hwnd, ctx);
                        }
                    }

                    // Keep the idle pet through navigation. Repaint only around blinks and changes.
                    if mode == OverlayMode::Idle
                        && ctx.hovered
                        && ctx.hover_t == 1.
                        && ctx.hover_vel == 0.
                        && ctx.dock.is_some()
                        && ctx.dock == Dock::current(ctx.style, ctx.edge)
                        && (ctx.started.elapsed().as_secs_f32() % 3.1 - 1.5).abs() > 0.20
                    {
                        return LRESULT(0);
                    }
                    // Smooth elastic jelly spring for Edge Bump hover expansion
                    let target = if ctx.hovered
                        && mode == OverlayMode::Idle
                        && ctx.style == HandleStyle::Bump
                    {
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
                    && !ctx.hovered
                    && ctx.style == HandleStyle::Bump
                    && decode_mode(OVERLAY_MODE.load(Ordering::SeqCst)) == OverlayMode::Idle
                {
                    ctx.hovered = true;
                    ensure_anim_timer(hwnd, ctx);
                }

                if ctx.dragging
                    && (ctx.dock.is_none()
                        || (ctx.drag_start_cursor.1 < 12
                            && decode_mode(OVERLAY_MODE.load(Ordering::SeqCst))
                                == OverlayMode::Idle))
                {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let dx = pt.x - ctx.drag_start_cursor.0;
                    let dy = pt.y - ctx.drag_start_cursor.1;
                    if dx.abs() > 4 || dy.abs() > 4 {
                        ctx.drag_moved = true;
                    }
                    if ctx.drag_moved {
                        let sw = GetSystemMetrics(SM_CXSCREEN);
                        let sh = GetSystemMetrics(SM_CYSCREEN);
                        ctx.cur_x = (ctx.drag_start_win.0 + dx).clamp(0, (sw - ctx.last_w).max(0));
                        ctx.cur_y = (ctx.drag_start_win.1 + dy).clamp(0, (sh - ctx.last_h).max(0));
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
                        if let Some(dock) = ctx.dock {
                            if mode == OverlayMode::Idle && local_y < 12 && dashboard_focused() {
                                ctx.hovered = false;
                                ensure_anim_timer(hwnd, ctx);
                            } else if let Some(action) = dock.action(mode, local_x, local_y) {
                                (ctx.callback)(action);
                            }
                            return LRESULT(0);
                        }
                        match mode {
                            OverlayMode::Recording => {
                                let vert =
                                    ctx.style == HandleStyle::Bump && is_vertical_edge(ctx.edge);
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
                                    (ctx.callback)(OverlayAction::Navigate("insights"));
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
                (ctx.callback)(OverlayAction::Navigate("studio"));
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

                let sw = GetSystemMetrics(SM_CXSCREEN);
                let sh = GetSystemMetrics(SM_CYSCREEN);
                let (init_w, init_h) = target_dimensions(OverlayMode::Idle, style, edge, 0.0);
                let anchor_x = initial_pos.0.map(|x| x + init_w / 2).unwrap_or(sw / 2);
                let anchor_y = initial_pos.1.map(|y| y + init_h / 2).unwrap_or(sh / 2);
                let start_x = initial_pos
                    .0
                    .unwrap_or(sw - CAPSULE_SIZE - 28)
                    .clamp(8, (sw - init_w - 8).max(8));
                let start_y = initial_pos
                    .1
                    .unwrap_or(sh - CAPSULE_SIZE - 84)
                    .clamp(8, (sh - init_h - 8).max(8));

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
                });
                let raw_ctx = Box::into_raw(ctx);
                CTX_PTR = raw_ctx;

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
                        CTX_PTR = ptr::null_mut();
                        let _ = Box::from_raw(raw_ctx);
                        return;
                    }
                };

                OVERLAY_HWND.store(hwnd.0 as usize, Ordering::SeqCst);
                if auto_hide_fs {
                    let _ = SetTimer(Some(hwnd), TIMER_FULLSCREEN, 1500, None);
                }
                paint_hwnd(hwnd, &mut *raw_ctx);
                ensure_anim_timer(hwnd, &*raw_ctx);
                let _ = ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                OVERLAY_HWND.store(0, Ordering::SeqCst);
                let _ = DestroyWindow(hwnd);
                CTX_PTR = ptr::null_mut();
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
}

#[cfg(not(windows))]
mod platform {
    use super::{OverlayAction, OverlayMode};
    use crate::audio::AudioMeter;
    use crate::settings::{HandleEdge, HandleStyle};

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
