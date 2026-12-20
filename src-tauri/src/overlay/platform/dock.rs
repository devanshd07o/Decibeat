use super::*;

// Freeze both the model and the hit targets until the interaction finishes.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Dock {
    size: i32,
    pet: usize,
}

impl Dock {
    pub(super) fn current(style: HandleStyle, edge: HandleEdge) -> Option<Self> {
        let size = i32::from(crate::overlay::PET_SIZE.load(Ordering::Relaxed));
        (style == HandleStyle::Bump && edge == HandleEdge::Top && size > 0).then(|| Self {
            size,
            pet: crate::pets::active(),
        })
    }

    pub(super) fn action(self, mode: OverlayMode, x: i32, y: i32) -> Option<OverlayAction> {
        let x = x - (self.size + 112) / 2;
        let y = y - 16 - self.size / 2;
        let inside = |dx: i32, dy: i32, r: i32| dx * dx + dy * dy <= r * r;
        let face = inside(x, y, self.size / 2);
        match mode {
            OverlayMode::Idle if face => Some(OverlayAction::ToggleRecord),
            OverlayMode::Idle if y < -self.size / 2 - 4 => Some(OverlayAction::Navigate("studio")),
            OverlayMode::Idle if inside(x.abs() - self.size / 2 - 29, y, 19) => Some(if x < 0 {
                OverlayAction::Navigate("studio")
            } else {
                OverlayAction::Navigate("archive")
            }),
            OverlayMode::Recording
                if face || inside(x - self.size * 33 / 100, y - self.size * 31 / 100, 12) =>
            {
                Some(OverlayAction::StopRecord)
            }
            OverlayMode::Recording if inside(x - self.size / 2 - 16, y, 13) => {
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
    ) -> (i32, i32, Vec<u8>) {
        let (width, height) = (self.size + 112, self.size + 20);
        let w = width * SS;
        let mut buf = vec![[0.; 4]; (w * height * SS) as usize];
        let r = self.size as f32;
        let cx = width as f32;
        let cy = r + 32.;
        let idle = mode == OverlayMode::Idle;
        let recording = mode == OverlayMode::Recording;

        let white = (0.98, 1., 1.);
        let teal = (0.02, 0.49, 0.50);
        let ink = (0.07, 0.24, 0.26);
        let pulse = (rms * 3.).clamp(0., 1.);
        for (i, cell) in buf.iter_mut().enumerate() {
            let x = (i as i32 % w) as f32 + 0.5 - cx;
            let y = (i as i32 / w) as f32 + 0.5 - cy;
            let mut paint = |c: (f32, f32, f32), a: f32| blend_pm(cell, c.0, c.1, c.2, a);
            if idle {
                // Keep a continuous hit area between the handle, face and controls.
                if x.abs() < 87. || y.abs() < 38. {
                    paint(white, 0.006);
                }
                if y + cy < 24. {
                    let d = sd_rounded_rect(x, y + cy, 0., 12., 86., 9., 9.);
                    paint((0.88, 0.95, 0.96), 1. - d);
                    paint(teal, 1. - sd_rounded_rect(x, y + cy, 0., 12., 32., 3., 3.));
                    continue;
                }
                let dx = x.abs() - r - 58.;
                let d = dx.hypot(y);
                if d < 48. {
                    paint(ink, (1. - d / 48.).max(0.) * 0.45);
                    paint(teal, 39. - d);
                    paint(white, 37. - d);
                    let line = if x < 0. {
                        sd_rounded_rect(dx.abs(), y.abs(), 8., 8., 5.8, 5.8, 2.5).abs()
                    } else {
                        (d - 14.)
                            .abs()
                            .min(point_to_seg(dx, y, 0., -8., 0., 0.))
                            .min(point_to_seg(dx, y, 0., 0., 7., 4.))
                    };
                    paint(ink, 2.1 - line);
                }
            } else if recording {
                let dx = x - r - 32.;
                let d = dx.hypot(y);
                if d < 27. {
                    paint(white, 27. - d);
                    paint(ink, 25. - d);
                    paint(white, 2.4 - point_to_seg(dx.abs(), y.abs(), 0., 0., 8., 8.));
                }
            }
            if recording && x < -r {
                for i in 0..3 {
                    let wave = (t * 7. + i as f32 * 1.7).sin();
                    let h = 9. + wave * 4. + pulse * 16.;
                    let bar = sd_rounded_rect(x, y, -r - 17. - i as f32 * 10., 0., 3., h, 3.);
                    paint(white, 2. - bar);
                    paint(teal, 1. - bar);
                }
            }
            if mode == OverlayMode::Done {
                // Small vector "YES!" beside the pet, only on a confirmed paste.
                let (u, v) = (x - r - 44., y + 22.);
                let pill = sd_rounded_rect(u, v, 0., 0., 47., 23., 18.);
                paint(white, 3. - pill);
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
        crate::companion::draw(
            &mut buf,
            w as usize,
            [cx, cy + 0.06 * r],
            r * 0.76,
            self.pet,
            t,
            mode,
        );
        if !idle {
            let finish = mode == OverlayMode::Error;
            if recording || finish {
                for (i, cell) in buf.iter_mut().enumerate() {
                    let x = (i as i32 % w) as f32 - cx - r * 0.66;
                    let y = (i as i32 / w) as f32 - cy - r * 0.62;
                    let d = x.hypot(y);
                    if d > 23. {
                        continue;
                    }
                    blend_pm(cell, 1., 1., 1., 23. - d);
                    blend_pm(cell, ink.0, ink.1, ink.2, 20. - d);
                    let mark = match mode {
                        OverlayMode::Error => {
                            point_to_seg(x, y, 0., -9., 0., 1.).min(x.hypot(y - 8.))
                        }
                        _ => sd_rounded_rect(x, y, 0., 0., 6., 6., 1.8),
                    };
                    blend_pm(cell, 1., 1., 1., 2.5 - mark);
                }
            }
        } else {
            for row in buf.chunks_mut(w as usize).skip(24) {
                for cell in row {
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
    fn fixed_dock_through_dictation() {
        for size in [56, 76, 88, 104] {
            let dock = Dock { size, pet: 2 };
            let (x, y) = (size / 2 + 56, size / 2 + 16);
            assert!(matches!(
                dock.action(Idle, x, y),
                Some(OverlayAction::ToggleRecord)
            ));
            assert!(matches!(
                dock.action(Recording, x, y),
                Some(OverlayAction::StopRecord)
            ));
            assert!(matches!(
                dock.action(Recording, x + size / 2 + 16, y),
                Some(OverlayAction::CancelRecord)
            ));
            assert!(matches!(
                dock.action(Idle, 27, y),
                Some(OverlayAction::Navigate("studio"))
            ));
            assert!(matches!(
                dock.action(Idle, 2 * x - 27, y),
                Some(OverlayAction::Navigate("archive"))
            ));
            assert!(dock.action(Refining, x, y).is_none());
            for mode in [Idle, Recording, Refining, Done, Error] {
                let (w, h, a) = dock.render(mode, 0., 0., 1.);
                assert_eq!((w, h), (size + 112, size + 20));
                let (_, _, b) = dock.render(mode, 0.5, 0.3, 1.);
                if mode == Idle {
                    assert_eq!(a, b)
                } else if matches!(mode, Recording | Refining) {
                    assert_ne!(a, b)
                }
            }
        }
    }
}
