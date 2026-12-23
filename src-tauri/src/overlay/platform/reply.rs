//! Pure-Win32 Floating Local Reply Card anchored directly beside the Pet/Dock UI.
//! Zero extra WebView2, zero focus stealing (`WS_EX_NOACTIVATE`), adaptive dark/light glass,
//! readable multi-line wrapping, hover-pause timer, and calm plain-English message sanitizer.

use super::palette::aura_for;
use super::render::{blend_pm, downsample_n, mix_rgb, sd_rounded_rect};
use crate::settings::{HandleEdge, HandleStyle};

pub(super) const CARD_MIN_W: i32 = 320;
pub(super) const CARD_MAX_W: i32 = 460;
pub(super) const CARD_PAD_X: i32 = 16;
pub(super) const CARD_PAD_Y: i32 = 12;
pub(super) const CARD_GAP: i32 = 10;
pub(super) const CLOSE_SIZE: i32 = 22;
const SS: i32 = 2;

/// Strips raw technical prefixes/noise so replies next to the pet stay calm and human-readable.
pub(super) fn friendly_reply(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Saved locally.".to_string();
    }
    let low = trimmed.to_ascii_lowercase();
    if low.contains("429") || low.contains("usage limit") || low.contains("rate limit") {
        return "The service is busy. Try again shortly.".to_string();
    }
    if low.contains("timed out") || low.contains("took too long") {
        return "The request timed out. Please try again.".to_string();
    }
    if low.contains("401")
        || low.contains("403")
        || low.contains("api key")
        || low.contains("unauthorized")
    {
        return "Check your connected AI key in Settings.".to_string();
    }
    if low.contains("connect") && low.contains("settings") {
        return "Add an AI key in Settings to get full replies. Local notes still work."
            .to_string();
    }
    if low.contains("temporarily unavailable")
        || low.contains("connection")
        || low.contains("network")
    {
        return "Check your connection and try again.".to_string();
    }
    let cleaned = trimmed
        .strip_prefix("Error:")
        .or_else(|| trimmed.strip_prefix("Err("))
        .unwrap_or(trimmed)
        .trim()
        .trim_end_matches(')')
        .replace("**", "")
        .replace("```", "");
    if cleaned.is_empty() {
        "Done.".to_string()
    } else {
        cleaned.chars().take(1_200).collect()
    }
}

/// Formats real AI Action replies and clarifying questions without error rewriting
/// or trimming trailing punctuation/parentheses. Caps length cleanly for the overlay.
pub(super) fn preview_reply(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Done.".to_string();
    }
    let mut lines: Vec<&str> = Vec::new();
    let mut truncated = false;
    for (idx, line) in trimmed.lines().enumerate() {
        if idx >= 10 {
            truncated = true;
            break;
        }
        lines.push(line);
    }
    let joined = lines.join("\n");
    const MAX_CHARS: usize = 480;
    if joined.chars().count() > MAX_CHARS {
        let mut out: String = joined.chars().take(MAX_CHARS).collect();
        out = out.trim_end().to_string();
        out.push('…');
        out
    } else if truncated {
        let mut out = joined.trim_end().to_string();
        out.push('…');
        out
    } else {
        joined
    }
}

/// Scales auto-dismiss reading time smoothly by word count (5.5s..18s).
pub(super) fn hold_duration_ms(body: &str) -> u64 {
    let words = body.split_whitespace().count() as u64;
    (4_500 + words.saturating_mul(180)).clamp(5_500, 18_000)
}

