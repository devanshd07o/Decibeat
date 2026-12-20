//! Orthographic 3D ellipsoids, depth tested into the overlay's BGRA surface.
pub fn draw(
    pixels: &mut [[f32; 4]],
    width: usize,
    center: [f32; 2],
    scale: f32,
    id: usize,
    t: f32,
    mode: crate::overlay::OverlayMode,
) {
    let mut depth = vec![f32::NEG_INFINITY; pixels.len()];
    use crate::overlay::OverlayMode::*;
    let [mut ox, mut oy] = center;
    let happy = mode == Done;
    let mut wink_right = false;
    let mut turn = if mode == Refining {
        t * std::f32::consts::TAU / 0.84
    } else {
        0.
    };
    if happy {
        // Unique celebration / laugh style per upgraded pet tier.
        match id {
            // Tempo: rhythmic double-hop + playful sway
            0 => {
                let s = (t * std::f32::consts::TAU / 0.44).sin();
                oy -= scale * 0.21 * s.abs();
                ox += scale * 0.05 * (t * std::f32::consts::TAU / 0.88).sin();
            }
            // Lyra: gentle twinkle spin + cute wink
            1 => {
                oy -= scale * 0.14 * (0.5 + 0.5 * (t * 6.0).sin());
                turn = 0.35 * (t * 7.0).sin();
                wink_right = true;
            }
            // Riff: bouncy rock-tilt laugh
            2 => {
                oy -= scale * 0.24 * (t * std::f32::consts::TAU / 0.38).sin().abs();
                turn = 0.28 * (t * 9.0).sin();
            }
            // Orion: crisp orbital bow
            3 => {
                oy -= scale * 0.12 * (t * 5.0).sin().abs();
                turn = (t * std::f32::consts::TAU / 0.90).sin() * 0.45;
            }
            // Zenith: regal slow levitation
            _ => {
                oy -= scale * (0.18 + 0.08 * (t * 4.5).sin());
                turn = 0.18 * (t * 4.5).cos();
            }
        }
    }
    let (sin, cos) = turn.sin_cos();
    let height = pixels.len() / width;
    let mut orb = |[x, y, z]: [f32; 3], [a, b, c]: [f32; 3], angle: f32, color: u32| {
        let (s, k) = (angle * cos).sin_cos();
        let (x, z) = (x * cos + z * sin, z * cos - x * sin);
        let (a, c) = ((a * cos).hypot(c * sin), (a * sin).hypot(c * cos));
        let mx = ox + scale * x;
        let my = oy - scale * y;
        let r = scale * a.max(b);
        let channel = |n: u32| ((color >> n) & 255) as f32 / 255.0;
        let rgb = [channel(0), channel(8), channel(16)];
        for j in (my - r) as usize..((my + r).ceil() as usize).min(height) {
            for i in (mx - r) as usize..((mx + r).ceil() as usize).min(width) {
                let dx = (i as f32 + 0.5 - mx) / scale;
                let dy = (my - j as f32 - 0.5) / scale;
                let u = (dx * k + dy * s) / a;
                let v = (dy * k - dx * s) / b;
                let d = 1.0 - u * u - v * v;
                if d <= 0.0 {
                    continue;
                }
                let nz = d.sqrt();
                let front = z + nz * c;
                let p = j * width + i;
                if front < depth[p] {
                    continue;
                }
                depth[p] = front;
                let nx = u * k - v * s;
                let ny = u * s + v * k;
                let light = 0.66 + 0.39 * (-0.45 * nx + 0.64 * ny + 0.62 * nz).max(0.0);
                let gloss = 0.45 * (-0.25 * nx + 0.36 * ny + 0.898 * nz).max(0.0).powi(42)
                    + 0.12 * (1.0 - nz).powi(3);
                let [blue, green, red] = rgb.map(|v| (v * light + gloss).min(1.0));
                pixels[p] = [blue, green, red, 1.0];
            }
        }
    };
    let (fur, face, trim, pad) = [
        (0xffcd91, 0xffedd5, 0xff852b, 0xb64b26),
        (0x75e1c2, 0xe7fff0, 0x29bfa7, 0x065668),
        (0xff8742, 0xffe6b4, 0xfcc34d, 0x203454),
        (0x4485e1, 0xd3eeff, 0xb2efff, 0x2249a6),
        (0x9755d7, 0xf0d6ff, 0xffbf33, 0x48277a),
    ][id];
    let dark = 0x251c31;
    let blink = ((t % 3.1 - 1.5).abs() * 10.0).clamp(0.10, 1.0);
    orb([0., 0., 0.], [0.9, 0.77, 0.74], 0., fur);
    orb([0., -0.11, 0.21], [0.83, 0.61, 0.56], 0., face);
    for s in [-1., 1.] {
        let ear = match id {
            1 => 0.50,
            2 => 0.41,
            _ => 0.29,
        };
        orb([s * 0.54, 0.64, -0.08], [0.245, ear, 0.2], -s * 0.37, fur);
        orb(
            [s * 0.54, 0.65, 0.06],
            [0.15, ear * 0.72, 0.14],
            -s * 0.37,
            0xfa947f,
        );
        orb([s * 0.87, -0.03, 0.0], [0.21, 0.345, 0.32], s * 0.16, pad);
        orb(
            [s * 0.98, -0.03, 0.03],
            [0.145, 0.257, 0.27],
            s * 0.16,
            trim,
        );
        let eye_open = if wink_right && s > 0. { 0.14 } else { blink };
        orb(
            [s * 0.34, 0.02, 0.738],
            [0.11, 0.17 * eye_open, 0.075],
            0.,
            dark,
        );
        orb(
            [s * 0.34 - 0.031, 0.02 + 0.057 * eye_open, 0.809],
            [0.036, 0.041 * eye_open, 0.018],
            0.,
            0xffffff,
        );
        orb(
            [s * 0.53, -0.15, 0.67],
            [0.11, 0.048, 0.035],
            s * 0.12,
            0xff8883,
        );
        match id {
            1 => orb(
                [s * 0.11, 0.83, 0.26],
                [0.10, 0.2, 0.08],
                -s * 0.82,
                0x7cce33,
            ),
            2 => {
                orb([s * 0.30, 0.56, 0.52], [0.30, 0.20, 0.14], -s * 0.19, trim);
                orb(
                    [s * 0.30, 0.56, 0.58],
                    [0.245, 0.15, 0.13],
                    -s * 0.19,
                    0x234669,
                );
            }
            3 | 4 => {
                for n in [0., 1., 2.] {
                    orb(
                        [s * (0.76 + n * 0.064), 0.67 - n * 0.17, 0.25],
                        [0.105, 0.47 - n * 0.06, 0.16],
                        -s * 0.73,
                        trim,
                    );
                }
                orb([s * 0.36, 0.31, 0.71], [0.23, 0.048, 0.06], s * 0.29, pad);
            }
            _ => {}
        }
    }
    if id >= 3 {
        orb([0., 0.59, 0.52], [0.52, 0.11, 0.13], 0., trim);
        if id == 4 {
            for s in [-1., 0., 1.] {
                orb(
                    [0.31 * s, 0.82, 0.43],
                    [0.115, 0.35 - s.abs() * 0.11, 0.12],
                    -0.28 * s,
                    trim,
                );
            }
        }
        orb(
            [0., 0.62, 0.65],
            [0.12, 0.17, 0.09],
            0.,
            if happy && id == 4 {
                0xffdf5e
            } else if happy && id == 3 {
                0x6cfaff
            } else {
                0x19e9ef
            },
        );
    }
    if happy || mode == Recording {
        let h = if happy && id == 2 {
            0.125
        } else if happy && id == 4 {
            0.075
        } else if happy {
            0.098
        } else {
            0.05 + 0.023 * (t * 15.).sin()
        };
        orb([0., -0.191, 0.801], [0.128, h, 0.038], 0., dark);
        orb(
            [0., -0.19 - h * 0.56, 0.836],
            [0.079, h * 0.36, 0.016],
            0.,
            0xff8387,
        );
    }
    for i in -7..=7 {
        let x = i as f32 / 7.;
        orb(
            [
                x * if happy { 0.19 } else { 0.15 },
                -0.235 + if happy { 0.14 } else { 0.09 } * x * x,
                0.78,
            ],
            [0.026; 3],
            0.,
            dark,
        );
    }
}
