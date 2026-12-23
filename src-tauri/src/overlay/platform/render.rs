//! Supersampled SDF rendering for the adaptive minimal Edge Bar and Floating Button.

use super::super::OverlayMode;
use super::palette::{aura_for, AuraPalette};
use crate::audio::WAVEFORM_BARS;
use crate::settings::{HandleEdge, HandleStyle};

// Sleek minimal profile for the collapsed edge bar (4x supersampled for razor-sharp edges).
pub(super) const BUMP_LEN: i32 = 104;
pub(super) const BUMP_THICK: i32 = 10;
const EXPAND_LEN: i32 = 184;
const EXPAND_THICK: i32 = 38;
pub(super) const CAPSULE_SIZE: i32 = 48;
const LISTEN_LEN: i32 = 188;
const LISTEN_THICK: i32 = 38;
const REFINE_W: i32 = 96;
const REFINE_H: i32 = 34;
const FLASH_W: i32 = 76;
const FLASH_H: i32 = 34;

pub(super) const SS: i32 = 2;
const BUMP_SS: i32 = 4;
const GLYPH_SS: usize = 72;
const GLYPH_RGBA: &[u8] = include_bytes!("../../orb_glyph_72.bin");

pub(super) fn sd_rounded_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let cr = r.min(hw).min(hh).max(0.0);
    let dx = (px - cx).abs() - hw + cr;
    let dy = (py - cy).abs() - hh + cr;
    (dx.max(0.0).hypot(dy.max(0.0))) + dx.max(dy).min(0.0) - cr
}