/// Chooses the side beside the pet/dock with the best fit inside `work` without overlapping it.
/// Coordinates are `(x, y)` top-left in screen pixels.
pub(super) fn anchor_reply_pos(
    handle_rect: (i32, i32, i32, i32), // (left, top, right, bottom)
    card_w: i32,
    card_h: i32,
    style: HandleStyle,
    edge: HandleEdge,
    work: (i32, i32, i32, i32), // (left, top, right, bottom)
) -> (i32, i32) {
    let (hl, ht, hr, hb) = handle_rect;
    let (wl, wt, wr, wb) = work;
    let hcx = (hl + hr) / 2;
    let hcy = (ht + hb) / 2;
    let margin = 8;

    let max_x = (wr - card_w - margin).max(wl + margin);
    let max_y = (wb - card_h - margin).max(wt + margin);

    let place = |side: HandleEdge| -> (i32, i32) {
        match side {
            HandleEdge::Top => (
                (hcx - card_w / 2).clamp(wl + margin, max_x),
                (hb + CARD_GAP).clamp(wt + margin, max_y),
            ),
            HandleEdge::Bottom => (
                (hcx - card_w / 2).clamp(wl + margin, max_x),
                (ht - card_h - CARD_GAP).clamp(wt + margin, max_y),
            ),
            HandleEdge::Left => (
                (hr + CARD_GAP).clamp(wl + margin, max_x),
                (hcy - card_h / 2).clamp(wt + margin, max_y),
            ),
            HandleEdge::Right => (
                (hl - card_w - CARD_GAP).clamp(wl + margin, max_x),
                (hcy - card_h / 2).clamp(wt + margin, max_y),
            ),
        }
    };

    if style == HandleStyle::Bump {
        return place(edge);
    }

    // Free-dragged floating button: pick side with maximum available room so it works full-screen.
    let space_below = wb - hb;
    let space_above = ht - wt;
    let space_right = wr - hr;
    let space_left = hl - wl;

    if space_below >= card_h + CARD_GAP + margin {
        place(HandleEdge::Top)
    } else if space_above >= card_h + CARD_GAP + margin {
        place(HandleEdge::Bottom)
    } else if space_right >= card_w + CARD_GAP + margin {
        place(HandleEdge::Left)
    } else if space_left >= card_w + CARD_GAP + margin {
        place(HandleEdge::Right)
    } else {
        // Fallback: side with largest absolute space.
        let best = [
            (space_below, HandleEdge::Top),
            (space_above, HandleEdge::Bottom),
            (space_right, HandleEdge::Left),
            (space_left, HandleEdge::Right),
        ]
        .into_iter()
        .max_by_key(|(s, _)| *s)
        .map(|(_, e)| e)
        .unwrap_or(HandleEdge::Top);
        place(best)
    }
}

