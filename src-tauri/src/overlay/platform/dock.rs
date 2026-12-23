use super::super::{OverlayAction, OverlayMode, PET_SIZE};
use super::palette::{aura_for, AuraPalette};
use super::render::*;
use crate::settings::{HandleEdge, HandleStyle};
use std::sync::atomic::Ordering;

type Col = (f32, f32, f32);
const WHITE: Col = (0.98, 1.0, 1.0);
/// Waveform ribbons between the pet and the Stop button.
const BARS: usize = 5;
/// Bell-shaped envelope: centre ribbon is tallest.
const BAR_ENV: [f32; BARS] = [0.58, 0.82, 1.0, 0.82, 0.58];

// Freeze model, edge, and hit targets until the interaction finishes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Dock {
    size: i32,
    pet: Option<usize>,
    edge: HandleEdge,
}

#[derive(Clone, Copy)]
struct DockMetrics {
    k: f32,
    pet_reach: f32,
    bar_half_thick: f32,
    bar_pitch: f32,
    bar_min_half_len: f32,
    bar_max_add: f32,
    bars_start: f32,
    btn_r: f32,
    stop_center: f32,
    cancel_center: f32,
    idle_btn_center: f32,
    edge_pad: f32,
    half_extent: i32,
    thick: i32,
}

// ---------------------------------------------------------------------------
// Small paint helpers (all coordinates are supersampled px; `u = k * ss`).
// ---------------------------------------------------------------------------

fn paint(cell: &mut [f32; 4], c: Col, a: f32) {
    let a = a.clamp(0.0, 1.0);
    if a > 0.002 {
        blend_pm(cell, c.0, c.1, c.2, a);
    }
}

/// Anti-aliased coverage from a signed distance measured in supersampled px.
fn cov(sd: f32) -> f32 {
    (0.5 - sd).clamp(0.0, 1.0)
}

fn phase(t: f32, rate: f32) -> f32 {
    (t * rate).rem_euclid(1.0)
}

/// Local (screen-oriented) coordinates relative to a control `off` px along the dock axis.
fn local(vert: bool, x: f32, y: f32, off: f32) -> (f32, f32) {
    if vert {
        (x, y - off)
    } else {
        (x - off, y)
    }
}

/// Everything that makes the controls one design language: glass, rim, catchlight, accent.
#[derive(Clone, Copy)]
struct Look {
    aura: AuraPalette,
    dark: bool,
    ss: f32,
    k: f32,
}

impl Look {
    fn u(self) -> f32 {
        self.k * self.ss
    }

    /// Ink that stays readable on top of the accent-filled hero surfaces.
    fn on_accent(self) -> Col {
        if self.dark {
            (0.03, 0.06, 0.10)
        } else {
            (1.0, 1.0, 1.0)
        }
    }

    /// Accent gradient (top -> bottom) pulled entirely from the pet's aura.
    fn hero(self, v: f32) -> Col {
        mix_rgb(
            mix_rgb(self.aura.primary, self.aura.rim_tint, 0.14),
            self.aura.secondary,
            v * 0.42,
        )
    }

    /// Frosted, tactile glass surface. `sdf` gives the signed distance of the shape
    /// (negative inside), `ext` its half extents, `accent` 0 = neutral glass, 1 = hero fill.
    fn glass(
        self,
        cell: &mut [f32; 4],
        lx: f32,
        ly: f32,
        ext: (f32, f32),
        accent: f32,
        sdf: impl Fn(f32, f32) -> f32,
    ) {
        let (ss, a, u) = (self.ss, self.aura, self.u());
        let sd = sdf(lx, ly);
        let pad = 8.0 * u;
        if sd > pad {
            return;
        }
        // Calm lift shadow — secondary neutral buttons stay quieter than the pet.
        let shadow_gain = if accent > 0.5 { 0.36 } else { 0.20 };
        let sh = (1.0 - sdf(lx, ly - 1.4 * u).max(0.0) / pad)
            .clamp(0.0, 1.0)
            .powi(2);
        paint(
            cell,
            (a.shadow.0, a.shadow.1, a.shadow.2),
            sh * a.shadow.3 * shadow_gain,
        );
        let c = cov(sd);
        if c <= 0.0 {
            return;
        }
        let v = (ly / ext.1 * 0.5 + 0.5).clamp(0.0, 1.0);
        let base = (a.body.0, a.body.1, a.body.2);
        let (top, bot) = if self.dark {
            (
                mix_rgb(base, a.primary, 0.16),
                mix_rgb(base, (0.0, 0.0, 0.0), 0.26),
            )
        } else {
            (mix_rgb(base, WHITE, 0.48), mix_rgb(base, a.secondary, 0.08))
        };
        let fill = mix_rgb(mix_rgb(top, bot, v), self.hero(v), accent);
        paint(cell, fill, c * 0.96);
        // Subtle inner tint (secondary controls stay flat and calm).
        paint(
            cell,
            a.primary,
            c * ((v - 0.55) / 0.45).clamp(0.0, 1.0).powi(2) * 0.06 * (1.0 - accent),
        );
        // Restrained directional gloss so the pet remains the clear visual anchor.
        let e = (lx / (0.74 * ext.0)).hypot((ly + 0.48 * ext.1) / (0.34 * ext.1));
        let gloss_gain = if accent > 0.5 { 0.62 } else { 0.34 };
        paint(
            cell,
            WHITE,
            c * (1.0 - e).clamp(0.0, 1.0).powi(2) * a.sheen_alpha * gloss_gain,
        );
        // Soft upper catchlight crescent hugging the rim.
        let cl = (1.0 - (sd + 1.8 * ss).abs() / (0.9 * ss)).clamp(0.0, 1.0) * (1.0 - v).powi(2);
        let cl_gain = if accent > 0.5 { 0.34 } else { 0.18 };
        paint(cell, WHITE, cl * (a.sheen_alpha * 1.4).min(cl_gain));
        // Razor-thin hairline rim.
        let rim = (1.0 - (sd + 0.5 * ss).abs() / (0.8 * ss)).clamp(0.0, 1.0);
        let rc = mix_rgb(a.rim_tint, (a.border.0, a.border.1, a.border.2), v);
        let rim_gain = if accent > 0.5 { 0.52 } else { 0.38 };
        paint(cell, rc, rim * (rim_gain - 0.12 * v));
    }

