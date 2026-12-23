//! Adaptive pet-inspired jewel palettes for dark and light desktop backgrounds.
//! All colors are linear-friendly normalized RGB tuples `(r, g, b)` in `0.0..=1.0`.

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct AuraPalette {
    /// Primary filament start color.
    pub primary: (f32, f32, f32),
    /// Secondary filament end color.
    pub secondary: (f32, f32, f32),
    /// Crisp rim highlight accent.
    pub rim_tint: (f32, f32, f32),
    /// Capsule/bar translucent body fill `(r, g, b, alpha)`.
    pub body: (f32, f32, f32, f32),
    /// Subtle structural hairline border `(r, g, b, alpha)`.
    pub border: (f32, f32, f32, f32),
    /// Soft outer drop-shadow color `(r, g, b, alpha)`.
    pub shadow: (f32, f32, f32, f32),
    /// Top glass specular highlight alpha.
    pub sheen_alpha: f32,
    /// Secondary neutral ink for icons/crosses inside the bar.
    pub ink: (f32, f32, f32),
}

type Rgb = (f32, f32, f32);

struct AccentTriple {
    primary: Rgb,
    secondary: Rgb,
    rim_tint: Rgb,
}

const fn rgb(hex: u32) -> Rgb {
    (
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
    )
}

/// Returns the tuned accent pair for a pet or Classic (`None`).
fn accent_pair(pet_id: Option<usize>, dark_bg: bool) -> AccentTriple {
    let (primary, secondary, rim_tint) = match (pet_id, dark_bg) {
        // Tempo: warm sunset amber / peach
        (Some(0), true) => (rgb(0xffbe6b), rgb(0xff7b29), rgb(0xffdfb0)),
        (Some(0), false) => (rgb(0xe6731f), rgb(0xc24c14), rgb(0xffa454)),
        // Lyra: mint lagoon / emerald
        (Some(1), true) => (rgb(0x75e1c2), rgb(0x18c4b0), rgb(0xc6ffef)),
        (Some(1), false) => (rgb(0x0d8c7a), rgb(0x065f6d), rgb(0x28b8a4)),
        // Riff: solar coral / gold
        (Some(2), true) => (rgb(0xff9c54), rgb(0xffd15c), rgb(0xffe5b0)),
        (Some(2), false) => (rgb(0xdf651f), rgb(0xb86c08), rgb(0xf59e38)),
        // Orion: electric sapphire / ice cyan
        (Some(3), true) => (rgb(0x72c9ff), rgb(0x4485e1), rgb(0xc7ebff)),
        (Some(3), false) => (rgb(0x2360c2), rgb(0x18428e), rgb(0x4b93f0)),
        // Zenith: royal amethyst / gold
        (Some(4), true) => (rgb(0xc58aff), rgb(0xffbf33), rgb(0xebd4ff)),
        (Some(4), false) => (rgb(0x7239b5), rgb(0x4f2385), rgb(0xa36be0)),
        // Classic (petSize == 0) or fallback: Decibeat lagoon-teal / aqua
        (_, true) => (rgb(0x2bd4d4), rgb(0x38bdf8), rgb(0xb8f3ff)),
        (_, false) => (rgb(0x0d7c7b), rgb(0x0b7fa8), rgb(0x22a8a8)),
    };
    AccentTriple {
        primary,
        secondary,
        rim_tint,
    }
}

pub(super) fn aura_for(pet_id: Option<usize>, dark_bg: bool) -> AuraPalette {
    let AccentTriple {
        primary,
        secondary,
        rim_tint,
    } = accent_pair(pet_id, dark_bg);
    // Tint the whole control with the companion's coat, keeping dark ink on
    // light desktops and pale ink on dark desktops.
    let coat = rgb(match pet_id {
        Some(0) => 0xffb76a,
        Some(1) => 0x59d9b8,
        Some(2) => 0xff8742,
        Some(3) => 0x539fee,
        Some(4) => 0xb784f2,
        _ => 0x49c5c3,
    });
    let (r, g, b) = coat;
    if dark_bg {
        AuraPalette {
            primary,
            secondary,
            rim_tint,
            body: (0.035 + r * 0.24, 0.055 + g * 0.24, 0.08 + b * 0.24, 0.98),
            border: (r, g, b, 0.85),
            shadow: (0.0, 0.0, 0.0, 0.55),
            sheen_alpha: 0.16,
            ink: (0.97, 0.99, 1.0),
        }
    } else {
        AuraPalette {
            primary,
            secondary,
            rim_tint,
            body: (0.48 + r * 0.52, 0.48 + g * 0.52, 0.48 + b * 0.52, 0.98),
            border: (secondary.0, secondary.1, secondary.2, 0.82),
            shadow: (0.04, 0.10, 0.18, 0.42),
            sheen_alpha: 0.44,
            ink: (0.045, 0.09, 0.16),
        }
    }
}

/// Converts 0..=255 sRGB sample to perceptual luminance in 0..=255.
pub(super) fn luminance(r: u8, g: u8, b: u8) -> f32 {
    0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32
}

/// Applies hysteresis so mid-tone backgrounds never strobe between dark & light themes.
pub(super) fn next_dark_bg(current_dark: bool, avg_luma: f32) -> bool {
    if current_dark {
        avg_luma <= 142.0
    } else {
        avg_luma < 118.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pet_and_classic_palettes_are_distinct_and_adaptive() {
        let mut dark_pairs = Vec::new();
        for pet in [Some(0), Some(1), Some(2), Some(3), Some(4), None] {
            let dark = aura_for(pet, true);
            let light = aura_for(pet, false);
            assert_ne!(dark.primary, light.primary);
            assert_ne!(dark.body, light.body);
            assert!(!dark_pairs.contains(&dark.primary));
            dark_pairs.push(dark.primary);
        }
    }

    #[test]
    fn luminance_hysteresis_prevents_flicker() {
        assert!(next_dark_bg(false, 40.0));
        assert!(!next_dark_bg(false, 130.0));
        assert!(next_dark_bg(true, 130.0));
        assert!(!next_dark_bg(true, 190.0));
    }
}
