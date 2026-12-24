//! Colours for the native window frame (the Windows 11 title bar and the thin window border), so the top
//! of the window follows the theme chosen in Settings > Appearance & style.
//!
//! - OLED: pure black bar and border with dimmed title text (kind to OLED screens:
//!   no lit band across the top and no bright static text).
//! - Dark: the navy of the window, with a neutral hairline.
//! - Liquid Glass: the deep blue of the wallpaper's top edge, with a faint accent-tinted rim like the panes.
//!
//! Windows' own "Transparency effects" off means solid surfaces in the window, so the frame follows.

/// An sRGB colour.
pub type Rgb = [u8; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameColors {
    pub caption: Rgb,
    pub border: Rgb,
    pub text: Rgb,
}

/// The accent used when none is chosen (steel blue), as in ui/theme.js.
pub const DEFAULT_ACCENT: Rgb = [0x73, 0x89, 0xa9];

/// "#rrggbb" to a colour; None for anything else.
pub fn parse_hex(s: &str) -> Option<Rgb> {
    let s = s.trim().strip_prefix('#')?;
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// `a` mixed into `b` by `t` (0 = all b, 1 = all a).
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let f = |x: u8, y: u8| (x as f32 * t + y as f32 * (1.0 - t)).round().clamp(0.0, 255.0) as u8;
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

/// Frame colours for a theme ("dark" | "oled" | "glass"; anything else counts as Dark), the accent ("#rrggbb")
/// and Windows' transparency switch.
pub fn frame_colors(mode: &str, accent: Option<&str>, os_transparency: bool) -> FrameColors {
    let text = [0xf3, 0xf5, 0xf8];
    match mode {
        "oled" => FrameColors { caption: [0, 0, 0], border: [0, 0, 0], text: [0x9a, 0xa1, 0xad] },
        "glass" => {
            // --bg in ui/style.css and the top edge of ui/assets/glass-wall.webp
            let caption = [0x0f, 0x13, 0x2e];
            let accent = accent.and_then(parse_hex).unwrap_or(DEFAULT_ACCENT);
            FrameColors { caption, border: mix(accent, caption, 0.42), text }
        }
        _ if os_transparency => FrameColors { caption: [0x0d, 0x10, 0x17], border: [0x1d, 0x21, 0x2b], text },
        _ => FrameColors { caption: [0x11, 0x14, 0x1d], border: [0x22, 0x26, 0x31], text },
    }
}

/// A colour as a Windows COLORREF (0x00BBGGRR).
pub fn colorref(c: Rgb) -> u32 {
    c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oled_is_pure_black() {
        for transparency in [true, false] {
            let c = frame_colors("oled", Some("#ff0000"), transparency);
            assert_eq!(c.caption, [0, 0, 0]);
            assert_eq!(c.border, [0, 0, 0]);
            // dimmed title text, not near-white
            assert!(c.text.iter().all(|&v| v < 0xc0));
        }
    }

    #[test]
    fn each_theme_has_its_own_bar() {
        let (dark, oled, glass) = (frame_colors("dark", None, true), frame_colors("oled", None, true), frame_colors("glass", None, true));
        assert_ne!(dark.caption, oled.caption);
        assert_ne!(dark.caption, glass.caption);
        assert_eq!(glass.caption, [0x0f, 0x13, 0x2e]);
        // unknown themes are Dark; Windows transparency off draws Dark solid and leaves Liquid Glass' bar alone
        assert_eq!(frame_colors("weird", None, true), dark);
        assert_ne!(frame_colors("dark", None, false), dark);
        assert_eq!(frame_colors("glass", None, false), glass);
    }

    #[test]
    fn liquid_glass_rim_takes_the_accent() {
        let blue = frame_colors("glass", Some("#3b82f6"), true).border;
        let orange = frame_colors("glass", Some("#f97316"), true).border;
        assert!(blue[2] > blue[0]);
        assert!(orange[0] > orange[2]);
        // a bad accent falls back to the default steel blue
        assert_eq!(frame_colors("glass", Some("nope"), true).border, frame_colors("glass", Some("#7389a9"), true).border);
    }

    #[test]
    fn colorref_is_bgr() {
        assert_eq!(colorref([0x11, 0x22, 0x33]), 0x0033_2211);
        assert_eq!(parse_hex("#0A0c12"), Some([0x0a, 0x0c, 0x12]));
        assert_eq!(parse_hex("0a0c12"), None);
        assert_eq!(parse_hex("#0a0c1"), None);
    }
}