    /// Expanding ring used for the "listening" ripple and Done/Error pulses.
    fn ripple(self, cell: &mut [f32; 4], d: f32, base: f32, travel: f32, ph: f32, amp: f32) {
        let ring = (1.0 - (d - (base + travel * ph)).abs() / (1.2 * self.u())).clamp(0.0, 1.0);
        paint(cell, self.aura.primary, ring * (1.0 - ph).powi(2) * amp);
    }

    /// Idle docked indicator: frosted capsule with a glowing aura-gradient core.
    fn strip(self, cell: &mut [f32; 4], depth: f32, along: f32) {
        let (a, u, ss) = (self.aura, self.u(), self.ss);
        let (half_len, half_th, c_depth) = (26.0 * u, 3.0 * u, 5.4 * u);
        let sdf =
            |al: f32, de: f32| sd_rounded_rect(al, de, 0.0, c_depth, half_len, half_th, half_th);
        let sd = sdf(along, depth);
        let sh = (1.0 - sdf(along, depth - 1.2 * u).max(0.0) / (3.0 * u))
            .clamp(0.0, 1.0)
            .powi(2);
        paint(
            cell,
            (a.shadow.0, a.shadow.1, a.shadow.2),
            sh * a.shadow.3 * 0.45,
        );
        let c = cov(sd);
        if c <= 0.0 {
            return;
        }
        let v = ((depth - (c_depth - half_th)) / (2.0 * half_th)).clamp(0.0, 1.0);
        let base = (a.body.0, a.body.1, a.body.2);
        let top = if self.dark {
            mix_rgb(base, a.primary, 0.14)
        } else {
            mix_rgb(base, WHITE, 0.5)
        };
        paint(cell, mix_rgb(top, base, v), c * a.body.3);
        paint(
            cell,
            WHITE,
            c * (1.0 - (along.abs() / half_len)).clamp(0.0, 1.0)
                * (1.0 - v).powi(2)
                * a.sheen_alpha
                * 0.5,
        );
        let core = sd_rounded_rect(along, depth, 0.0, c_depth, 11.0 * u, 0.95 * u, 0.95 * u);
        let col = mix_rgb(a.primary, a.secondary, (along.abs() / (11.0 * u)).min(1.0));
        paint(
            cell,
            a.primary,
            c * (1.0 - core.max(0.0) / (3.2 * u)).clamp(0.0, 1.0).powi(2) * 0.30,
        );
        paint(cell, col, cov(core));
        let rim = (1.0 - (sd + 0.45 * ss).abs() / (0.7 * ss)).clamp(0.0, 1.0);
        paint(
            cell,
            (a.border.0, a.border.1, a.border.2),
            rim * a.border.3 * 0.55,
        );
    }

