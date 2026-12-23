//! Mode & language switcher pill rendered with 4x supersampled SDF.
//! Horizontal edges widen the active mode to show icon + label and display the full
//! language label (e.g. "Hinglish"); vertical edges stay compact with hover tooltips.
//! Every metric scales with `scale` (pet size x DPI) via [`PillMetrics`].

use super::palette::{aura_for, AuraPalette};
use super::render::{
    blend_pm, downsample_n, draw_minimal_shell, is_vertical_edge, mix_rgb, point_to_seg,
    sd_rounded_rect, ShellSpec,
};
use crate::settings::{HandleEdge, LanguageMode, VoiceMode};

type Col = (f32, f32, f32);
const WHITE: Col = (0.98, 1.0, 1.0);

// 1x base metrics. Pill is a full capsule; discs keep >= 4px clearance from its inner wall.
pub(super) const SLOT_SIZE: i32 = 28;
pub(super) const SLOT_GAP: i32 = 4;
pub(super) const PAD: i32 = 8;
pub(super) const DIV_SPACE: i32 = 10;
pub(super) const PILL_THICK: i32 = 46;
const SHELL_MARGIN: f32 = 2.4;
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
    pub(super) research_ready: bool,
    pub(super) lang: LanguageMode,
}

impl Default for SwitcherState {
    fn default() -> Self {
        Self {
            active_mode: VoiceMode::Dictate,
            action_ready: false,
            control_ready: false,
            research_ready: true,
            lang: LanguageMode::HinglishRoman,
        }
    }
}

impl SwitcherState {
    pub(super) fn items(self) -> Vec<SwitcherItem> {
        vec![
            SwitcherItem::Mode(VoiceMode::Dictate),
            SwitcherItem::Mode(VoiceMode::Action),
            SwitcherItem::Mode(VoiceMode::ComputerUse),
            SwitcherItem::Mode(VoiceMode::Research),
            SwitcherItem::Language,
        ]
    }

    pub(super) fn lang_badge(self) -> &'static str {
        match self.lang {
            LanguageMode::English => "En",
            LanguageMode::HinglishRoman => "Hg",
            LanguageMode::HinglishDevanagari => "हE",
            LanguageMode::Hindi => "हि",
        }
    }

    /// Uses the exact current language label on horizontal edges where room allows.
    pub(super) fn lang_label_for(self, edge: HandleEdge) -> &'static str {
        if is_vertical_edge(edge) {
            self.lang_badge()
        } else {
            self.lang.toast_label()
        }
    }

    pub(super) fn active_mode_label(self) -> &'static str {
        self.active_mode.toast_label()
    }

    pub(super) fn tooltip_for(self, item: SwitcherItem) -> &'static str {
        match item {
            SwitcherItem::Mode(VoiceMode::Action) if !self.action_ready => "AI Action · Set up",
            SwitcherItem::Mode(VoiceMode::ComputerUse) if !self.control_ready => "Control · Locked",
            SwitcherItem::Mode(VoiceMode::Research) if !self.research_ready => {
                "Quick Notes · Set up"
            }
            SwitcherItem::Mode(mode) => mode.toast_label(),
            SwitcherItem::Language => self.lang.toast_label(),
        }
    }

    pub(super) fn accessible_name(self) -> String {
        format!(
            "Decibeat mode selector · {} · {}",
            self.active_mode_label(),
            self.lang.toast_label()
        )
    }

    pub(super) fn is_active(self, item: SwitcherItem) -> bool {
        matches!(item, SwitcherItem::Mode(m) if m == self.active_mode)
    }
}

/// Pet-size (`k` from `Dock::chip_layout`) x DPI boost -> one pill scale.
/// Call sites must always derive scale through this so layout, hit-test and render agree.
pub(super) fn pill_scale(k: f32, dpi_boost: f32) -> f32 {
    (k.clamp(0.9, 1.3) * dpi_boost).clamp(0.9, 2.2)
}

/// Integer pixel metrics at a given scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PillMetrics {
    pub(super) slot: i32,
    pub(super) gap: i32,
    pub(super) pad: i32,
    pub(super) div: i32,
    pub(super) thick: i32,
    pub(super) scale: f32,
}

