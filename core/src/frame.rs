//! Colours for the native window frame (the Windows 11 title bar and the thin window border), so the top
//! of the window follows the theme and the glass material chosen in Settings > Appearance & style.
//!
//! - OLED: pure black bar and border with dimmed title text, whatever the material (kind to OLED screens:
//!   no lit band across the top and no bright static text).
//! - Dark: the bar matches the top of the window in each material. Liquid Glass gives the border a faint
//!   accent-tinted rim, like the glass panels; Frosted and Solid get a neutral hairline.
//! - Liquid Glass: the deep blue of the wallpaper's top edge, with the accent-tinted rim.
//!
//! Windows' own "Transparency effects" off means LiteDock draws Solid, so the frame does too.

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

/// Frame colours for a theme ("dark" | "oled" | "glass"), a material ("liquid" | "frosted" | "solid"; anything else
/// counts as Liquid Glass, the default), the accent ("#rrggbb") and Windows' transparency switch.
pub fn frame_colors(mode: &str, glass: Option<&str>, accent: Option<&str>, os_transparency: bool) -> FrameColors {
    if mode == "oled" {
        return FrameColors { caption: [0, 0, 0], border: [0, 0, 0], text: [0x9a, 0xa1, 0xad] };
    }
    let glass = if !os_transparency { "solid" } else { glass.unwrap_or("liquid") };
    let text = [0xf3, 0xf5, 0xf8];
    if mode == "glass" {
        // --bg in ui/style.css and the top edge of ui/assets/glass-wall.webp
        let caption = [0x0f, 0x13, 0x2e];
        let accent = accent.and_then(parse_hex).unwrap_or(DEFAULT_ACCENT);
        return FrameColors { caption, border: mix(accent, caption, 0.42), text };
    }
    match glass {
        "solid" => FrameColors { caption: [0x11, 0x14, 0x1d], border: [0x22, 0x26, 0x31], text },
        "frosted" => FrameColors { caption: [0x0d, 0x10, 0x17], border: [0x1d, 0x21, 0x2b], text },
        _ => {
            let caption = [0x0b, 0x0d, 0x14];
            let accent = accent.and_then(parse_hex).unwrap_or(DEFAULT_ACCENT);
            FrameColors { caption, border: mix(accent, caption, 0.42), text }
        }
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
    fn oled_is_pure_black_with_every_material() {
        for g in [Some("liquid"), Some("frosted"), Some("solid"), None] {
            let c = frame_colors("oled", g, Some("#ff0000"), true);
            assert_eq!(c.caption, [0, 0, 0]);
            assert_eq!(c.border, [0, 0, 0]);
            // dimmed title text, not near-white
            assert!(c.text.iter().all(|&v| v < 0xc0));
        }
    }

    #[test]
    fn glass_theme_is_its_own_blue_with_every_material() {
        let l = frame_colors("glass", Some("liquid"), None, true);
        assert_eq!(l.caption, [0x0f, 0x13, 0x2e]);
        for g in [Some("frosted"), Some("solid"), None] {
            assert_eq!(frame_colors("glass", g, None, true), l);
        }
        assert_eq!(frame_colors("glass", Some("liquid"), None, false), l);
        assert_ne!(l.caption, frame_colors("dark", Some("liquid"), None, true).caption);
    }

    #[test]
    fn dark_follows_the_material() {
        let l = frame_colors("dark", Some("liquid"), None, true);
        let f = frame_colors("dark", Some("frosted"), None, true);
        let s = frame_colors("dark", Some("solid"), None, true);
        assert_ne!(l.caption, f.caption);
        assert_ne!(f.caption, s.caption);
        // unknown or unset material is Liquid Glass
        assert_eq!(frame_colors("dark", None, None, true), l);
        assert_eq!(frame_colors("dark", Some("weird"), None, true), l);
        // Windows transparency off draws Solid
        assert_eq!(frame_colors("dark", Some("liquid"), None, false), s);
    }

    #[test]
    fn liquid_rim_takes_the_accent() {
        let blue = frame_colors("dark", Some("liquid"), Some("#3b82f6"), true).border;
        let orange = frame_colors("dark", Some("liquid"), Some("#f97316"), true).border;
        assert!(blue[2] > blue[0]);
        assert!(orange[0] > orange[2]);
        // a bad accent falls back to the default steel blue
        assert_eq!(frame_colors("dark", Some("liquid"), Some("nope"), true).border, frame_colors("dark", Some("liquid"), Some("#7389a9"), true).border);
    }

    #[test]
    fn colorref_is_bgr() {
        assert_eq!(colorref([0x11, 0x22, 0x33]), 0x0033_2211);
        assert_eq!(parse_hex("#0A0c12"), Some([0x0a, 0x0c, 0x12]));
        assert_eq!(parse_hex("0a0c12"), None);
        assert_eq!(parse_hex("#0a0c1"), None);
    }
}