    /// Sliders (mode switcher): two hairlines with ring knobs, one filled with the aura.
    fn icon_sliders(self, cell: &mut [f32; 4], lx: f32, ly: f32) {
        let (a, u) = (self.aura, self.u());
        let k1 = (lx - 3.0 * u).hypot(ly + 4.0 * u);
        let k2 = (lx + 3.0 * u).hypot(ly - 4.0 * u);
        let l1 = point_to_seg(lx, ly, -7.4 * u, -4.0 * u, 7.4 * u, -4.0 * u) - 0.78 * u;
        let l2 = point_to_seg(lx, ly, -7.4 * u, 4.0 * u, 7.4 * u, 4.0 * u) - 0.78 * u;
        let lines = l1.max(3.9 * u - k1).min(l2.max(3.9 * u - k2));
        let rings = ((k1 - 2.7 * u).abs() - 0.8 * u).min((k2 - 2.7 * u).abs() - 0.8 * u);
        paint(cell, a.ink, cov(lines.min(rings)) * 0.95);
        paint(cell, a.primary, cov(k1.min(k2) - 1.6 * u));
    }

    /// Dashboard: 2x2 rounded tiles, the top-left one carries the aura accent.
    fn icon_grid(self, cell: &mut [f32; 4], lx: f32, ly: f32) {
        let (a, u) = (self.aura, self.u());
        let q = sd_rounded_rect(
            lx.abs(),
            ly.abs(),
            3.8 * u,
            3.8 * u,
            2.5 * u,
            2.5 * u,
            0.9 * u,
        );
        let col = if lx < 0.0 && ly < 0.0 {
            a.primary
        } else {
            a.ink
        };
        paint(cell, col, cov(q) * 0.94);
    }
}

impl Dock {
    pub(super) fn current(style: HandleStyle, edge: HandleEdge) -> Option<Self> {
        if style != HandleStyle::Bump {
            return None;
        }
        let raw_size = i32::from(PET_SIZE.load(Ordering::Relaxed));
        // Classic (petSize == 0) shares the exact same Dock geometry & controls with the app icon.
        Some(Self {
            size: if raw_size > 0 { raw_size } else { 56 },
            pet: (raw_size > 0).then(crate::pets::active),
            edge,
        })
    }

    fn has_side_bars(self) -> bool {
        self.pet.is_none()
    }

    fn metrics(self) -> DockMetrics {
        let size = self.size as f32;
        let k = (size / 76.0).clamp(0.76, 1.45);
        let vert = is_vertical_edge(self.edge);
        // Wings/headphones flare wider horizontally than ears/crown vertically.
        let pet_reach = (size * if vert { 0.46 } else { 0.56 }).round();
        let gap = (10.0 * k).round();
        let bar_half_thick = 1.55 * k;
        let bar_pitch = 7.6 * k;
        let bar_min_half_len = 5.0 * k;
        let bar_max_add = 11.5 * k;
        let bars_span = (BARS as f32 - 1.0) * bar_pitch + bar_half_thick * 2.0;
        let bars_start = pet_reach + gap;
        let btn_r = (16.0 * k).round();
        let btn_gap = (8.0 * k).round();
        // Pet mode puts the living waveform behind the companion; Classic keeps the 5 side ribbons.
        let stop_center = if self.has_side_bars() {
            bars_start + bars_span + gap + btn_r
        } else {
            pet_reach + gap + btn_r
        };
        let cancel_center = stop_center + btn_r * 2.0 + btn_gap;
        let idle_btn_center = pet_reach + gap + btn_r;
        let edge_pad = if self.has_side_bars() {
            (14.0 * k).round()
        } else {
            (20.0 * k).round()
        };
        let half_extent = (cancel_center + btn_r + (10.0 * k).round()).ceil() as i32;
        let thick = (size + edge_pad * 2.0).ceil() as i32;
        DockMetrics {
            k,
            pet_reach,
            bar_half_thick,
            bar_pitch,
            bar_min_half_len,
            bar_max_add,
            bars_start,
            btn_r,
            stop_center,
            cancel_center,
            idle_btn_center,
            edge_pad,
            half_extent,
            thick,
        }
    }

    pub(super) fn dimensions(self) -> (i32, i32) {
        let m = self.metrics();
        let long = m.half_extent * 2;
        if is_vertical_edge(self.edge) {
            (m.thick, long)
        } else {
            (long, m.thick)
        }
    }

    /// Logical center of the companion in 1x window coordinates, plus its edge orientation.
    fn center_1x(self) -> (i32, i32) {
        let (width, height) = self.dimensions();
        let pad = self.metrics().edge_pad.round() as i32;
        match self.edge {
            HandleEdge::Top => (width / 2, pad + self.size / 2),
            HandleEdge::Bottom => (width / 2, height - pad - self.size / 2),
            HandleEdge::Left => (pad + self.size / 2, height / 2),
            HandleEdge::Right => (width - pad - self.size / 2, height / 2),
        }
    }

    pub(super) fn is_switcher_hit(self, mode: OverlayMode, x: i32, y: i32) -> bool {
        if mode != OverlayMode::Idle {
            return false;
        }
        let m = self.metrics();
        let (cx, cy) = self.center_1x();
        let (along, perp) = if is_vertical_edge(self.edge) {
            (y - cy, x - cx)
        } else {
            (x - cx, y - cy)
        };
        let hit_r = m.btn_r.round() as i32 + 4;
        let off = m.idle_btn_center.round() as i32;
        along < 0 && {
            let px = along.abs() - off;
            px * px + perp * perp <= hit_r * hit_r
        }
    }