impl PillMetrics {
    pub(super) fn new(scale: f32) -> Self {
        let s = scale.clamp(0.75, 2.5);
        let px = |v: i32| ((v as f32) * s).round().max(1.0) as i32;
        Self {
            slot: px(SLOT_SIZE),
            gap: px(SLOT_GAP),
            pad: px(PAD),
            div: px(DIV_SPACE),
            thick: px(PILL_THICK),
            scale: s,
        }
    }

    /// Radius of the active / hover disc (1x px).
    pub(super) fn disc_r(self) -> f32 {
        self.slot as f32 * 0.5 - 2.5 * self.scale
    }

    /// Half thickness of the visible capsule interior (1x px).
    #[allow(dead_code)]
    pub(super) fn inner_half(self) -> f32 {
        self.thick as f32 * 0.5 - SHELL_MARGIN
    }
}

/// Along-axis extents for each switcher slot so layout, hit-test and render never drift.
fn slot_extents(
    state: SwitcherState,
    items: &[SwitcherItem],
    edge: HandleEdge,
    scale: f32,
) -> Vec<i32> {
    let m = PillMetrics::new(scale);
    let vert = is_vertical_edge(edge);
    let px = |v: i32| ((v as f32) * m.scale).round().max(1.0) as i32;
    items
        .iter()
        .map(|item| {
            if vert {
                return m.slot;
            }
            match item {
                SwitcherItem::Mode(mode) if *mode == state.active_mode => match mode {
                    VoiceMode::Dictate => px(78),
                    VoiceMode::Action => px(88),
                    VoiceMode::ComputerUse => px(80),
                    VoiceMode::Research => px(106),
                },
                SwitcherItem::Language => match state.lang {
                    LanguageMode::HinglishRoman => px(66),
                    LanguageMode::English => px(58),
                    LanguageMode::HinglishDevanagari => px(48),
                    LanguageMode::Hindi => px(52),
                },
                _ => m.slot,
            }
        })
        .collect()
}

/// Computes `(out_w, out_h, slot_spans: Vec<(center_along, extent_along)>, divider_along)`.
pub(super) fn layout_metrics_scaled(
    state: SwitcherState,
    items: &[SwitcherItem],
    edge: HandleEdge,
    scale: f32,
) -> (i32, i32, Vec<(i32, i32)>, Option<i32>) {
    let m = PillMetrics::new(scale);
    let extents = slot_extents(state, items, edge, scale);
    let mut cursor = m.pad;
    let mut spans = Vec::with_capacity(items.len());
    let mut divider = None;
    for (idx, (item, ext)) in items.iter().zip(extents).enumerate() {
        if *item == SwitcherItem::Language && idx > 0 {
            divider = Some(cursor + m.div / 2);
            cursor += m.div;
        } else if idx > 0 {
            cursor += m.gap;
        }
        spans.push((cursor + ext / 2, ext));
        cursor += ext;
    }
    let len = cursor + m.pad;
    if is_vertical_edge(edge) {
        (m.thick, len, spans, divider)
    } else {
        (len, m.thick, spans, divider)
    }
}

pub(super) fn hit_test_scaled(
    state: SwitcherState,
    edge: HandleEdge,
    scale: f32,
    local_x: i32,
    local_y: i32,
) -> Option<(usize, SwitcherItem)> {
    let m = PillMetrics::new(scale);
    let items = state.items();
    let (w, h, spans, _) = layout_metrics_scaled(state, &items, edge, scale);
    if local_x < 0 || local_y < 0 || local_x >= w || local_y >= h {
        return None;
    }
    let vert = is_vertical_edge(edge);
    let along = if vert { local_y } else { local_x };
    let perp = if vert { local_x } else { local_y };
    if !(2..=m.thick - 2).contains(&perp) {
        return None;
    }
    for (idx, (center, ext)) in spans.into_iter().enumerate() {
        let half = ext / 2 + 1;
        if (along - center).abs() <= half {
            return Some((idx, items[idx]));
        }
    }
    None
}

fn put(cell: &mut [f32; 4], c: Col, a: f32) {
    let a = a.clamp(0.0, 1.0);
    if a > 0.002 {
        blend_pm(cell, c.0, c.1, c.2, a);
    }
}

/// Anti-aliased coverage for a signed distance in supersampled px.
fn aa(sd: f32, ss: f32) -> f32 {
    (0.5 - sd / (0.9 * ss)).clamp(0.0, 1.0)
}

