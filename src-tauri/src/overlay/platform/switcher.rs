//! Minimal icon-only feature & language switcher pill rendered with 4x supersampled SDF.
//! Hovering an item reveals a compact micro-tooltip label; idle state stays symbol-only.

use super::palette::{aura_for, AuraPalette};
use super::render::{
    blend_pm, downsample_n, draw_minimal_shell, is_vertical_edge, mix_rgb, point_to_seg,
    sd_rounded_rect, ShellSpec,
};
use crate::settings::{HandleEdge, LanguageMode, VoiceMode};

pub(super) const SLOT_SIZE: i32 = 32;
pub(super) const SLOT_GAP: i32 = 3;
pub(super) const PAD: i32 = 4;
pub(super) const DIV_SPACE: i32 = 11;
pub(super) const PILL_THICK: i32 = 40;
const SS: i32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SwitcherItem {
    Mode(VoiceMode),
    Language,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SwitcherState {
    pub(super) active_mode: VoiceMode,
    pub(super) action_ready: bool,
    pub(super) control_ready: bool,
    pub(super) lang: LanguageMode,
}

impl Default for SwitcherState {
    fn default() -> Self {
        Self {
            active_mode: VoiceMode::Dictate,
            action_ready: false,
            control_ready: false,
            lang: LanguageMode::HinglishRoman,
        }
    }
}

impl SwitcherState {
    pub(super) fn items(self) -> Vec<SwitcherItem> {
        let mut out = vec![SwitcherItem::Mode(VoiceMode::Dictate)];
        if self.action_ready {
            out.push(SwitcherItem::Mode(VoiceMode::Action));
        }
        if self.control_ready {
            out.push(SwitcherItem::Mode(VoiceMode::ComputerUse));
        }
        out.push(SwitcherItem::Language);
        out
    }

    pub(super) fn lang_badge(self) -> &'static str {
        match self.lang {
            LanguageMode::English => "En",
            LanguageMode::HinglishRoman => "Hg",
            LanguageMode::HinglishDevanagari => "हE",
            LanguageMode::Hindi => "हि",
        }
    }

    pub(super) fn tooltip_for(self, item: SwitcherItem) -> &'static str {
        match item {
            SwitcherItem::Mode(VoiceMode::Dictate) => "Dictate",
            SwitcherItem::Mode(VoiceMode::Action) => "Action",
            SwitcherItem::Mode(VoiceMode::ComputerUse) => "Control",
            SwitcherItem::Language => self.lang.toast_label(),
        }
    }

    pub(super) fn is_active(self, item: SwitcherItem) -> bool {
        matches!(item, SwitcherItem::Mode(m) if m == self.active_mode)
    }
}

/// Computes `(out_w, out_h, slot_centers_along, divider_along)` in 1x logical coordinates.
pub(super) fn layout_metrics(
    items: &[SwitcherItem],
    edge: HandleEdge,
) -> (i32, i32, Vec<i32>, Option<i32>) {
    let mut cursor = PAD;
    let mut centers = Vec::with_capacity(items.len());
    let mut divider = None;
    for (idx, item) in items.iter().enumerate() {
        if *item == SwitcherItem::Language && idx > 0 {
            divider = Some(cursor + DIV_SPACE / 2);
            cursor += DIV_SPACE;
        } else if idx > 0 {
            cursor += SLOT_GAP;
        }
        centers.push(cursor + SLOT_SIZE / 2);
        cursor += SLOT_SIZE;
    }
    let len = cursor + PAD;
    if is_vertical_edge(edge) {
        (PILL_THICK, len, centers, divider)
    } else {
        (len, PILL_THICK, centers, divider)
    }
}

pub(super) fn hit_test(
    state: SwitcherState,
    edge: HandleEdge,
    local_x: i32,
    local_y: i32,
) -> Option<(usize, SwitcherItem)> {
    let items = state.items();
    let (w, h, centers, _) = layout_metrics(&items, edge);
    if local_x < 0 || local_y < 0 || local_x >= w || local_y >= h {
        return None;
    }
    let vert = is_vertical_edge(edge);
    let along = if vert { local_y } else { local_x };
    let perp = if vert { local_x } else { local_y };
    if !(2..=PILL_THICK - 2).contains(&perp) {
        return None;
    }
    let half = SLOT_SIZE / 2 + 1;
    for (idx, center) in centers.into_iter().enumerate() {
        if (along - center).abs() <= half {
            return Some((idx, items[idx]));
        }
    }
    None
}