pub(super) fn point_to_seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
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
pub(super) fn blend_pm(dst: &mut [f32; 4], sr: f32, sg: f32, sb: f32, sa: f32) {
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

pub(super) fn mix_rgb(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    let t = t.clamp(0.0, 1.0);
    (
        a.0 + (b.0 - a.0) * t,
        a.1 + (b.1 - a.1) * t,
        a.2 + (b.2 - a.2) * t,
    )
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

pub(super) fn blit_glyph_ss(
    buf: &mut [[f32; 4]],
    buf_w: i32,
    buf_h: i32,
    cx: f32,
    cy: f32,
    size: f32,
) {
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
pub(super) struct ShellSpec {
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) hw: f32,
    pub(super) hh: f32,
    pub(super) rad: f32,
    pub(super) aura: AuraPalette,
    pub(super) ss: f32,
}

/// Minimal precision-machined shell adapting to dark/light backgrounds with zero clouded haze.
pub(super) fn draw_minimal_shell(cell: &mut [f32; 4], px: f32, py: f32, s: ShellSpec) {
    let d_sh = sd_rounded_rect(px, py - 0.9 * s.ss, s.cx, s.cy, s.hw, s.hh, s.rad);
    if d_sh > -0.5 * s.ss && d_sh < 2.2 * s.ss {
        let sh = (1.0 - (d_sh + 0.5 * s.ss) / (2.7 * s.ss))
            .clamp(0.0, 1.0)
            .powi(2)
            * s.aura.shadow.3;
        blend_pm(cell, s.aura.shadow.0, s.aura.shadow.1, s.aura.shadow.2, sh);
    }

    let d = sd_rounded_rect(px, py, s.cx, s.cy, s.hw, s.hh, s.rad);
    let body_a = (1.0 - d / (0.65 * s.ss)).clamp(0.0, 1.0);
    if body_a > 0.001 {
        let vy = ((py - (s.cy - s.hh)) / (s.hh * 2.0).max(1.0)).clamp(0.0, 1.0);
        blend_pm(
            cell,
            s.aura.body.0,
            s.aura.body.1,
            s.aura.body.2,
            body_a * s.aura.body.3,
        );
        // Recessed lower edge and a narrow catchlight on the upper bevel.
        let lower = (1. - ((d / s.ss + 1.1) / 1.7).abs()).max(0.) * vy;
        blend_pm(
            cell,
            s.aura.shadow.0,
            s.aura.shadow.1,
            s.aura.shadow.2,
            lower * 0.27,
        );
        let glint = (1. - (d / s.ss + 1.6).abs()).max(0.) * (1. - vy);
        blend_pm(cell, 1., 1., 1., glint * s.aura.sheen_alpha);
        if vy < 0.34 && d < -0.5 * s.ss {
            let sheen = (1.0 - vy / 0.34).powi(2) * s.aura.sheen_alpha;
            blend_pm(cell, 1.0, 1.0, 1.0, sheen * body_a);
        }
    }

    // Precision hairline: pet rim-tint on the lit top edge, saturated border below.
    let rim_w = 0.72 * s.ss;
    let rim = (1.0 - (d + 0.35 * s.ss).abs() / rim_w).clamp(0.0, 1.0);
    if rim > 0.001 {
        let vy = ((py - (s.cy - s.hh)) / (s.hh * 2.0).max(1.0)).clamp(0.0, 1.0);
        let b = (s.aura.border.0, s.aura.border.1, s.aura.border.2);
        let c = mix_rgb(s.aura.rim_tint, b, vy);
        blend_pm(
            cell,
            c.0,
            c.1,
            c.2,
            rim * s.aura.border.3 * (0.85 - 0.2 * vy),
        );
    }
}

/// Renders the ultra-crisp 4x-supersampled collapsed Edge Bar inspired by the active pet aura.
fn render_edge_bar(
    edge: HandleEdge,
    phase: f32,
    aura: AuraPalette,
    dark_bg: bool,
) -> (i32, i32, Vec<u8>) {
    let vert = is_vertical_edge(edge);
    let (out_w, out_h) = if vert {
        (BUMP_THICK, BUMP_LEN)
    } else {
        (BUMP_LEN, BUMP_THICK)
    };
    let w = out_w * BUMP_SS;
    let h = out_h * BUMP_SS;
    let ss = BUMP_SS as f32;
    let mut ss_buf = vec![[0.0f32; 4]; (w * h) as usize];

    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let hw = (cx - 1.1 * ss).max(1.0);
    let hh = (cy - 1.1 * ss).max(1.0);
    let rad = hw.min(hh);
    let reveal = smoothstep(0.0, 0.30, phase);
    let sweep = (phase * 0.75).rem_euclid(1.8) - 0.4;
    let sweep_strength = if phase < 0.48 {
        if dark_bg {
            0.56
        } else {
            0.32
        }
    } else {
        0.0
    };

    // Slight pet-aura glint inside the outer rim for unmistakable identity.
    let bar_aura = AuraPalette {
        border: {
            let tinted = mix_rgb(
                (aura.border.0, aura.border.1, aura.border.2),
                aura.rim_tint,
                0.32,
            );
            (tinted.0, tinted.1, tinted.2, aura.border.3)
        },
        ..aura
    };

    let bar_shell = ShellSpec {
        cx,
        cy,
        hw,
        hh,
        rad,
        aura: bar_aura,
        ss,
    };

    for y in 0..h {
        let py = y as f32 + 0.5;
        for x in 0..w {
            let px = x as f32 + 0.5;
            let cell = &mut ss_buf[(y * w + x) as usize];
            draw_minimal_shell(cell, px, py, bar_shell);

            let (along, perp, half_len, half_thk) = if vert {
                (py - cy, px - cx, hh, hw)
            } else {
                (px - cx, py - cy, hw, hh)
            };

            // Inner recessed optical channel for crisp depth without haziness
            let ch_hw = (half_len - 1.8 * ss).max(1.0);
            let ch_hh = (half_thk - 1.8 * ss).max(1.0);
            let cd = sd_rounded_rect(along, perp, 0.0, 0.0, ch_hw, ch_hh, ch_hh);
            if cd < 0.6 * ss {
                let ca = (1.0 - cd / (0.6 * ss)).clamp(0.0, 1.0);
                if dark_bg {
                    blend_pm(cell, 0.01, 0.02, 0.03, ca * 0.52);
                } else {
                    blend_pm(cell, 0.06, 0.14, 0.16, ca * 0.08);
                }
            }

            // Crisp luminous pet-inspired jewel filament
            let fil_len = half_len * (0.42 + 0.14 * reveal);
            let fil_thk = (1.45 * ss).min(ch_hh * 0.78);
            let fd = sd_rounded_rect(along, perp, 0.0, 0.0, fil_len, fil_thk, fil_thk);
            if fd < 1.2 * ss {
                let t = ((along / (fil_len * 2.0)) + 0.5).clamp(0.0, 1.0);
                let fc = mix_rgb(aura.primary, aura.secondary, t);
                // Tight crisp aura edge (not cloudy)
                if fd > 0.0 && dark_bg {
                    let glow = (1.0 - fd / (1.2 * ss)).clamp(0.0, 1.0).powi(2) * 0.28;
                    blend_pm(cell, fc.0, fc.1, fc.2, glow);
                }
                let fa = (1.0 - fd / (0.45 * ss)).clamp(0.0, 1.0);
                if fa > 0.001 {
                    blend_pm(cell, fc.0, fc.1, fc.2, fa);
                    let shine = (1.0 - smoothstep(0.0, 0.16, (t - sweep).abs())) * sweep_strength;
                    let top_edge = (1.0 - ((perp + fil_thk * 0.45).abs() / (0.58 * ss)))
                        .clamp(0.0, 1.0)
                        * if dark_bg { 0.30 } else { 0.22 };
                    blend_pm(cell, 1.0, 1.0, 1.0, fa * (shine + top_edge).min(0.75));
                }
            }

            // Flanking precision acoustic micro-beads (round SDF, distinct Decibeat signature)
            for s in [-1.0f32, 1.0] {
                let tx = s * (fil_len + 4.4 * ss);
                let td = (along - tx).hypot(perp) - 1.02 * ss;
                if td < 0.5 * ss {
                    let ta = (1.0 - td / (0.5 * ss)).clamp(0.0, 1.0);
                    let tc = if s < 0.0 {
                        aura.primary
                    } else {
                        aura.secondary
                    };
                    blend_pm(cell, tc.0, tc.1, tc.2, ta * 0.88);
                }
            }
        }
    }

    downsample_n(&ss_buf, out_w, out_h, BUMP_SS)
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
        blend_pm(cell, c.0, c.1, c.2, (1.0 - dm / 2.2) * 0.85);
    }
}

pub(super) fn is_vertical_edge(edge: HandleEdge) -> bool {
    matches!(edge, HandleEdge::Left | HandleEdge::Right)
}

pub(super) fn target_dimensions(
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

#[allow(clippy::too_many_arguments)]
pub(super) fn render_frame(
    mode: OverlayMode,
    style: HandleStyle,
    edge: HandleEdge,
    hover_t: f32,
    phase: f32,
    rms: f32,
    waveform: &[f32; WAVEFORM_BARS],
    pet_id: Option<usize>,
    dark_bg: bool,
) -> (i32, i32, Vec<u8>) {
    let aura = aura_for(pet_id, dark_bg);

    if mode == OverlayMode::Idle && style == HandleStyle::Bump && hover_t < 0.08 {
        return render_edge_bar(edge, phase, aura, dark_bg);
    }

    let (out_w, out_h) = target_dimensions(mode, style, edge, hover_t);
    let w = out_w * SS;
    let h = out_h * SS;
    let mut ss_buf = vec![[0.0f32; 4]; (w * h) as usize];

    let pine = (0.06f32, 0.13f32, 0.13f32);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let hw = (cx - 3.5).max(2.0);
    let hh = (cy - 3.5).max(2.0);
    let rad = match (mode, style) {
        (OverlayMode::Idle, HandleStyle::Capsule) => 30.0,
        _ => hw.min(hh),
    };

    let shell_aura = match mode {
        OverlayMode::Done | OverlayMode::Error => AuraPalette {
            border: (aura.primary.0, aura.primary.1, aura.primary.2, 0.85),
            ..aura
        },
        _ => aura,
    };

    let reveal = smoothstep(0.0, 0.30, phase);
    let show_pet_on_capsule =
        mode == OverlayMode::Idle && style == HandleStyle::Capsule && pet_id.is_some();

    let frame_shell = ShellSpec {
        cx,
        cy,
        hw,
        hh,
        rad,
        aura: shell_aura,
        ss: SS as f32,
    };

    for y in 0..h {
        let py = y as f32 + 0.5;
        for x in 0..w {
            let px = x as f32 + 0.5;
            let cell = &mut ss_buf[(y * w + x) as usize];
            draw_minimal_shell(cell, px, py, frame_shell);

            match mode {
                OverlayMode::Idle if style == HandleStyle::Capsule => {
                    // Subtle pet-aura corner rim accent around the Floating Button.
                    let d = sd_rounded_rect(px, py, cx, cy, hw - 1.5, hh - 1.5, rad - 1.0);
                    let ring = (1.0 - d.abs() / 2.0).clamp(0.0, 1.0);
                    if ring > 0.001 && pet_id.is_some() {
                        let t = ((px / w as f32) * 0.7 + (py / h as f32) * 0.3).clamp(0.0, 1.0);
                        let c = mix_rgb(aura.primary, aura.secondary, t);
                        blend_pm(cell, c.0, c.1, c.2, ring * 0.62);
                    }
                }
                OverlayMode::Idle if style == HandleStyle::Bump => {
                    let vert = is_vertical_edge(edge);
                    if hover_t < 0.38 {
                        let core_hw = if vert {
                            2.5
                        } else {
                            hw * (0.28 + 0.22 * reveal)
                        };
                        let core_hh = if vert {
                            hh * (0.28 + 0.22 * reveal)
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
                            let c = mix_rgb(aura.primary, aura.secondary, mix);
                            blend_pm(cell, c.0, c.1, c.2, ca);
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
                        if (px - slots[0].0).hypot(py - slots[0].1) < 20.0 {
                            let mut tmp = [0.0; 4];
                            draw_home_icon(&mut tmp, px, py, slots[0].0, slots[0].1, aura.ink);
                            blend_pm(cell, tmp[2], tmp[1], tmp[0], tmp[3] * ia);
                        }
                        let od = (px - slots[1].0).hypot(py - slots[1].1);
                        if od < 26.0 {
                            let oa = (1.0 - (od - 23.0).max(0.0) / 3.0).clamp(0.0, 1.0) * ia;
                            let shine = (1.0
                                - ((px - slots[1].0 + 7.0).hypot(py - slots[1].1 + 8.0)) / 24.0)
                                .clamp(0.0, 1.0);
                            let oc = mix_rgb(aura.primary, aura.secondary, shine * 0.65);
                            blend_pm(cell, oc.0, oc.1, oc.2, oa);
                        }
                        if (px - slots[2].0).hypot(py - slots[2].1) < 20.0 {
                            let mut tmp = [0.0; 4];
                            draw_gear_icon(&mut tmp, px, py, slots[2].0, slots[2].1, aura.ink);
                            blend_pm(cell, tmp[2], tmp[1], tmp[0], tmp[3] * ia);
                        }
                        if (px - slots[3].0).hypot(py - slots[3].1) < 16.0 {
                            let mut tmp = [0.0; 4];
                            draw_plus_icon(&mut tmp, px, py, slots[3].0, slots[3].1, aura.primary);
                            blend_pm(cell, tmp[2], tmp[1], tmp[0], tmp[3] * ia);
                        }
                    }
                }
                OverlayMode::Recording => {
                    let vert = style == HandleStyle::Bump && is_vertical_edge(edge);
                    let (dot_x, dot_y, stop_cx, stop_cy, xcx, xcy) = if vert {
                        (cx, 32.0, cx, (h - 76) as f32, cx, (h - 34) as f32)
                    } else {
                        (32.0, cy, (w - 76) as f32, cy, (w - 34) as f32, cy)
                    };
                    let dd = (px - dot_x).hypot(py - dot_y);
                    let pr = 11.0 + rms * 5.0 + (phase * 5.0).sin() * 1.4;
                    if dd < pr + 3.0 {
                        let ha = (1.0 - (dd - 7.0).max(0.0) / (pr - 4.0).max(1.0)).clamp(0.0, 1.0);
                        blend_pm(
                            cell,
                            aura.secondary.0,
                            aura.secondary.1,
                            aura.secondary.2,
                            ha * 0.30,
                        );
                    }
                    if dd < 8.5 {
                        blend_pm(
                            cell,
                            aura.secondary.0,
                            aura.secondary.1,
                            aura.secondary.2,
                            (1.0 - (dd - 7.2).max(0.0)).clamp(0.0, 1.0),
                        );
                    }
                    let sbg = sd_rounded_rect(px, py, stop_cx, stop_cy, 18.0, 18.0, 7.0);
                    if sbg < 1.0 {
                        let stop_col = if dark_bg { aura.primary } else { pine };
                        let fg_sq = if dark_bg {
                            (0.04, 0.08, 0.10)
                        } else {
                            (1.0, 1.0, 1.0)
                        };
                        blend_pm(
                            cell,
                            stop_col.0,
                            stop_col.1,
                            stop_col.2,
                            (1.0 - sbg).clamp(0.0, 1.0),
                        );
                        let ssq = sd_rounded_rect(px, py, stop_cx, stop_cy, 6.0, 6.0, 2.0);
                        if ssq < 1.0 {
                            blend_pm(cell, fg_sq.0, fg_sq.1, fg_sq.2, (1.0 - ssq).clamp(0.0, 1.0));
                        }
                    }
                    if (px - xcx).abs() <= 10.0 && (py - xcy).abs() <= 10.0 {
                        let s1 = point_to_seg(px, py, xcx - 7.0, xcy - 7.0, xcx + 7.0, xcy + 7.0);
                        let s2 = point_to_seg(px, py, xcx - 7.0, xcy + 7.0, xcx + 7.0, xcy - 7.0);
                        let xa = (1.0 - s1.min(s2) / 2.2).clamp(0.0, 1.0);
                        blend_pm(cell, aura.ink.0, aura.ink.1, aura.ink.2, xa * 0.90);
                    }
                }
                OverlayMode::Refining => {
                    let dist = (px - cx).hypot(py - cy);
                    blend_pm(
                        cell,
                        aura.primary.0,
                        aura.primary.1,
                        aura.primary.2,
                        (4.0 + (phase * 7.0).sin() - dist).clamp(0.0, 1.0),
                    );
                    let ring = (1.0 - (dist - 19.0).abs() / 3.0).clamp(0.0, 1.0);
                    if ring > 0.001 {
                        let a1 = ((py - cy).atan2(px - cx) - phase * 5.2)
                            .rem_euclid(std::f32::consts::TAU);
                        let arc1 = smoothstep(0.0, 0.4, a1) * (1.0 - smoothstep(2.2, 2.8, a1));
                        let arc2 = smoothstep(3.2, 3.6, a1) * (1.0 - smoothstep(4.6, 5.1, a1));
                        blend_pm(
                            cell,
                            aura.primary.0,
                            aura.primary.1,
                            aura.primary.2,
                            ring * arc1,
                        );
                        blend_pm(
                            cell,
                            aura.secondary.0,
                            aura.secondary.1,
                            aura.secondary.2,
                            ring * arc2 * 0.9,
                        );
                    }
                }
                OverlayMode::Done => {
                    let s1 = point_to_seg(px, py, cx - 11.0, cy, cx - 3.0, cy + 8.5);
                    let s2 = point_to_seg(px, py, cx - 3.0, cy + 8.5, cx + 12.0, cy - 8.5);
                    let ca = (1.0 - s1.min(s2) / 2.8).clamp(0.0, 1.0);
                    let ink = (cx - 13.0 + 28.0 * reveal - px).clamp(0.0, 1.0);
                    blend_pm(
                        cell,
                        aura.primary.0,
                        aura.primary.1,
                        aura.primary.2,
                        ca * ink,
                    );
                }
                OverlayMode::Error => {
                    let s1 = point_to_seg(px, py, cx - 8.5, cy - 8.5, cx + 8.5, cy + 8.5);
                    let s2 = point_to_seg(px, py, cx - 8.5, cy + 8.5, cx + 8.5, cy - 8.5);
                    let ea = (1.0 - s1.min(s2) / 2.8).clamp(0.0, 1.0);
                    blend_pm(cell, aura.ink.0, aura.ink.1, aura.ink.2, ea * reveal);
                }
                OverlayMode::Idle => {}
            }
        }
    }

    if show_pet_on_capsule {
        if let Some(id) = pet_id {
            // Render the active 3D companion with clean breathing room for ears and crown.
            crate::companion::draw(
                &mut ss_buf,
                w as usize,
                [cx, cy + 3.5],
                30.0,
                id.min(4),
                phase,
                OverlayMode::Idle,
            );
        }
    } else if mode == OverlayMode::Idle {
        match style {
            HandleStyle::Capsule => blit_glyph_ss(&mut ss_buf, w, h, cx, cy, 56.0),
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
            let c1 = mix_rgb(aura.primary, aura.secondary, t);

            for ip in (mid as i32 - 26)..=(mid as i32 + 26) {
                let (ix, iy) = if vert { (ip, is) } else { (is, ip) };
                if ix >= 0 && ix < w && iy >= 0 && iy < h {
                    let idx = (iy * w + ix) as usize;
                    let p = ip as f32 + 0.5;
                    let dg = (p - o1).abs();
                    if dg < 6.5 {
                        blend_pm(
                            &mut ss_buf[idx],
                            c1.0,
                            c1.1,
                            c1.2,
                            (1.0 - dg / 6.5).powi(2) * 0.22,
                        );
                    }
                    let d3 = (p - o3).abs();
                    if d3 < 2.2 {
                        blend_pm(
                            &mut ss_buf[idx],
                            aura.secondary.0,
                            aura.secondary.1,
                            aura.secondary.2,
                            (1.0 - d3 / 2.2) * 0.36,
                        );
                    }
                    let d2 = (p - o2).abs();
                    if d2 < 2.4 {
                        blend_pm(
                            &mut ss_buf[idx],
                            aura.primary.0,
                            aura.primary.1,
                            aura.primary.2,
                            (1.0 - d2 / 2.4) * 0.50,
                        );
                    }
                    let d1 = (p - o1).abs();
                    if d1 < 3.0 {
                        blend_pm(&mut ss_buf[idx], c1.0, c1.1, c1.2, (1.0 - d1 / 3.0) * 0.98);
                    }
                }
            }
        }
    }

    downsample(&ss_buf, out_w, out_h)
}

pub(super) fn downsample(ss_buf: &[[f32; 4]], out_w: i32, out_h: i32) -> (i32, i32, Vec<u8>) {
    downsample_n(ss_buf, out_w, out_h, SS)
}

/// Renders the ultra-minimal 4x-supersampled HUD micro-pill + pet-aura bead for language switch toasts.
/// Returns premultiplied BGRA bytes `[b, g, r, a]` matching `out_w x out_h`.
pub(super) fn render_toast_backdrop(
    out_w: i32,
    out_h: i32,
    pet_id: Option<usize>,
    dark_bg: bool,
    fade: f32,
) -> (Vec<u8>, AuraPalette) {
    let aura = aura_for(pet_id, dark_bg);
    let factor = BUMP_SS;
    let w = out_w * factor;
    let h = out_h * factor;
    let ss = factor as f32;
    let mut ss_buf = vec![[0.0f32; 4]; (w * h) as usize];

    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let hw = (cx - 1.0 * ss).max(2.0);
    let hh = (cy - 1.0 * ss).max(2.0);
    let rad = hh;

    let shell = ShellSpec {
        cx,
        cy,
        hw,
        hh,
        rad,
        aura,
        ss,
    };

    for y in 0..h {
        let py = y as f32 + 0.5;
        for x in 0..w {
            let px = x as f32 + 0.5;
            let cell = &mut ss_buf[(y * w + x) as usize];
            draw_minimal_shell(cell, px, py, shell);
        }
    }

    let (_, _, mut pixels) = downsample_n(&ss_buf, out_w, out_h, factor);
    let alpha_scale = fade.clamp(0.0, 1.0);
    if alpha_scale < 0.999 {
        for ch in pixels.iter_mut() {
            *ch = (*ch as f32 * alpha_scale).round().clamp(0.0, 255.0) as u8;
        }
    }
    (pixels, aura)
}

/// Glass mode/status chip tinted by the active pet's aura (same shell as Dock & Switcher).
pub(super) fn render_hud_chip_backdrop(
    out_w: i32,
    out_h: i32,
    dark_bg: bool,
    pet_id: Option<usize>,
    dot_rgb: (f32, f32, f32),
    scale: f32,
) -> (Vec<u8>, (f32, f32, f32)) {
    let factor = BUMP_SS;
    let w = out_w * factor;
    let h = out_h * factor;
    let ss = factor as f32;
    let aura = aura_for(pet_id, dark_bg);
    let mut ss_buf = vec![[0.0f32; 4]; (w * h) as usize];

    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let margin = 2.6 * ss; // room for the lift shadow
    let hw = (cx - margin).max(2.0);
    let hh = (cy - margin).max(2.0);
    let shell = ShellSpec {
        cx,
        cy,
        hw,
        hh,
        rad: hh,
        aura,
        ss,
    };

    // Mode dot harmonised with the coat; sits centred in the left cap.
    let dot_col = mix_rgb(dot_rgb, aura.primary, 0.45);
    let dot_r = (3.4 * scale).clamp(2.6, 5.2) * ss;
    let dot_cx = cy;
    let reach = dot_r + 4.0 * ss;

    for y in 0..h {
        let py = y as f32 + 0.5;
        for x in 0..w {
            let px = x as f32 + 0.5;
            let cell = &mut ss_buf[(y * w + x) as usize];
            draw_minimal_shell(cell, px, py, shell);

            let (dx, dy) = (px - dot_cx, py - cy);
            if dx.abs() > reach || dy.abs() > reach {
                continue;
            }
            let dd = dx.hypot(dy) - dot_r;
            if dd > 0.0 {
                let glow = (1.0 - dd / (3.2 * ss)).clamp(0.0, 1.0).powi(2) * 0.30;
                blend_pm(cell, dot_col.0, dot_col.1, dot_col.2, glow);
            }
            let da = (0.5 - dd / (0.9 * ss)).clamp(0.0, 1.0);
            if da > 0.0 {
                blend_pm(cell, dot_col.0, dot_col.1, dot_col.2, da);
                let spec = (1.0 - ((dx + 0.3 * dot_r).hypot(dy + 0.3 * dot_r)) / (0.45 * dot_r))
                    .clamp(0.0, 1.0);
                blend_pm(cell, 1.0, 1.0, 1.0, spec * 0.5 * da);
            }
        }
    }

    let (_, _, pixels) = downsample_n(&ss_buf, out_w, out_h, factor);
    (pixels, aura.ink)
}

pub(super) fn downsample_n(
    ss_buf: &[[f32; 4]],
    out_w: i32,
    out_h: i32,
    factor: i32,
) -> (i32, i32, Vec<u8>) {
    let w = out_w * factor;
    let inv = (1.0 / (factor * factor) as f32) * 255.0;
    let mut pixels = vec![0u8; (out_w * out_h * 4) as usize];
    for oy in 0..out_h {
        for ox_i in 0..out_w {
            let mut acc = [0.0f32; 4];
            for dy in 0..factor {
                for dx in 0..factor {
                    let sidx = (((oy * factor + dy) * w) + (ox_i * factor + dx)) as usize;
                    acc[0] += ss_buf[sidx][0];
                    acc[1] += ss_buf[sidx][1];
                    acc[2] += ss_buf[sidx][2];
                    acc[3] += ss_buf[sidx][3];
                }
            }
            let didx = ((oy * out_w + ox_i) * 4) as usize;
            pixels[didx] = (acc[0] * inv).clamp(0.0, 255.0) as u8;
            pixels[didx + 1] = (acc[1] * inv).clamp(0.0, 255.0) as u8;
            pixels[didx + 2] = (acc[2] * inv).clamp(0.0, 255.0) as u8;
            pixels[didx + 3] = (acc[3] * inv).clamp(0.0, 255.0) as u8;
        }
    }
    (out_w, out_h, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_bar_adapts_to_background_and_pet_aura() {
        let wave = [0.0; WAVEFORM_BARS];
        let (w_d, h_d, tempo_dark) = render_frame(
            OverlayMode::Idle,
            HandleStyle::Bump,
            HandleEdge::Top,
            0.0,
            0.4,
            0.0,
            &wave,
            Some(0),
            true,
        );
        let (_, _, tempo_light) = render_frame(
            OverlayMode::Idle,
            HandleStyle::Bump,
            HandleEdge::Top,
            0.0,
            0.4,
            0.0,
            &wave,
            Some(0),
            false,
        );
        let (_, _, lyra_dark) = render_frame(
            OverlayMode::Idle,
            HandleStyle::Bump,
            HandleEdge::Top,
            0.0,
            0.4,
            0.0,
            &wave,
            Some(1),
            true,
        );
        assert_eq!((w_d, h_d), (BUMP_LEN, BUMP_THICK));
        assert_ne!(tempo_dark, tempo_light);
        assert_ne!(tempo_dark, lyra_dark);
    }

    #[test]
    fn floating_button_shows_pet_when_enabled_and_icon_on_classic() {
        let wave = [0.0; WAVEFORM_BARS];
        let (w, h, with_tempo) = render_frame(
            OverlayMode::Idle,
            HandleStyle::Capsule,
            HandleEdge::Top,
            0.0,
            0.0,
            0.0,
            &wave,
            Some(0),
            true,
        );
        let (_, _, with_orion) = render_frame(
            OverlayMode::Idle,
            HandleStyle::Capsule,
            HandleEdge::Top,
            0.0,
            0.0,
            0.0,
            &wave,
            Some(3),
            true,
        );
        let (_, _, classic_icon) = render_frame(
            OverlayMode::Idle,
            HandleStyle::Capsule,
            HandleEdge::Top,
            0.0,
            0.0,
            0.0,
            &wave,
            None,
            true,
        );
        assert_eq!((w, h), (CAPSULE_SIZE, CAPSULE_SIZE));
        assert_ne!(with_tempo, classic_icon);
        assert_ne!(with_tempo, with_orion);
    }
}
