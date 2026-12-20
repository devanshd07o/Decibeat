use super::super::{OverlayAction, OverlayMode, PET_SIZE};
use super::palette::aura_for;
use super::render::*;
use crate::settings::{HandleEdge, HandleStyle};
use std::sync::atomic::Ordering;

// Freeze model, edge, and hit targets until the interaction finishes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Dock {
    size: i32,
    pet: Option<usize>,
    edge: HandleEdge,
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

    pub(super) fn dimensions(self) -> (i32, i32) {
        if is_vertical_edge(self.edge) {
            (self.size + 20, self.size + 112)
        } else {
            (self.size + 112, self.size + 20)
        }
    }

    /// Logical center of the companion in 1x window coordinates, plus its edge orientation.
    fn center_1x(self) -> (i32, i32) {
        let (width, height) = self.dimensions();
        match self.edge {
            HandleEdge::Top => (width / 2, 16 + self.size / 2),
            HandleEdge::Bottom => (width / 2, height - 16 - self.size / 2),
            HandleEdge::Left => (16 + self.size / 2, height / 2),
            HandleEdge::Right => (width - 16 - self.size / 2, height / 2),
        }
    }

    pub(super) fn is_switcher_hit(self, mode: OverlayMode, x: i32, y: i32) -> bool {
        if mode != OverlayMode::Idle {
            return false;
        }
        let (cx, cy) = self.center_1x();
        let (along, perp) = if is_vertical_edge(self.edge) {
            (y - cy, x - cx)
        } else {
            (x - cx, y - cy)
        };
        along < 0 && {
            let px = along.abs() - self.size / 2 - 29;
            px * px + perp * perp <= 19 * 19
        }
    }

    pub(super) fn switcher_anchor_1x(self) -> (i32, i32) {
        let (cx, cy) = self.center_1x();
        let offset = self.size / 2 + 29;
        if is_vertical_edge(self.edge) {
            (cx, cy - offset)
        } else {
            (cx - offset, cy)
        }
    }

    pub(super) fn action(self, mode: OverlayMode, x: i32, y: i32) -> Option<OverlayAction> {
        let (cx, cy) = self.center_1x();
        let (width, height) = self.dimensions();
        let dx = x - cx;
        let dy = y - cy;
        let inside = |px: i32, py: i32, r: i32| px * px + py * py <= r * r;
        let face = inside(dx, dy, self.size / 2);
        let on_strip = match self.edge {
            HandleEdge::Top => y < 12,
            HandleEdge::Bottom => y >= height - 12,
            HandleEdge::Left => x < 12,
            HandleEdge::Right => x >= width - 12,
        };
        let (along, perp) = if is_vertical_edge(self.edge) {
            (dy, dx)
        } else {
            (dx, dy)
        };
        let nav_hit = inside(along.abs() - self.size / 2 - 29, perp, 19);
        let stop_offset = self.size * 4 / 10 + 14;
        let cancel_offset = self.size * 4 / 10 + 39;
        match mode {
            OverlayMode::Idle if face => Some(OverlayAction::ToggleRecord),
            OverlayMode::Idle if on_strip => Some(OverlayAction::Navigate("studio")),
            OverlayMode::Idle if nav_hit && along > 0 => Some(OverlayAction::Navigate("studio")),
            OverlayMode::Recording if face || inside(along - stop_offset, perp, 12) => {
                Some(OverlayAction::StopRecord)
            }
            OverlayMode::Recording if inside(along - cancel_offset, perp, 12) => {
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
        let white = (0.98, 1., 1.);
        let teal = aura.primary;
        let ink = (0.07, 0.24, 0.26);
        let btn_fill = if dark_bg {
            (0.06, 0.11, 0.14)
        } else {
            (0.11, 0.20, 0.23)
        };
        let pulse = (rms * 3.).clamp(0., 1.);
        let stop_along = r * 0.80 + 28.;
        let cancel_along = r * 0.80 + 78.;

        for (i, cell) in buf.iter_mut().enumerate() {
            let px = (i as i32 % w) as f32 + 0.5;
            let py = (i as i32 / w) as f32 + 0.5;
            let x = px - cx;
            let y = py - cy;
            let (along, perp) = if vert { (y, x) } else { (x, y) };
            let mut paint = |c: (f32, f32, f32), a: f32| blend_pm(cell, c.0, c.1, c.2, a);

            if idle {
                if along.abs() < 87. || perp.abs() < 38. {
                    paint(white, 0.006);
                }
                let strip_dist = match self.edge {
                    HandleEdge::Top => py,
                    HandleEdge::Bottom => h as f32 - py,
                    HandleEdge::Left => px,
                    HandleEdge::Right => w as f32 - px,
                };
                if strip_dist < 24. {
                    let (sx, sy, shw, shh, cw, ch) = if vert {
                        (strip_dist, y, 8.5, 98., 2.8, 42.)
                    } else {
                        (x, strip_dist, 98., 8.5, 42., 2.8)
                    };
                    let (cx_s, cy_s) = if vert { (10., 0.) } else { (0., 10.) };
                    let d = sd_rounded_rect(sx, sy, cx_s, cy_s, shw, shh, 8.5);
                    paint(
                        (aura.body.0, aura.body.1, aura.body.2),
                        (1. - d) * aura.body.3,
                    );
                    paint(teal, 1. - sd_rounded_rect(sx, sy, cx_s, cy_s, cw, ch, 2.8));
                    continue;
                }
                let da = along.abs() - r - 58.;
                let d = da.hypot(perp);
                if d < 46. {
                    paint((0., 0., 0.), (1. - d / 46.).max(0.) * 0.24);
                    let side_bg = if dark_bg {
                        (0.07, 0.12, 0.15)
                    } else {
                        (0.96, 0.98, 0.99)
                    };
                    let side_fg = if dark_bg { (0.90, 0.95, 0.97) } else { ink };
                    paint(side_bg, 37. - d);
                    let (lx, ly) = if vert { (perp, da) } else { (da, perp) };
                    let line = if along < 0. {
                        // Left button: minimal sliders/switcher icon
                        let top_line = point_to_seg(lx, ly, -12., -6., 12., -6.);
                        let bot_line = point_to_seg(lx, ly, -12., 6., 12., 6.);
                        let top_knob = (lx - 5.).hypot(ly + 6.) - 3.6;
                        let bot_knob = (lx + 5.).hypot(ly - 6.) - 3.6;
                        top_line.min(bot_line).min(top_knob).min(bot_knob)
                    } else {
                        // Right button: Dashboard 4-square grid icon
                        sd_rounded_rect(lx.abs(), ly.abs(), 8., 8., 5.8, 5.8, 2.5).abs()
                    };
                    paint(side_fg, 2.1 - line);
                }
            } else if recording {
                // Borderless Stop button positioned cleanly beside the pet (never overlapping it).
                let sd = (along - stop_along).hypot(perp);
                if sd < 26. {
                    paint((0., 0., 0.), (1. - sd / 26.).max(0.) * 0.22);
                    paint(btn_fill, 20. - sd);
                    let sq = sd_rounded_rect(along - stop_along, perp, 0., 0., 5.5, 5.5, 1.8);
                    paint(white, 2.1 - sq);
                }
                // Borderless Cancel (X) button next to Stop.
                let cd = (along - cancel_along).hypot(perp);
                if cd < 26. {
                    paint((0., 0., 0.), (1. - cd / 26.).max(0.) * 0.22);
                    paint(btn_fill, 20. - cd);
                    let x_mark =
                        point_to_seg((along - cancel_along).abs(), perp.abs(), 0., 0., 6.8, 6.8);
                    paint(white, 2.1 - x_mark);
                }
            }
            if recording && along < -r {
                for b in 0..3 {
                    let wave = (t * 7. + b as f32 * 1.7).sin();
                    let bar_len = 9. + wave * 4. + pulse * 16.;
                    let bar = if vert {
                        sd_rounded_rect(x, y, 0., -r - 17. - b as f32 * 10., bar_len, 3., 3.)
                    } else {
                        sd_rounded_rect(x, y, -r - 17. - b as f32 * 10., 0., 3., bar_len, 3.)
                    };
                    paint(teal, 1. - bar);
                }
            }
            if mode == OverlayMode::Done {
                let (u, v) = if self.edge == HandleEdge::Right {
                    (x + r + 44., y + 22.)
                } else {
                    (x - r - 44., y + 22.)
                };
                let (u, v) = if vert { (x, y + r + 26.) } else { (u, v) };
                let pill = sd_rounded_rect(u, v, 0., 0., 47., 23., 18.);
                paint(teal, 1. - pill);
                if u.abs() < 38. && v.abs() < 14. {
                    let stroke = |a, b, c, d| point_to_seg(u, v, a, b, c, d);
                    let dist = [
                        stroke(-34., -9., -27., 0.),
                        stroke(-20., -9., -27., 0.),
                        stroke(-27., 0., -27., 9.),
                        stroke(-13., -9., -13., 9.),
                        stroke(-13., -9., -2., -9.),
                        stroke(-13., 0., -4., 0.),
                        stroke(-13., 9., -2., 9.),
                        stroke(18., -9., 6., -9.),
                        stroke(6., -9., 6., 0.),
                        stroke(6., 0., 18., 0.),
                        stroke(18., 0., 18., 9.),
                        stroke(18., 9., 6., 9.),
                        stroke(29., -9., 29., 2.),
                        (u - 29.).hypot(v - 9.),
                    ]
                    .into_iter()
                    .fold(f32::INFINITY, f32::min);
                    paint(white, 2.8 - dist);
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
            // Classic mode: clean borderless circular badge with the Decibeat Voice-to-Nib icon.
            let disc_r = r * 0.74;
            let disc_bg = if dark_bg {
                (0.06, 0.11, 0.14)
            } else {
                (0.96, 0.98, 0.99)
            };
            for (i, cell) in buf.iter_mut().enumerate() {
                let px = (i as i32 % w) as f32 + 0.5;
                let py = (i as i32 / w) as f32 + 0.5;
                let d = (px - cx).hypot(py - cy) - disc_r;
                if d < 10. {
                    blend_pm(cell, 0., 0., 0., (1. - d.max(0.) / 10.).max(0.) * 0.24);
                    blend_pm(cell, disc_bg.0, disc_bg.1, disc_bg.2, 1. - d);
                }
            }
            blit_glyph_ss(&mut buf, w, h, cx, cy, r * 0.92);
            if mode == OverlayMode::Refining {
                let ring_r = disc_r + 6.;
                let base_angle = t * 5.2;
                for (i, cell) in buf.iter_mut().enumerate() {
                    let px = (i as i32 % w) as f32 + 0.5;
                    let py = (i as i32 / w) as f32 + 0.5;
                    let dx = px - cx;
                    let dy = py - cy;
                    let ring = 1. - ((dx.hypot(dy) - ring_r).abs() / 3.2);
                    if ring <= 0. {
                        continue;
                    }
                    let ang = (dy.atan2(dx) - base_angle).rem_euclid(std::f32::consts::TAU);
                    if ang < 2.1 {
                        let fade = (ang / 2.1).sin();
                        blend_pm(cell, teal.0, teal.1, teal.2, ring * fade * 0.95);
                    }
                }
            }
        }

        if mode == OverlayMode::Error {
            for (i, cell) in buf.iter_mut().enumerate() {
                let x = (i as i32 % w) as f32 - cx;
                let y = (i as i32 / w) as f32 - cy;
                let (along, perp) = if vert { (y, x) } else { (x, y) };
                let d = (along - stop_along).hypot(perp);
                if d > 25. {
                    continue;
                }
                blend_pm(cell, 0., 0., 0., (1. - d / 25.).max(0.) * 0.22);
                blend_pm(cell, btn_fill.0, btn_fill.1, btn_fill.2, 20. - d);
                let mark = point_to_seg(along - stop_along, perp, 0., -8., 0., 1.5)
                    .min((along - stop_along).hypot(perp - 7.5));
                blend_pm(cell, 1., 1., 1., 2.2 - mark);
            }
        } else if idle {
            // Keep the 12px (24px at 2x) docked strip fully opaque while fading the pet open.
            for (i, cell) in buf.iter_mut().enumerate() {
                let px = i as i32 % w;
                let py = i as i32 / w;
                let in_strip = match self.edge {
                    HandleEdge::Top => py < 24,
                    HandleEdge::Bottom => py >= h - 24,
                    HandleEdge::Left => px < 24,
                    HandleEdge::Right => px >= w - 24,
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
                    let (w_exp, h_exp) = dock.dimensions();
                    let (cx, cy) = dock.center_1x();
                    assert!(matches!(
                        dock.action(Idle, cx, cy),
                        Some(OverlayAction::ToggleRecord)
                    ));
                    assert!(matches!(
                        dock.action(Recording, cx, cy),
                        Some(OverlayAction::StopRecord)
                    ));
                    let stop_off = size * 4 / 10 + 14;
                    let cancel_off = size * 4 / 10 + 39;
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
                            27,
                            cx,
                            2 * cy - 27,
                        )
                    } else {
                        (
                            cx + stop_off,
                            cy,
                            cx + cancel_off,
                            cy,
                            27,
                            cy,
                            2 * cx - 27,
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
                            assert_eq!(a, b);
                        } else if matches!(mode, Recording | Refining) {
                            assert_ne!(a, b);
                        }
                    }
                }
            }
        }
    }
}