fn draw_mic_glyph(px: f32, py: f32, cx: f32, cy: f32, ss: f32) -> f32 {
    let capsule = sd_rounded_rect(px, py, cx, cy - 2.0 * ss, 2.7 * ss, 4.4 * ss, 2.7 * ss);
    let dx = px - cx;
    let dy = py - (cy - 1.3 * ss);
    let arc_r = 5.3 * ss;
    let arc = if dy >= -0.2 * ss {
        (dx.hypot(dy) - arc_r).abs()
    } else {
        (dx.abs() - arc_r).hypot(dy)
    };
    let stem = point_to_seg(px, py, cx, cy + 4.0 * ss, cx, cy + 7.0 * ss);
    let base = point_to_seg(
        px,
        py,
        cx - 3.2 * ss,
        cy + 7.0 * ss,
        cx + 3.2 * ss,
        cy + 7.0 * ss,
    );
    capsule
        .min(arc - 0.65 * ss)
        .min(stem - 0.65 * ss)
        .min(base - 0.65 * ss)
}

fn draw_spark_glyph(px: f32, py: f32, cx: f32, cy: f32, ss: f32) -> f32 {
    // Exact Euclidean 4-point sparkle star: slightly fuller waist keeps all 4 tips connected & crisp.
    let ax = (px - cx).abs();
    let ay = (py - cy).abs();
    let s = 8.0 * ss;
    let k = 0.90 * s;
    let cr = (s - k).hypot(k);
    let outer = ax.max(ay) - s;
    let cutout = cr - (ax - k).hypot(ay - k);
    outer.max(cutout) - 0.16 * ss
}

fn draw_control_glyph(px: f32, py: f32, cx: f32, cy: f32, ss: f32) -> f32 {
    // Crisp outlined desktop command frame + subtle chevron prompt (distinct from Mic & Spark).
    let frame = sd_rounded_rect(px, py, cx, cy, 7.6 * ss, 5.8 * ss, 1.8 * ss).abs() - 0.68 * ss;
    let c1 = point_to_seg(px, py, cx - 3.6 * ss, cy - 2.3 * ss, cx - 1.0 * ss, cy) - 0.65 * ss;
    let c2 = point_to_seg(px, py, cx - 1.0 * ss, cy, cx - 3.6 * ss, cy + 2.3 * ss) - 0.65 * ss;
    let bar = point_to_seg(
        px,
        py,
        cx + 0.4 * ss,
        cy + 2.2 * ss,
        cx + 3.8 * ss,
        cy + 2.2 * ss,
    ) - 0.65 * ss;
    frame.min(c1).min(c2).min(bar)
}