    pub(super) fn is_pet_face_hit(self, x: i32, y: i32) -> bool {
        let (cx, cy) = self.center_1x();
        let dx = x - cx;
        let dy = y - cy;
        let r = self.size / 2;
        dx * dx + dy * dy <= r * r
    }

    /// Align the menu with the pet, not the smaller button above it.
    pub(super) fn switcher_anchor_1x(self) -> (i32, i32) {
        self.center_1x()
    }

    /// Visual reach (1x px from pet center to outer wing/ear edge) + scaled chip metrics.
    pub(super) fn chip_layout(self) -> (i32, i32, i32, i32, f32) {
        let m = self.metrics();
        let reach = m.pet_reach.round() as i32;
        let gap = (10.0 * m.k).round() as i32;
        let chip_h = (32.0 * m.k).round() as i32;
        let chip_font = (14.5 * m.k).round() as i32;
        (reach, gap, chip_h, chip_font, m.k)
    }

    pub(super) fn action(self, mode: OverlayMode, x: i32, y: i32) -> Option<OverlayAction> {
        let m = self.metrics();
        let (cx, cy) = self.center_1x();
        let (width, height) = self.dimensions();
        let dx = x - cx;
        let dy = y - cy;
        let inside = |px: i32, py: i32, r: i32| px * px + py * py <= r * r;
        let face = inside(dx, dy, self.size / 2);
        let strip_h = (12.0 * m.k).round().max(12.0) as i32;
        let on_strip = match self.edge {
            HandleEdge::Top => y < strip_h,
            HandleEdge::Bottom => y >= height - strip_h,
            HandleEdge::Left => x < strip_h,
            HandleEdge::Right => x >= width - strip_h,
        };
        let (along, perp) = if is_vertical_edge(self.edge) {
            (dy, dx)
        } else {
            (dx, dy)
        };
        let hit_r = m.btn_r.round() as i32 + 3;
        let idle_off = m.idle_btn_center.round() as i32;
        let nav_hit = inside(along.abs() - idle_off, perp, hit_r + 1);
        let stop_offset = m.stop_center.round() as i32;
        let cancel_offset = m.cancel_center.round() as i32;
        match mode {
            OverlayMode::Idle if face => Some(OverlayAction::ToggleRecord),
            OverlayMode::Idle if on_strip => Some(OverlayAction::Navigate("studio")),
            OverlayMode::Idle if nav_hit && along > 0 => Some(OverlayAction::Navigate("studio")),
            OverlayMode::Recording if face || inside(along - stop_offset, perp, hit_r) => {
                Some(OverlayAction::StopRecord)
            }
            OverlayMode::Recording if inside(along - cancel_offset, perp, hit_r) => {
                Some(OverlayAction::CancelRecord)
            }
            _ => None,
        }
    }