/// Renders the smooth rounded glass card backdrop + subtle pet-aura accent bar + close `×`.
pub(super) fn render_card_backdrop(
    out_w: i32,
    out_h: i32,
    pet_id: Option<usize>,
    dark_bg: bool,
    fade: f32,
) -> (Vec<u8>, bool) {
    let aura = aura_for(pet_id, dark_bg);
    let w = out_w * SS;
    let h = out_h * SS;
    let ss = SS as f32;
    let mut ss_buf = vec![[0.0f32; 4]; (w * h) as usize];

    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let hw = (out_w as f32 * 0.5 - 2.0) * ss;
    let hh = (out_h as f32 * 0.5 - 2.0) * ss;
    let rad = 16.0 * ss;

    let tint = (aura.body.0, aura.body.1, aura.body.2);
    let base_top = mix_rgb(tint, (1., 1., 1.), aura.sheen_alpha * 0.55);
    let base_bot = mix_rgb(tint, aura.secondary, 0.08);
    let alpha_mul = aura.body.3 * fade;
    let edge_col = (aura.border.0, aura.border.1, aura.border.2);

    let close_cx = (out_w - 18) as f32 * ss;
    let close_cy = 18.0 * ss;

    for py_i in 0..h {
        let py = py_i as f32 + 0.5;
        let t_y = (py / h as f32).clamp(0.0, 1.0);
        let fill_rgb = mix_rgb(base_top, base_bot, t_y);
        for px_i in 0..w {
            let px = px_i as f32 + 0.5;
            let idx = (py_i * w + px_i) as usize;
            let d = sd_rounded_rect(px, py, cx, cy, hw, hh, rad);

            // Subtle ambient lift shadow for legibility on bright/busy screens.
            if d > 0.0 && d < 6.0 * ss {
                let sh_a =
                    (1.0 - d / (6.0 * ss)).powi(2) * if dark_bg { 0.24 } else { 0.10 } * fade;
                blend_pm(
                    &mut ss_buf[idx],
                    6.0 / 255.0,
                    14.0 / 255.0,
                    18.0 / 255.0,
                    sh_a,
                );
            }

            if d < ss {
                let cov = (0.5 - d / ss).clamp(0.0, 1.0);
                let mut col = fill_rgb;
                // Gentle aura sheen at top rim (zero harsh whitish border).
                if py < 4.5 * ss {
                    let sheen = (1.0 - py / (4.5 * ss)) * if dark_bg { 0.16 } else { 0.12 };
                    col = mix_rgb(col, aura.secondary, sheen);
                }
                if d.abs() < 0.7 * ss {
                    let border_a = if dark_bg { 0.22 } else { 0.30 };
                    col = mix_rgb(col, edge_col, border_a);
                }
                blend_pm(&mut ss_buf[idx], col.0, col.1, col.2, cov * alpha_mul);

                // Subtle top-left accent dot beside title.
                let dot_d = (px - 20.0 * ss).hypot(py - 19.0 * ss) - 3.0 * ss;
                if dot_d < ss {
                    let dc = (0.5 - dot_d / ss).clamp(0.0, 1.0);
                    blend_pm(
                        &mut ss_buf[idx],
                        aura.primary.0,
                        aura.primary.1,
                        aura.primary.2,
                        dc * 0.92 * fade,
                    );
                }

                // Minimal `×` close button in top-right corner (borderless).
                let cdx = px - close_cx;
                let cdy = py - close_cy;
                let arm = 4.2 * ss;
                let x1 = ((cdx - cdy).abs() * std::f32::consts::FRAC_1_SQRT_2) - 0.7 * ss;
                let x2 = ((cdx + cdy).abs() * std::f32::consts::FRAC_1_SQRT_2) - 0.7 * ss;
                let box_d = cdx.abs().max(cdy.abs()) - arm;
                let xd = x1.min(x2).max(box_d);
                if xd < ss {
                    let xc = (0.5 - xd / ss).clamp(0.0, 1.0);
                    let xcol = if dark_bg {
                        (205.0 / 255.0, 222.0 / 255.0, 228.0 / 255.0)
                    } else {
                        (45.0 / 255.0, 72.0 / 255.0, 78.0 / 255.0)
                    };
                    blend_pm(&mut ss_buf[idx], xcol.0, xcol.1, xcol.2, xc * 0.78 * fade);
                }
            }
        }
    }

    let (_, _, px) = downsample_n(&ss_buf, out_w, out_h, SS);
    (px, dark_bg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_beside_all_edges_and_free_positions_inside_work_area() {
        let work = (0, 0, 1920, 1032);
        // Top edge -> below handle
        let (x, y) = anchor_reply_pos(
            (900, 0, 1020, 64),
            320,
            140,
            HandleStyle::Bump,
            HandleEdge::Top,
            work,
        );
        assert!(y >= 64 && x >= 8 && x + 320 <= 1912);
        // Bottom edge -> above handle
        let (_, y_bot) = anchor_reply_pos(
            (900, 968, 1020, 1032),
            320,
            140,
            HandleStyle::Bump,
            HandleEdge::Bottom,
            work,
        );
        assert!(y_bot + 140 <= 968);
        // Left edge -> right of handle
        let (x_l, _) = anchor_reply_pos(
            (0, 400, 64, 520),
            320,
            140,
            HandleStyle::Bump,
            HandleEdge::Left,
            work,
        );
        assert!(x_l >= 64);
        // Right edge -> left of handle
        let (x_r, _) = anchor_reply_pos(
            (1856, 400, 1920, 520),
            320,
            140,
            HandleStyle::Bump,
            HandleEdge::Right,
            work,
        );
        assert!(x_r + 320 <= 1856);
        // Free-dragged bottom-right corner -> stays clamped inside screen, never overlaps corner
        let (x_c, y_c) = anchor_reply_pos(
            (1830, 950, 1900, 1020),
            360,
            160,
            HandleStyle::Capsule,
            HandleEdge::Right,
            work,
        );
        assert!(x_c >= 8 && x_c + 360 <= 1912 && y_c + 160 <= 950);
    }

    #[test]
    fn sanitizes_raw_errors_and_scales_hold_duration() {
        assert!(!friendly_reply("429 You've reached a Groq usage limit").contains("429"));
        assert!(!friendly_reply("HTTP 401 unauthorized API key").contains("401"));
        assert!(friendly_reply("Saved to Quick Notes").contains("Saved"));
        assert!(hold_duration_ms("hi") >= 5_500);
        assert!(hold_duration_ms(&"word ".repeat(200)) == 18_000);
    }

    #[test]
    fn preview_reply_preserves_prose_and_parentheses() {
        let msg = "Check your internet connection before the call (link below)";
        assert_eq!(preview_reply(msg), msg);
        assert_eq!(
            friendly_reply("Check your internet connection before the call"),
            "Check your connection and try again."
        );
        let long = (1..=15)
            .map(|i| format!("Line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let capped = preview_reply(&long);
        assert!(capped.ends_with('…'));
        assert!(capped.lines().count() <= 10);
    }
}