/// Renders the symbol-only switcher backdrop and vector mode glyphs.
/// Returns `(out_w, out_h, premultiplied_bgra, lang_slot_center_1x, aura)`.
pub(super) fn render_pill_backdrop(
    state: SwitcherState,
    edge: HandleEdge,
    pet_id: Option<usize>,
    dark_bg: bool,
    hovered_idx: Option<usize>,
) -> (i32, i32, Vec<u8>, (i32, i32), AuraPalette) {
    let items = state.items();
    let (out_w, out_h, centers, divider) = layout_metrics(&items, edge);
    let vert = is_vertical_edge(edge);
    let aura = aura_for(pet_id, dark_bg);
    let w = out_w * SS;
    let h = out_h * SS;
    let ss = SS as f32;
    let mut ss_buf = vec![[0.0f32; 4]; (w * h) as usize];

    let shell = ShellSpec {
        cx: w as f32 * 0.5,
        cy: h as f32 * 0.5,
        hw: (w as f32 * 0.5 - 1.0 * ss).max(2.0),
        hh: (h as f32 * 0.5 - 1.0 * ss).max(2.0),
        rad: PILL_THICK as f32 * 0.5 * ss - 1.0 * ss,
        aura: AuraPalette {
            // Borderless pill: zero whitish outline.
            border: (0.0, 0.0, 0.0, 0.0),
            sheen_alpha: if dark_bg { 0.14 } else { 0.08 },
            ..aura
        },
        ss,
    };

    let slot_centers_f: Vec<(f32, f32)> = centers
        .iter()
        .map(|c| {
            let cf = *c as f32 * ss;
            if vert {
                (w as f32 * 0.5, cf)
            } else {
                (cf, h as f32 * 0.5)
            }
        })
        .collect();

    for y in 0..h {
        let py = y as f32 + 0.5;
        for x in 0..w {
            let px = x as f32 + 0.5;
            let cell = &mut ss_buf[(y * w + x) as usize];
            draw_minimal_shell(cell, px, py, shell);

            if let Some(div_c) = divider {
                let dc = div_c as f32 * ss;
                let dd = if vert {
                    sd_rounded_rect(px, py, w as f32 * 0.5, dc, 7.5 * ss, 0.5 * ss, 0.5 * ss)
                } else {
                    sd_rounded_rect(px, py, dc, h as f32 * 0.5, 0.5 * ss, 7.5 * ss, 0.5 * ss)
                };
                if dd < 0.5 * ss {
                    let da = (1.0 - dd / (0.5 * ss)).clamp(0.0, 1.0);
                    blend_pm(
                        cell,
                        aura.border.0,
                        aura.border.1,
                        aura.border.2,
                        da * if dark_bg { 0.34 } else { 0.42 },
                    );
                }
            }

            for (idx, item) in items.iter().enumerate() {
                let (scx, scy) = slot_centers_f[idx];
                let d_slot = (px - scx).hypot(py - scy) - (SLOT_SIZE as f32 * 0.5 - 1.5) * ss;
                let active = state.is_active(*item);
                let hovered = hovered_idx == Some(idx);

                if d_slot < 0.7 * ss {
                    let sa = (1.0 - d_slot / (0.7 * ss)).clamp(0.0, 1.0);
                    if active {
                        let fill = mix_rgb(aura.primary, aura.secondary, 0.22);
                        blend_pm(
                            cell,
                            fill.0,
                            fill.1,
                            fill.2,
                            sa * if dark_bg { 0.28 } else { 0.16 },
                        );
                    } else if hovered {
                        let hover_col = if dark_bg { (1.0, 1.0, 1.0) } else { aura.ink };
                        blend_pm(
                            cell,
                            hover_col.0,
                            hover_col.1,
                            hover_col.2,
                            sa * if dark_bg { 0.12 } else { 0.08 },
                        );
                    }
                }

                let fg = if active || hovered {
                    if active {
                        aura.primary
                    } else {
                        aura.ink
                    }
                } else if dark_bg {
                    mix_rgb(aura.ink, (0.58, 0.66, 0.70), 0.45)
                } else {
                    mix_rgb(aura.ink, (0.35, 0.44, 0.47), 0.35)
                };

                match item {
                    SwitcherItem::Mode(VoiceMode::Dictate) => {
                        let gd = draw_mic_glyph(px, py, scx, scy, ss);
                        if gd < 0.5 * ss {
                            let ga = (1.0 - gd / (0.5 * ss)).clamp(0.0, 1.0);
                            blend_pm(cell, fg.0, fg.1, fg.2, ga);
                        }
                    }
                    SwitcherItem::Mode(VoiceMode::Action) => {
                        let gd = draw_spark_glyph(px, py, scx, scy, ss);
                        if gd < 0.5 * ss {
                            let ga = (1.0 - gd / (0.5 * ss)).clamp(0.0, 1.0);
                            blend_pm(cell, fg.0, fg.1, fg.2, ga);
                        }
                    }
                    SwitcherItem::Mode(VoiceMode::ComputerUse) => {
                        let gd = draw_control_glyph(px, py, scx, scy, ss);
                        if gd < 0.5 * ss {
                            let ga = (1.0 - gd / (0.5 * ss)).clamp(0.0, 1.0);
                            blend_pm(cell, fg.0, fg.1, fg.2, ga);
                        }
                    }
                    SwitcherItem::Language => {}
                }
            }
        }
    }

    let (_, _, pixels) = downsample_n(&ss_buf, out_w, out_h, SS);
    let last_c = *centers.last().unwrap_or(&(out_w / 2));
    let lang_center = if vert {
        (out_w / 2, last_c)
    } else {
        (last_c, out_h / 2)
    };
    (out_w, out_h, pixels, lang_center, aura)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gates_action_item_and_hit_tests_all_edges() {
        let off = SwitcherState {
            active_mode: VoiceMode::Dictate,
            action_ready: false,
            control_ready: false,
            lang: LanguageMode::English,
        };
        assert_eq!(
            off.items(),
            vec![
                SwitcherItem::Mode(VoiceMode::Dictate),
                SwitcherItem::Language
            ]
        );

        let on = SwitcherState {
            active_mode: VoiceMode::ComputerUse,
            action_ready: true,
            control_ready: true,
            lang: LanguageMode::HinglishRoman,
        };
        assert_eq!(
            on.items(),
            vec![
                SwitcherItem::Mode(VoiceMode::Dictate),
                SwitcherItem::Mode(VoiceMode::Action),
                SwitcherItem::Mode(VoiceMode::ComputerUse),
                SwitcherItem::Language,
            ]
        );

        for edge in [
            HandleEdge::Top,
            HandleEdge::Bottom,
            HandleEdge::Left,
            HandleEdge::Right,
        ] {
            let items = on.items();
            let (w, h, centers, _) = layout_metrics(&items, edge);
            for (idx, c) in centers.into_iter().enumerate() {
                let (x, y) = if is_vertical_edge(edge) {
                    (w / 2, c)
                } else {
                    (c, h / 2)
                };
                assert_eq!(hit_test(on, edge, x, y), Some((idx, items[idx])));
            }
            let (_, _, px, _, _) = render_pill_backdrop(on, edge, Some(0), true, Some(1));
            assert_eq!(px.len(), (w * h * 4) as usize);
        }
    }

    #[test]
    #[ignore = "renders Mode 3 overlay switcher, dock, and Classic refining previews for visual inspection"]
    fn dump_mode3_overlay_previews() {
        let out_dir = std::path::PathBuf::from(
            r"C:\Users\devan\.gemini\antigravity\brain\b70839e3-adc2-4536-9d9b-2f853c95f215\scratch\mode3_ss",
        );
        std::fs::create_dir_all(&out_dir).unwrap();
        let save_bgra = |name: &str, w: i32, h: i32, bgra: &[u8], bg: [u8; 3]| {
            let mut rgb = Vec::with_capacity((w * h * 3) as usize);
            for px in bgra.as_chunks::<4>().0 {
                let a = px[3] as f32 / 255.0;
                let inv = 1.0 - a;
                let r = (px[2] as f32 + bg[0] as f32 * inv).clamp(0.0, 255.0) as u8;
                let g = (px[1] as f32 + bg[1] as f32 * inv).clamp(0.0, 255.0) as u8;
                let b = (px[0] as f32 + bg[2] as f32 * inv).clamp(0.0, 255.0) as u8;
                rgb.extend_from_slice(&[r, g, b]);
            }
            let header = format!("P6\n{w} {h}\n255\n");
            let mut data = header.into_bytes();
            data.extend_from_slice(&rgb);
            std::fs::write(out_dir.join(name), data).unwrap();
        };

        let on = SwitcherState {
            active_mode: VoiceMode::ComputerUse,
            action_ready: true,
            control_ready: true,
            lang: LanguageMode::English,
        };
        let (sw, sh, px_d, _, _) =
            render_pill_backdrop(on, HandleEdge::Top, Some(0), true, Some(2));
        save_bgra("switcher_dark_control.ppm", sw, sh, &px_d, [18, 22, 26]);
        let (sw, sh, px_l, _, _) =
            render_pill_backdrop(on, HandleEdge::Top, Some(0), false, Some(1));
        save_bgra("switcher_light_action.ppm", sw, sh, &px_l, [238, 244, 246]);

        let action_on = SwitcherState {
            active_mode: VoiceMode::Action,
            ..on
        };
        let (sw, sh, px_a, _, _) =
            render_pill_backdrop(action_on, HandleEdge::Top, Some(3), true, Some(0));
        save_bgra("switcher_dark_orion.ppm", sw, sh, &px_a, [18, 22, 26]);

        if let Some(dock_pet) =
            super::super::dock::Dock::current(crate::settings::HandleStyle::Bump, HandleEdge::Top)
        {
            let (dw, dh, d_idle) =
                dock_pet.render(super::super::super::OverlayMode::Idle, 0.2, 0.0, 1.0, true);
            save_bgra("dock_idle_dark.ppm", dw, dh, &d_idle, [18, 22, 26]);
            let (dw, dh, d_rec) = dock_pet.render(
                super::super::super::OverlayMode::Recording,
                0.5,
                0.6,
                1.0,
                true,
            );
            save_bgra("dock_recording_dark.ppm", dw, dh, &d_rec, [18, 22, 26]);
        }
        let (t_d, _) = super::super::render::render_toast_backdrop(108, 34, Some(0), true, 1.0);
        save_bgra("toast_borderless_dark.ppm", 108, 34, &t_d, [18, 22, 26]);
    }
}