// Glyphs: `u` = supersample * scale, so every glyph scales with the pill.
fn draw_mic_glyph(px: f32, py: f32, cx: f32, cy: f32, u: f32) -> f32 {
    let capsule = sd_rounded_rect(px, py, cx, cy - 2.0 * u, 2.7 * u, 4.4 * u, 2.7 * u);
    let dx = (px - cx).abs();
    let dy = py - (cy - 1.3 * u);
    let arc_r = 5.3 * u;
    let arc = if dy >= 0.0 {
        (dx.hypot(dy) - arc_r).abs()
    } else {
        let sy = dy.max(-2.2 * u);
        (dx - arc_r).hypot(dy - sy)
    };
    let stem = point_to_seg(px, py, cx, cy + 4.0 * u, cx, cy + 7.0 * u);
    let base = point_to_seg(
        px,
        py,
        cx - 3.2 * u,
        cy + 7.0 * u,
        cx + 3.2 * u,
        cy + 7.0 * u,
    );
    capsule
        .min(arc - 0.72 * u)
        .min(stem - 0.72 * u)
        .min(base - 0.72 * u)
}

fn draw_spark_glyph(px: f32, py: f32, cx: f32, cy: f32, u: f32) -> f32 {
    let ax = (px - cx).abs();
    let ay = (py - cy).abs();
    let s = 7.6 * u;
    let k = 0.90 * s;
    let cr = (s - k).hypot(k);
    let outer = ax.max(ay) - s;
    let cutout = cr - (ax - k).hypot(ay - k);
    outer.max(cutout) - 0.16 * u
}

fn draw_control_glyph(px: f32, py: f32, cx: f32, cy: f32, u: f32) -> f32 {
    let frame = sd_rounded_rect(px, py, cx, cy, 7.6 * u, 5.8 * u, 1.8 * u).abs() - 0.72 * u;
    let c1 = point_to_seg(px, py, cx - 3.6 * u, cy - 2.3 * u, cx - 1.0 * u, cy) - 0.7 * u;
    let c2 = point_to_seg(px, py, cx - 1.0 * u, cy, cx - 3.6 * u, cy + 2.3 * u) - 0.7 * u;
    let bar = point_to_seg(
        px,
        py,
        cx + 0.4 * u,
        cy + 2.2 * u,
        cx + 3.8 * u,
        cy + 2.2 * u,
    ) - 0.7 * u;
    frame.min(c1).min(c2).min(bar)
}

fn draw_note_glyph(px: f32, py: f32, cx: f32, cy: f32, u: f32) -> f32 {
    let page = sd_rounded_rect(px, py, cx, cy, 5.4 * u, 6.6 * u, 1.6 * u).abs() - 0.74 * u;
    let line = |y: f32, end: f32| {
        point_to_seg(px, py, cx - 2.5 * u, cy + y * u, cx + end * u, cy + y * u) - 0.66 * u
    };
    page.min(line(-2.5, 2.5))
        .min(line(0.0, 2.5))
        .min(line(2.5, 0.5))
}

/// Geometry returned alongside the switcher bitmap for text compositing.
pub(super) struct SwitcherRender {
    pub(super) w: i32,
    pub(super) h: i32,
    pub(super) pixels: Vec<u8>,
    /// `(left_x, center_y, width)` for the active mode text label on horizontal edges.
    pub(super) active_label_rect: Option<(i32, i32, i32)>,
    /// `(center_x, center_y, slot_width)` for the language label inside its capsule.
    pub(super) lang_slot: (i32, i32, i32),
    pub(super) aura: AuraPalette,
}