    pub(super) fn render(
        self,
        mode: OverlayMode,
        t: f32,
        rms: f32,
        open: f32,
        dark_bg: bool,
    ) -> (i32, i32, Vec<u8>) {
        let m = self.metrics();
        let ss = SS as f32;
        let k = m.k;
        let u = k * ss;
        let (width, height) = self.dimensions();
        let w = width * SS;
        let h = height * SS;
        let mut buf = vec![[0.; 4]; (w * h) as usize];
        let r = self.size as f32;
        let (cx_1x, cy_1x) = self.center_1x();
        let cx = (cx_1x * SS) as f32;
        let cy = (cy_1x * SS) as f32;
        let vert = is_vertical_edge(self.edge);
        let idle = mode == OverlayMode::Idle;
        let recording = mode == OverlayMode::Recording;

        let aura = aura_for(self.pet, dark_bg);
        let look = Look {
            aura,
            dark: dark_bg,
            ss,
            k,
        };
        let on_accent = look.on_accent();
        let pulse = (rms * 3.).clamp(0., 1.);
        let breath = 0.5 + 0.5 * (t * 2.2).sin();
        let gain = if dark_bg { 1.0 } else { 0.7 };

        let idle_off_ss = m.idle_btn_center * ss;
        let btn_r_ss = m.btn_r * ss;
        let reach_ss = m.pet_reach * ss;
        let bars_start_ss = m.bars_start * ss;
        let bar_ht_ss = m.bar_half_thick * ss;
        let bar_pitch_ss = m.bar_pitch * ss;
        let stop_ss = m.stop_center * ss;
        let cancel_ss = m.cancel_center * ss;
        let shadow_pad = 8.0 * u;
        let strip_zone = 12.0 * u;

        // Living voice ribbons: harmonic phase lag, calm breathing when silent,
        // fluid energy when speaking.
        let mut bar_half = [0.0f32; BARS];
        for (b, half) in bar_half.iter_mut().enumerate() {
            let ph = b as f32 * 0.85;
            let w1 = (t * 6.4 - ph).sin();
            let w2 = (t * 10.3 - ph * 1.7 + 1.3).sin();
            let wave = (0.62 * w1 + 0.38 * w2) * 0.5 + 0.5;
            let calm = 0.5 + 0.5 * (t * 2.0 - b as f32 * 0.6).sin();
            let energy = (0.14 + 0.12 * calm + pulse * (0.25 + 0.75 * wave)).clamp(0.0, 1.0);
            let env = BAR_ENV[b];
            *half = m.bar_min_half_len * ss * (0.8 + 0.2 * env) + m.bar_max_add * ss * energy * env;
        }
        let ph_stop = phase(t, 1.1);
        let ph_pet = phase(t, 0.65);
        let ph_shim = phase(t, 0.8);
        let ph_badge = phase(t, 1.3);

        for (i, cell) in buf.iter_mut().enumerate() {
            let px = (i as i32 % w) as f32 + 0.5;
            let py = (i as i32 / w) as f32 + 0.5;
            let x = px - cx;
            let y = py - cy;
            let (along, perp) = if vert { (y, x) } else { (x, y) };

            if idle {
                if along.abs() < idle_off_ss + btn_r_ss + 14. && perp.abs() < r * 0.72 {
                    paint(cell, WHITE, 0.006);
                }
                let strip_dist = match self.edge {
                    HandleEdge::Top => py,
                    HandleEdge::Bottom => h as f32 - py,
                    HandleEdge::Left => px,
                    HandleEdge::Right => w as f32 - px,
                };
                if strip_dist < strip_zone {
                    look.strip(cell, strip_dist, if vert { y } else { x });
                    continue;
                }
                let sgn = if along < 0.0 { -1.0 } else { 1.0 };
                let (lx, ly) = local(vert, x, y, sgn * idle_off_ss);
                if lx.hypot(ly) < btn_r_ss + shadow_pad {
                    look.glass(cell, lx, ly, (btn_r_ss, btn_r_ss), 0.0, |a, b| {
                        a.hypot(b) - btn_r_ss
                    });
                    if along < 0.0 {
                        look.icon_sliders(cell, lx, ly);
                    } else {
                        look.icon_grid(cell, lx, ly);
                    }
                }
            } else if recording {
                // Voice aura & harmonic wave-halo breathing behind the companion (no extra horizontal clutter).
                let hd = x.hypot(y);
                let halo_outer = if self.has_side_bars() {
                    reach_ss * 1.3
                } else {
                    reach_ss * 1.36
                };
                if hd < halo_outer {
                    let halo = (1.0
                        - ((hd - 0.42 * reach_ss).max(0.0) / (0.72 * reach_ss)).clamp(0.0, 1.0))
                    .powi(2);
                    paint(
                        cell,
                        aura.primary,
                        halo * (0.045 + 0.06 * breath + 0.18 * pulse) * gain,
                    );
                    if self.has_side_bars() {
                        look.ripple(
                            cell,
                            hd,
                            0.7 * reach_ss,
                            0.38 * reach_ss,
                            ph_pet,
                            0.20 * (0.35 + pulse) * gain,
                        );
                    } else {
                        // Organic undulating wave ring behind the pet reacting directly to voice level.
                        let ang = y.atan2(x);
                        let lobe1 = (ang * 4.0 + t * 5.2).sin();
                        let lobe2 = (ang * 6.0 - t * 3.8).sin();
                        let r_wave = reach_ss
                            * (0.86
                                + 0.05 * breath
                                + 0.10 * pulse
                                + (0.035 + 0.07 * pulse) * (0.6 * lobe1 + 0.4 * lobe2));
                        let rd = (hd - r_wave).abs();
                        let ring_col = mix_rgb(aura.primary, aura.secondary, 0.5 + 0.5 * lobe1);
                        paint(
                            cell,
                            ring_col,
                            (1.0 - rd / (3.4 * u)).clamp(0.0, 1.0).powi(2)
                                * (0.14 + 0.24 * pulse)
                                * gain,
                        );
                        paint(
                            cell,
                            mix_rgb(ring_col, aura.rim_tint, 0.3),
                            cov(rd - 0.9 * u) * (0.36 + 0.46 * pulse) * gain,
                        );
                        look.ripple(
                            cell,
                            hd,
                            0.78 * reach_ss,
                            0.42 * reach_ss,
                            ph_pet,
                            0.24 * (0.35 + pulse) * gain,
                        );
                    }
                }

                // Stop: hero accent glass with a heartbeat ripple.
                let (sx, sy) = local(vert, x, y, stop_ss);
                let sd = sx.hypot(sy);
                if sd < btn_r_ss + shadow_pad + 2.0 * u {
                    look.ripple(
                        cell,
                        sd,
                        btn_r_ss,
                        7.0 * u,
                        ph_stop,
                        0.45 * (0.5 + 0.5 * pulse),
                    );
                    look.glass(cell, sx, sy, (btn_r_ss, btn_r_ss), 1.0, |a, b| {
                        a.hypot(b) - btn_r_ss
                    });
                    let s = (4.4 + 0.5 * pulse) * u;
                    let sq = sd_rounded_rect(sx, sy, 0., 0., s, s, 1.4 * u);
                    paint(cell, on_accent, cov(sq));
                }
                // Cancel: neutral glass.
                let (qx, qy) = local(vert, x, y, cancel_ss);
                if qx.hypot(qy) < btn_r_ss + shadow_pad {
                    look.glass(cell, qx, qy, (btn_r_ss, btn_r_ss), 0.0, |a, b| {
                        a.hypot(b) - btn_r_ss
                    });
                    let xm = point_to_seg(qx.abs(), qy.abs(), 0., 0., 4.4 * u, 4.4 * u) - 0.85 * u;
                    paint(cell, aura.ink, cov(xm) * 0.95);
                }

                // Side waveform ribbons appear only in Classic mode (Pet mode uses the living wave-halo behind the pet).
                if self.has_side_bars() && along > reach_ss && along < stop_ss - btn_r_ss {
                    for (b, &half) in bar_half.iter().enumerate() {
                        let pos = bars_start_ss + bar_ht_ss + b as f32 * bar_pitch_ss;
                        let (across, line) = if vert { (y - pos, x) } else { (x - pos, y) };
                        if across.abs() > bar_ht_ss + 4.0 * u || line.abs() > half + 4.0 * u {
                            continue;
                        }
                        let tr = (line.abs() / half).min(1.0);
                        let ht = bar_ht_ss * (1.0 - 0.45 * tr * tr);
                        let sd = sd_rounded_rect(across, line, 0., 0., ht, half, ht);
                        let base =
                            mix_rgb(aura.secondary, aura.primary, b as f32 / (BARS - 1) as f32);
                        let col = mix_rgb(
                            mix_rgb(base, aura.rim_tint, 0.2 * (1.0 - tr)),
                            aura.secondary,
                            tr * 0.55,
                        );
                        if sd > 0.0 {
                            paint(
                                cell,
                                col,
                                (1.0 - sd / (3.5 * u)).clamp(0.0, 1.0).powi(2)
                                    * (0.10 + 0.16 * pulse),
                            );
                        }
                        let c = cov(sd);
                        paint(cell, col, c);
                        let hl =
                            (1.0 - ((across / ht.max(0.01)) + 0.5).abs() * 1.6).clamp(0.0, 1.0);
                        paint(cell, WHITE, c * hl * 0.45 * (1.0 - tr * 0.7));
                    }
                }
            } else if mode == OverlayMode::Done {
                let (bx, by) = local(vert, x, y, stop_ss);
                let (hw, hh) = (25.0 * u, 13.5 * u);
                if bx.abs() < hw + shadow_pad && by.abs() < hh + shadow_pad {
                    let sdf = |a: f32, b: f32| sd_rounded_rect(a, b, 0., 0., hw, hh, hh);
                    look.ripple(cell, sdf(bx, by), 0.0, 6.0 * u, ph_badge, 0.35);
                    look.glass(cell, bx, by, (hw, hh), 1.0, sdf);
                    let band = (1.0 - (bx - (-1.3 + 2.6 * ph_shim) * hw).abs() / (0.45 * hw))
                        .clamp(0.0, 1.0)
                        .powi(2);
                    paint(cell, WHITE, cov(sdf(bx, by)) * band * 0.30);
                    let c1 = point_to_seg(bx, by, -5.2 * u, 0.4 * u, -1.8 * u, 3.8 * u);
                    let c2 = point_to_seg(bx, by, -1.8 * u, 3.8 * u, 5.4 * u, -3.6 * u);
                    paint(cell, on_accent, cov(c1.min(c2) - 1.05 * u));
                }
            } else if mode == OverlayMode::Error {
                let (ex, ey) = local(vert, x, y, stop_ss);
                let d = ex.hypot(ey);
                if d < btn_r_ss + shadow_pad + 2.0 * u {
                    look.ripple(cell, d, btn_r_ss, 8.0 * u, ph_stop, 0.55);
                    look.glass(cell, ex, ey, (btn_r_ss, btn_r_ss), 1.0, |a, b| {
                        a.hypot(b) - btn_r_ss
                    });
                    let stem = point_to_seg(ex, ey, 0., -6.0 * u, 0., 1.4 * u) - 1.0 * u;
                    let dot = ex.hypot(ey - 5.0 * u) - 1.25 * u;
                    paint(cell, on_accent, cov(stem.min(dot)));
                }
            }
        }

        if let Some(pet_id) = self.pet {
            crate::companion::draw(
                &mut buf,
                w as usize,
                [cx, cy + 0.06 * r],
                r * 0.76,
                pet_id,
                t,
                mode,
            );
        } else {
            let disc_r = r * 0.74;
            for (i, cell) in buf.iter_mut().enumerate() {
                let lx = (i as i32 % w) as f32 + 0.5 - cx;
                let ly = (i as i32 / w) as f32 + 0.5 - cy;
                if lx.hypot(ly) < disc_r + shadow_pad {
                    look.glass(cell, lx, ly, (disc_r, disc_r), 0.0, |a, b| {
                        a.hypot(b) - disc_r
                    });
                }
            }
            blit_glyph_ss(&mut buf, w, h, cx, cy, r * 0.92);
            if mode == OverlayMode::Refining {
                // Comet ring: gradient tail, bright glowing head, faint track.
                let ring_r = disc_r + 5.0 * u;
                let head = (t * 4.6 + 0.7 * (t * 1.7).sin()).rem_euclid(std::f32::consts::TAU);
                let (hx, hy) = (ring_r * head.cos(), ring_r * head.sin());
                for (i, cell) in buf.iter_mut().enumerate() {
                    let dx = (i as i32 % w) as f32 + 0.5 - cx;
                    let dy = (i as i32 / w) as f32 + 0.5 - cy;
                    let rd = (dx.hypot(dy) - ring_r).abs();
                    if rd > 5.0 * u {
                        continue;
                    }
                    paint(cell, aura.primary, cov(rd - 0.8 * u) * 0.14);
                    let behind = (head - dy.atan2(dx)).rem_euclid(std::f32::consts::TAU);
                    if behind < 2.9 {
                        let f = (1.0 - behind / 2.9).powi(2);
                        let col = mix_rgb(aura.secondary, aura.primary, f);
                        paint(cell, col, cov(rd - (0.7 + 0.6 * f) * u) * f);
                    }
                    let hd = (dx - hx).hypot(dy - hy);
                    paint(
                        cell,
                        aura.primary,
                        (1.0 - hd / (4.5 * u)).clamp(0.0, 1.0).powi(2) * 0.55,
                    );
                    paint(cell, aura.rim_tint, cov(hd - 1.7 * u));
                }
            }
        }

        if idle {
            let strip_px = strip_zone.round() as i32;
            for (i, cell) in buf.iter_mut().enumerate() {
                let px = i as i32 % w;
                let py = i as i32 / w;
                let in_strip = match self.edge {
                    HandleEdge::Top => py < strip_px,
                    HandleEdge::Bottom => py >= h - strip_px,
                    HandleEdge::Left => px < strip_px,
                    HandleEdge::Right => px >= w - strip_px,
                };
                if !in_strip {
                    for v in cell {
                        *v *= open;
                    }
                }
            }
        }
        downsample(&buf, width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use OverlayMode::*;

    #[test]
    fn fixed_dock_through_dictation_all_edges() {
        let edges = [
            HandleEdge::Top,
            HandleEdge::Bottom,
            HandleEdge::Left,
            HandleEdge::Right,
        ];
        for edge in edges {
            for size in [56, 76, 88, 104] {
                for pet in [Some(2), None] {
                    let dock = Dock { size, pet, edge };
                    let m = dock.metrics();
                    let (w_exp, h_exp) = dock.dimensions();
                    let (cx, cy) = dock.center_1x();
                    assert_eq!(dock.switcher_anchor_1x(), (cx, cy));
                    assert!(matches!(
                        dock.action(Idle, cx, cy),
                        Some(OverlayAction::ToggleRecord)
                    ));
                    assert!(matches!(
                        dock.action(Recording, cx, cy),
                        Some(OverlayAction::StopRecord)
                    ));
                    let stop_off = m.stop_center.round() as i32;
                    let cancel_off = m.cancel_center.round() as i32;
                    let idle_off = m.idle_btn_center.round() as i32;
                    let (
                        stop_x,
                        stop_y,
                        cancel_x,
                        cancel_y,
                        switcher_x,
                        switcher_y,
                        dash_x,
                        dash_y,
                    ) = if is_vertical_edge(edge) {
                        (
                            cx,
                            cy + stop_off,
                            cx,
                            cy + cancel_off,
                            cx,
                            cy - idle_off,
                            cx,
                            cy + idle_off,
                        )
                    } else {
                        (
                            cx + stop_off,
                            cy,
                            cx + cancel_off,
                            cy,
                            cx - idle_off,
                            cy,
                            cx + idle_off,
                            cy,
                        )
                    };
                    assert!(matches!(
                        dock.action(Recording, stop_x, stop_y),
                        Some(OverlayAction::StopRecord)
                    ));
                    assert!(matches!(
                        dock.action(Recording, cancel_x, cancel_y),
                        Some(OverlayAction::CancelRecord)
                    ));
                    assert!(dock.is_switcher_hit(Idle, switcher_x, switcher_y));
                    assert!(!dock.is_switcher_hit(Idle, dash_x, dash_y));
                    assert!(dock.action(Idle, switcher_x, switcher_y).is_none());
                    assert!(matches!(
                        dock.action(Idle, dash_x, dash_y),
                        Some(OverlayAction::Navigate("studio"))
                    ));
                    assert!(dock.action(Refining, cx, cy).is_none());

                    for mode in [Idle, Recording, Refining, Done, Error] {
                        let (w, h, a) = dock.render(mode, 0., 0., 1., true);
                        assert_eq!((w, h), (w_exp, h_exp));
                        let (_, _, b) = dock.render(mode, 0.5, 0.3, 1., true);
                        if mode == Idle {
                            // Idle stays static so the window can cache it.
                            assert_eq!(a, b);
                        } else if matches!(mode, Recording | Refining) {
                            assert_ne!(a, b);
                        }
                        // Both themes render at identical size.
                        let (lw, lh, _) = dock.render(mode, 0.2, 0.2, 1., false);
                        assert_eq!((lw, lh), (w_exp, h_exp));
                    }
                }
            }
        }
    }

    #[test]
    fn waveform_fits_between_pet_and_stop_and_inside_window() {
        for edge in [
            HandleEdge::Top,
            HandleEdge::Bottom,
            HandleEdge::Left,
            HandleEdge::Right,
        ] {
            for size in [56, 76, 88, 104] {
                let mc = Dock {
                    size,
                    pet: None,
                    edge,
                }
                .metrics();
                let span = (BARS as f32 - 1.0) * mc.bar_pitch + mc.bar_half_thick * 2.0;
                assert!(mc.bars_start + span <= mc.stop_center - mc.btn_r);
                assert!(
                    mc.bar_min_half_len + mc.bar_max_add
                        <= mc.thick as f32 / 2.0 - mc.edge_pad * 0.5
                );
                assert!(mc.cancel_center + mc.btn_r < mc.half_extent as f32);

                let mp = Dock {
                    size,
                    pet: Some(3),
                    edge,
                }
                .metrics();
                assert!(mp.stop_center < mc.stop_center);
                assert!(mp.cancel_center + mp.btn_r < mp.half_extent as f32);
            }
        }
    }

    #[test]
    #[ignore = "writes real 1:1 HUD previews for visual inspection"]
    fn dump_scaled_hud_previews() {
        let out_dir = std::env::temp_dir().join("decibeat-hud-qa");
        std::fs::create_dir_all(&out_dir).unwrap();
        let save = |name: &str, w: i32, h: i32, bgra: &[u8], bg: [f32; 3]| {
            let mut data = format!("P6\n{w} {h}\n255\n").into_bytes();
            for px in bgra.as_chunks::<4>().0 {
                let a = px[3] as f32 / 255.0;
                let inv = 1.0 - a;
                data.push((px[2] as f32 + bg[0] * inv).clamp(0.0, 255.0) as u8);
                data.push((px[1] as f32 + bg[1] * inv).clamp(0.0, 255.0) as u8);
                data.push((px[0] as f32 + bg[2] * inv).clamp(0.0, 255.0) as u8);
            }
            std::fs::write(out_dir.join(name), data).unwrap();
        };
        for (theme, dark, bg) in [
            ("dark", true, [18.0, 18.0, 26.0]),
            ("light", false, [245.0, 247.0, 250.0]),
        ] {
            for (label, size, edge, pet) in [
                ("xl_top", 104, HandleEdge::Top, Some(3)),
                ("med_top", 76, HandleEdge::Top, Some(0)),
                ("xl_right", 104, HandleEdge::Right, Some(3)),
                ("small_top", 56, HandleEdge::Top, None),
            ] {
                let d = Dock { size, pet, edge };
                for (mname, mode) in [
                    ("idle", Idle),
                    ("rec", Recording),
                    ("done", Done),
                    ("err", Error),
                ] {
                    let (w, h, px) = d.render(mode, 0.35, 0.65, 1.0, dark);
                    save(&format!("dock_{label}_{mname}_{theme}.ppm"), w, h, &px, bg);
                }
                let (_, _, ch, _, k) = d.chip_layout();
                let cw = (114.0 * k).round() as i32;
                let (cpx, _) = render_hud_chip_backdrop(cw, ch, dark, pet, (0.28, 0.64, 0.98), k);
                save(&format!("chip_{label}_{theme}.ppm"), cw, ch, &cpx, bg);
            }
        }
    }
}