/// Renders the switcher backdrop and vector mode glyphs with calm secondary contrast.
pub(super) fn render_pill_backdrop_scaled(
    state: SwitcherState,
    edge: HandleEdge,
    pet_id: Option<usize>,
    dark_bg: bool,
    hovered_idx: Option<usize>,
    scale: f32,
) -> SwitcherRender {
    let items = state.items();
    let m = PillMetrics::new(scale);
    let (out_w, out_h, spans, divider) = layout_metrics_scaled(state, &items, edge, scale);
    let vert = is_vertical_edge(edge);
    let base_aura = aura_for(pet_id, dark_bg);
    // Dial down shell gloss & outer shadow so the switcher stays secondary to the pet.
    let aura = AuraPalette {
        shadow: (
            base_aura.shadow.0,
            base_aura.shadow.1,
            base_aura.shadow.2,
            base_aura.shadow.3 * 0.55,
        ),
        sheen_alpha: base_aura.sheen_alpha * 0.50,
        ..base_aura
    };

    let w = out_w * SS;
    let h = out_h * SS;
    let ss = SS as f32;
    let u = ss * m.scale;
    let (wf, hf) = (w as f32, h as f32);
    let mut ss_buf = vec![[0.0f32; 4]; (w * h) as usize];

    let margin = SHELL_MARGIN * ss;
    let hw = (wf * 0.5 - margin).max(2.0);
    let hh = (hf * 0.5 - margin).max(2.0);
    let shell = ShellSpec {
        cx: wf * 0.5,
        cy: hf * 0.5,
        hw,
        hh,
        rad: hw.min(hh),
        aura,
        ss,
    };

    let slots: Vec<(f32, f32, f32)> = spans
        .iter()
        .map(|(c, ext)| {
            let cf = *c as f32 * ss;
            let ef = *ext as f32 * ss;
            if vert {
                (wf * 0.5, cf, ef)
            } else {
                (cf, hf * 0.5, ef)
            }
        })
        .collect();
    let disc_r = m.disc_r() * ss;
    let half_h = disc_r;
    let div_c = divider.map(|c| c as f32 * ss);
    let on_accent = if dark_bg {
        (0.03, 0.06, 0.12)
    } else {
        (1.0, 1.0, 1.0)
    };
    let hero = |v: f32| {
        mix_rgb(
            mix_rgb(base_aura.primary, base_aura.rim_tint, 0.08),
            base_aura.secondary,
            v * 0.34,
        )
    };
    let hover_ink = mix_rgb(aura.ink, base_aura.primary, 0.42);
    let lang_tone = mix_rgb(aura.ink, base_aura.primary, 0.30);

    let mut active_label_rect = None;
    let mut lang_slot = (out_w / 2, out_h / 2, m.slot);

    for (idx, item) in items.iter().enumerate() {
        let (center_1x, ext_1x) = spans[idx];
        if *item == SwitcherItem::Language {
            lang_slot = if vert {
                (out_w / 2, center_1x, ext_1x)
            } else {
                (center_1x, out_h / 2, ext_1x)
            };
        } else if !vert && state.is_active(*item) {
            let icon_pad = (24.0 * m.scale).round() as i32;
            let left_x = center_1x - ext_1x / 2 + icon_pad;
            let label_w = (ext_1x - icon_pad - (7.0 * m.scale).round() as i32).max(16);
            active_label_rect = Some((left_x, out_h / 2, label_w));
        }
    }

    for y in 0..h {
        let py = y as f32 + 0.5;
        for x in 0..w {
            let px = x as f32 + 0.5;
            let cell = &mut ss_buf[(y * w + x) as usize];
            draw_minimal_shell(cell, px, py, shell);

            if let Some(dc) = div_c {
                let (across, line) = if vert {
                    (py - dc, px - wf * 0.5)
                } else {
                    (px - dc, py - hf * 0.5)
                };
                let half_len = 8.5 * u;
                let fade = (1.0 - (line / half_len).powi(2)).clamp(0.0, 1.0);
                put(
                    cell,
                    aura.ink,
                    aa(across.abs() - 0.5 * ss, ss) * fade * 0.34,
                );
            }

            for (idx, item) in items.iter().enumerate() {
                let (scx, scy, ext_ss) = slots[idx];
                let slot_hw = (ext_ss * 0.5 - 2.0 * u).max(disc_r);
                let (lx, ly) = (px - scx, py - scy);
                let reach_x = if vert {
                    disc_r + 4.0 * ss
                } else {
                    slot_hw + 4.0 * ss
                };
                let reach_y = if vert {
                    slot_hw + 4.0 * ss
                } else {
                    disc_r + 4.0 * ss
                };
                if lx.abs() > reach_x || ly.abs() > reach_y {
                    continue;
                }
                let active = state.is_active(*item);
                let hovered = hovered_idx == Some(idx);
                let is_lang = *item == SwitcherItem::Language;

                if is_lang {
                    let cap_hw = if vert {
                        11.5 * u
                    } else {
                        (ext_ss * 0.5 - 3.0 * u).max(11.5 * u)
                    };
                    let cap = sd_rounded_rect(px, py, scx, scy, cap_hw, 8.8 * u, 8.8 * u);
                    if hovered {
                        put(cell, base_aura.primary, aa(cap, ss) * 0.14);
                    }
                    put(
                        cell,
                        lang_tone,
                        aa(cap.abs() - 0.5 * ss, ss) * if hovered { 0.58 } else { 0.32 },
                    );
                } else if active {
                    let sd = if vert {
                        lx.hypot(ly) - disc_r
                    } else {
                        sd_rounded_rect(px, py, scx, scy, slot_hw, half_h, half_h)
                    };
                    let c = aa(sd, ss);
                    if c > 0.0 {
                        let v = (ly / half_h * 0.5 + 0.5).clamp(0.0, 1.0);
                        put(cell, hero(v), c);
                        // Gentle sheen — no harsh glossy hotspot competing with the pet.
                        let e = (lx / (0.85 * slot_hw)).hypot((ly + 0.5 * half_h) / (0.4 * half_h));
                        put(
                            cell,
                            WHITE,
                            c * (1.0 - e).clamp(0.0, 1.0).powi(2) * aura.sheen_alpha * 0.55,
                        );
                        let rim = (1.0 - (sd + 0.5 * ss).abs() / (0.75 * ss)).clamp(0.0, 1.0);
                        put(cell, base_aura.rim_tint, rim * 0.28);
                    }
                } else if hovered {
                    let sd = lx.hypot(ly) - disc_r;
                    let c = aa(sd, ss);
                    put(cell, base_aura.primary, c * 0.14);
                    let ring = (1.0 - (sd + 0.5 * ss).abs() / (0.7 * ss)).clamp(0.0, 1.0);
                    put(cell, base_aura.primary, ring * 0.38);
                }

                let fg = if active {
                    on_accent
                } else if hovered {
                    hover_ink
                } else {
                    aura.ink
                };
                // Place icon on the left side of the expanded active pill on horizontal edges.
                let gcx = if !vert && active {
                    scx - ext_ss * 0.5 + 14.5 * u
                } else {
                    scx
                };
                let gd = match item {
                    SwitcherItem::Mode(VoiceMode::Dictate) => draw_mic_glyph(px, py, gcx, scy, u),
                    SwitcherItem::Mode(VoiceMode::Action) => draw_spark_glyph(px, py, gcx, scy, u),
                    SwitcherItem::Mode(VoiceMode::ComputerUse) => {
                        draw_control_glyph(px, py, gcx, scy, u)
                    }
                    SwitcherItem::Mode(VoiceMode::Research) => draw_note_glyph(px, py, gcx, scy, u),
                    SwitcherItem::Language => continue,
                };
                put(cell, fg, aa(gd, ss));
            }
        }
    }

    let (_, _, pixels) = downsample_n(&ss_buf, out_w, out_h, SS);
    SwitcherRender {
        w: out_w,
        h: out_h,
        pixels,
        active_label_rect,
        lang_slot,
        aura: base_aura,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDGES: [HandleEdge; 4] = [
        HandleEdge::Top,
        HandleEdge::Bottom,
        HandleEdge::Left,
        HandleEdge::Right,
    ];

    #[test]
    fn stable_mode_order_and_hit_tests_all_edges() {
        let off = SwitcherState {
            active_mode: VoiceMode::Dictate,
            action_ready: false,
            control_ready: false,
            research_ready: false,
            lang: LanguageMode::English,
        };
        assert_eq!(
            off.tooltip_for(SwitcherItem::Mode(VoiceMode::ComputerUse)),
            "Control · Locked"
        );
        let on = SwitcherState {
            active_mode: VoiceMode::ComputerUse,
            action_ready: true,
            control_ready: true,
            research_ready: true,
            lang: LanguageMode::HinglishRoman,
        };
        assert_eq!(off.items(), on.items());
        assert_eq!(
            on.tooltip_for(SwitcherItem::Mode(VoiceMode::Research)),
            "Quick Notes"
        );
        assert_eq!(on.lang_label_for(HandleEdge::Top), "Hinglish");
        assert_eq!(on.lang_label_for(HandleEdge::Right), "Hg");
        assert_eq!(
            on.accessible_name(),
            "Decibeat mode selector · Control · Hinglish"
        );
        assert_eq!(
            on.items(),
            vec![
                SwitcherItem::Mode(VoiceMode::Dictate),
                SwitcherItem::Mode(VoiceMode::Action),
                SwitcherItem::Mode(VoiceMode::ComputerUse),
                SwitcherItem::Mode(VoiceMode::Research),
                SwitcherItem::Language,
            ]
        );

        for edge in EDGES {
            let items = on.items();
            let (w, h, spans, _) = layout_metrics_scaled(on, &items, edge, 1.0);
            if is_vertical_edge(edge) {
                assert_eq!(w, 46);
            } else {
                assert_eq!(h, 46);
                assert!(w > 220, "horizontal pill must fit active + Hinglish label");
            }
            for (idx, (c, _)) in spans.into_iter().enumerate() {
                let (x, y) = if is_vertical_edge(edge) {
                    (w / 2, c)
                } else {
                    (c, h / 2)
                };
                assert_eq!(
                    hit_test_scaled(on, edge, 1.0, x, y),
                    Some((idx, items[idx]))
                );
            }
            let rendered = render_pill_backdrop_scaled(on, edge, Some(0), true, Some(1), 1.0);
            assert_eq!(rendered.pixels.len(), (w * h * 4) as usize);
            assert_eq!(
                rendered.active_label_rect.is_some(),
                !is_vertical_edge(edge)
            );
        }
    }

    #[test]
    fn scales_with_pet_size_and_dpi_without_clipping() {
        let on = SwitcherState::default();
        let items = on.items();
        for k in [0.76, 1.0, 1.16, 1.45] {
            for dpi_boost in [1.0, 1.2, 1.6] {
                let s = pill_scale(k, dpi_boost);
                let m = PillMetrics::new(s);
                assert!(m.disc_r() <= m.inner_half() - 4.0, "scale {s}");
                for edge in EDGES {
                    let (w, h, spans, _) = layout_metrics_scaled(on, &items, edge, s);
                    assert_eq!(w.min(h), m.thick);
                    for (idx, (c, _)) in spans.into_iter().enumerate() {
                        let (x, y) = if is_vertical_edge(edge) {
                            (w / 2, c)
                        } else {
                            (c, h / 2)
                        };
                        assert_eq!(hit_test_scaled(on, edge, s, x, y), Some((idx, items[idx])));
                    }
                    let rendered = render_pill_backdrop_scaled(on, edge, Some(3), false, None, s);
                    assert_eq!((rendered.w, rendered.h), (w, h));
                    assert_eq!(rendered.pixels.len(), (w * h * 4) as usize);
                }
            }
        }
    }

    #[test]
    #[ignore = "renders switcher previews for every pet, both themes"]
    fn dump_switcher_previews() {
        let out_dir = std::env::temp_dir().join("decibeat-overlay-previews");
        std::fs::create_dir_all(&out_dir).unwrap();
        let save_bgra = |name: &str, w: i32, h: i32, bgra: &[u8], bg: [f32; 3]| {
            let mut data = format!("P6\n{w} {h}\n255\n").into_bytes();
            for px in bgra.as_chunks::<4>().0 {
                let inv = 1.0 - px[3] as f32 / 255.0;
                data.push((px[2] as f32 + bg[0] * inv).clamp(0.0, 255.0) as u8);
                data.push((px[1] as f32 + bg[1] * inv).clamp(0.0, 255.0) as u8);
                data.push((px[0] as f32 + bg[2] * inv).clamp(0.0, 255.0) as u8);
            }
            std::fs::write(out_dir.join(name), data).unwrap();
        };
        let on = SwitcherState {
            active_mode: VoiceMode::Action,
            action_ready: true,
            control_ready: true,
            research_ready: true,
            lang: LanguageMode::HinglishRoman,
        };
        for pet in [Some(0), Some(1), Some(2), Some(3), Some(4), None] {
            for (theme, dark, bg) in [
                ("dark", true, [18.0, 22.0, 26.0]),
                ("light", false, [238.0, 244.0, 246.0]),
            ] {
                for (sname, s) in [("1x", 1.0), ("1_5x", 1.5)] {
                    let rendered =
                        render_pill_backdrop_scaled(on, HandleEdge::Top, pet, dark, Some(2), s);
                    let id = pet.map_or("classic".to_string(), |p| p.to_string());
                    save_bgra(
                        &format!("switcher_{id}_{theme}_{sname}.ppm"),
                        rendered.w,
                        rendered.h,
                        &rendered.pixels,
                        bg,
                    );
                }
            }
        }
        let rendered = render_pill_backdrop_scaled(on, HandleEdge::Left, Some(3), false, None, 1.0);
        save_bgra(
            "orion_side.ppm",
            rendered.w,
            rendered.h,
            &rendered.pixels,
            [245.0, 248.0, 250.0],
        );
    }
}
