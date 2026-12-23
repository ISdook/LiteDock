//! Renders buttons into the JPEG frames the K1 Pro wants (done once, then cached).

pub use ab_glyph::FontArc;
use ab_glyph::{Font, PxScale, ScaleFont};
use image::codecs::gif::GifDecoder;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{AnimationDecoder, DynamicImage, ImageReader, Rgba, RgbaImage};
use std::io::{BufReader, Cursor};
use std::path::Path;

use crate::model::{Button, ImageFit, TitlePos};
use crate::protocol::KEY_SIZE;

pub const MAX_FRAMES: usize = 150;
pub const MIN_DELAY_MS: u32 = 40;

#[derive(Debug, Clone)]
pub struct Frame {
    pub jpeg: Vec<u8>,
    pub delay_ms: u32,
}

/// Device-ready frames for one key (1 frame = static).
#[derive(Debug, Clone, Default)]
pub struct Rendered {
    pub frames: Vec<Frame>,
}

impl Rendered {
    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }
}

/// `#rrggbb`, plus the short `#rgb` and the `#rrggbbaa` forms that Stream Dock profiles can carry (alpha is
/// ignored: keys are opaque). Anything else is black.
pub fn parse_color(s: &str) -> Rgba<u8> {
    let h = s.trim().trim_start_matches('#');
    if !h.is_ascii() {
        return Rgba([0, 0, 0, 255]);
    }
    let full = match h.len() {
        3 => h.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => h.to_string(),
        8 => h[..6].to_string(),
        _ => String::new(),
    };
    if full.len() == 6 {
        if let Ok(v) = u32::from_str_radix(&full, 16) {
            return Rgba([(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]);
        }
    }
    Rgba([0, 0, 0, 255])
}

fn magic(path: &Path) -> [u8; 6] {
    let mut b = [0u8; 6];
    if let Ok(mut f) = std::fs::File::open(path) {
        let _ = std::io::Read::read_exact(&mut f, &mut b);
    }
    b
}

fn is_gif(path: &Path) -> bool {
    &magic(path)[..3] == b"GIF"
}

/// Stream Dock's `.mbg` key animations are GIFs with a light scramble:
/// magic `mbg89a` + 6 junk bytes, the 7 screen-descriptor bytes each +1,
/// and a 64-char key string (the file's last 64 bytes) inserted in the data.
pub fn unscramble_mbg(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 100 || &data[..3] != b"mbg" {
        return None;
    }
    let key = &data[data.len() - 64..];
    let mut body = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        if data[i..].starts_with(key) {
            i += key.len();
        } else {
            body.push(data[i]);
            i += 1;
        }
    }
    // Try the known layout first, then nearby junk lengths, and keep the first that parses.
    for junk in std::iter::once(6).chain(0..=16) {
        let start = 6 + junk;
        if body.len() < start + 7 {
            continue;
        }
        let mut gif = b"GIF89a".to_vec();
        gif.extend(body[start..start + 7].iter().map(|b| b.wrapping_sub(1)));
        gif.extend(&body[start + 7..]);
        let ok = GifDecoder::new(Cursor::new(&gif))
            .map(|d| {
                let (w, h) = image::ImageDecoder::dimensions(&d);
                w > 0 && h > 0 && w <= 2048 && h <= 2048 && d.into_frames().next().map(|f| f.is_ok()).unwrap_or(false)
            })
            .unwrap_or(false);
        if ok {
            return Some(gif);
        }
    }
    None
}

/// Source frames (RGBA + delay). Static images give one frame.
fn load_source(path: &Path, want_animation: bool) -> Vec<(RgbaImage, u32)> {
    if is_gif(path) {
        if let Ok(f) = std::fs::File::open(path) {
            if let Ok(dec) = GifDecoder::new(BufReader::new(f)) {
                let mut out = Vec::new();
                for fr in dec.into_frames().take(if want_animation { MAX_FRAMES } else { 1 }) {
                    let Ok(fr) = fr else { break };
                    let (n, d) = fr.delay().numer_denom_ms();
                    let ms = if d == 0 { 100 } else { n / d };
                    let ms = if ms == 0 { 100 } else { ms.max(MIN_DELAY_MS) };
                    out.push((fr.into_buffer(), ms));
                }
                if !out.is_empty() {
                    return out;
                }
            }
        }
    }
    match ImageReader::open(path).and_then(|r| r.with_guessed_format()) {
        Ok(r) => match r.decode() {
            Ok(img) => vec![(img.to_rgba8(), 0)],
            Err(_) => vec![],
        },
        Err(_) => vec![],
    }
}

/// Load the TTF used for titles (Segoe UI on Windows).
pub fn load_system_font() -> Option<FontArc> {
    let candidates = [
        r"C:\Windows\Fonts\segoeuib.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    candidates
        .iter()
        .find_map(|p| std::fs::read(p).ok().and_then(|b| FontArc::try_from_vec(b).ok()))
}

fn draw_text(img: &mut RgbaImage, font: &FontArc, text: &str, color: Rgba<u8>, pos: TitlePos) {
    let size = img.width() as f32;
    let scale = PxScale::from(size * 0.19);
    let sf = font.as_scaled(scale);
    // Wrap into at most 2 lines that fit the width.
    let max_w = size * 0.94;
    let width_of = |s: &str| -> f32 {
        let mut w = 0.0;
        let mut prev = None;
        for c in s.chars() {
            let g = sf.glyph_id(c);
            if let Some(p) = prev {
                w += sf.kern(p, g);
            }
            w += sf.h_advance(g);
            prev = Some(g);
        }
        w
    };
    let mut lines: Vec<String> = Vec::new();
    for raw_line in text.split('\n') {
        let mut cur = String::new();
        for word in raw_line.split(' ') {
            let trial = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if width_of(&trial) <= max_w || cur.is_empty() {
                cur = trial;
            } else {
                lines.push(std::mem::take(&mut cur));
                cur = word.to_string();
            }
        }
        lines.push(cur);
    }
    lines.truncate(2);
    let line_h = sf.height() + sf.line_gap();
    // Lay each line out at baseline 0, and measure its ink (the drawn pixels, not the font's line box), so
    // numbers and words sit truly centred: digits have no descenders, so centring the line box would put
    // them about a tenth of the text size too high.
    struct Line {
        glyphs: Vec<(ab_glyph::GlyphId, f32)>, // glyph and its pen x
        ink: Option<(f32, f32, f32, f32)>,     // min x, min y, max x, max y relative to (0, baseline)
    }
    let laid: Vec<Line> = lines
        .iter()
        .map(|line| {
            let mut x = 0.0;
            let mut prev = None;
            let mut glyphs = Vec::new();
            let mut ink: Option<(f32, f32, f32, f32)> = None;
            for c in line.chars() {
                let gid = sf.glyph_id(c);
                if let Some(p) = prev {
                    x += sf.kern(p, gid);
                }
                glyphs.push((gid, x));
                if let Some(o) = font.outline_glyph(gid.with_scale_and_position(scale, ab_glyph::point(x, 0.0))) {
                    let b = o.px_bounds();
                    ink = Some(match ink {
                        None => (b.min.x, b.min.y, b.max.x, b.max.y),
                        Some((a, bb, c2, d)) => (a.min(b.min.x), bb.min(b.min.y), c2.max(b.max.x), d.max(b.max.y)),
                    });
                }
                x += sf.h_advance(gid);
                prev = Some(gid);
            }
            Line { glyphs, ink }
        })
        .collect();
    // Vertical: the block's ink from the first line's top to the last line's bottom.
    let first_top = laid.first().and_then(|l| l.ink).map(|i| i.1).unwrap_or(-sf.ascent());
    let last_bottom = laid.last().and_then(|l| l.ink).map(|i| i.3).unwrap_or(sf.descent().abs());
    let n = laid.len().max(1) as f32;
    let ink_h = (n - 1.0) * line_h + last_bottom - first_top;
    let first_baseline = match pos {
        TitlePos::Top => size * 0.03 + sf.ascent(),
        TitlePos::Middle => (size - ink_h) / 2.0 - first_top,
        TitlePos::Bottom => size - size * 0.03 - (n - 1.0) * line_h - sf.descent().abs(),
    };
    let black = Rgba([0, 0, 0, 255]);
    for (i, line) in laid.iter().enumerate() {
        // Horizontal: centre the line's ink.
        let x0 = match line.ink {
            Some((min_x, _, max_x, _)) => (size - (max_x - min_x)) / 2.0 - min_x,
            None => 0.0,
        };
        let baseline = first_baseline + i as f32 * line_h;
        for (dx, dy, col) in [(-1.0, 0.0, black), (1.0, 0.0, black), (0.0, -1.0, black), (0.0, 1.0, black), (0.0, 0.0, color)] {
            for &(gid, gx) in &line.glyphs {
                let g = gid.with_scale_and_position(scale, ab_glyph::point(x0 + gx + dx, baseline + dy));
                if let Some(o) = font.outline_glyph(g) {
                    let b = o.px_bounds();
                    o.draw(|gx, gy, cov| {
                        let px = b.min.x as i32 + gx as i32;
                        let py = b.min.y as i32 + gy as i32;
                        if px >= 0 && py >= 0 && (px as u32) < img.width() && (py as u32) < img.height() {
                            let p = img.get_pixel_mut(px as u32, py as u32);
                            let a = cov.clamp(0.0, 1.0);
                            for k in 0..3 {
                                p.0[k] = (p.0[k] as f32 * (1.0 - a) + col.0[k] as f32 * a) as u8;
                            }
                        }
                    });
                }
            }
        }
    }
}

/// Compose one frame at `size` px (unrotated).
fn compose(src: Option<&RgbaImage>, btn: &Button, font: Option<&FontArc>, size: u32) -> RgbaImage {
    let mut canvas = RgbaImage::from_pixel(size, size, parse_color(&btn.bg_color));
    if let Some(src) = src {
        let img = DynamicImage::ImageRgba8(src.clone());
        let scaled = match btn.image_fit {
            ImageFit::Fit => img.resize(size, size, FilterType::Triangle),
            ImageFit::Fill => img.resize_to_fill(size, size, FilterType::Triangle),
            ImageFit::Stretch => img.resize_exact(size, size, FilterType::Triangle),
        }
        .to_rgba8();
        let x = (size as i64 - scaled.width() as i64) / 2;
        let y = (size as i64 - scaled.height() as i64) / 2;
        imageops::overlay(&mut canvas, &scaled, x, y);
    }
    if let (Some(font), false) = (font, btn.title.trim().is_empty()) {
        draw_text(&mut canvas, font, btn.title.trim(), parse_color(&btn.title_color), btn.title_pos);
    }
    canvas
}

fn to_device_jpeg(img: &RgbaImage) -> Vec<u8> {
    // PIL rotate(-90) in the SDK == 90° clockwise.
    let rgb = DynamicImage::ImageRgba8(imageops::rotate90(img)).to_rgb8();
    let mut buf = Vec::new();
    let _ = JpegEncoder::new_with_quality(&mut buf, 90).encode_image(&rgb);
    buf
}

/// Live changes from a plugin (setImage / setState / setTitle) layered over a button.
#[derive(Debug, Clone, Default)]
pub struct Overlay {
    /// Image sent by the plugin with setImage.
    pub image: Option<std::sync::Arc<RgbaImage>>,
    /// Image of the current state from the plugin manifest.
    pub state_image: Option<std::path::PathBuf>,
    /// Title sent by the plugin (used when the user set none).
    pub title: Option<String>,
    /// Bumped whenever something changes, so caches can tell.
    pub version: u64,
}

fn sources_for(btn: &Button, images_dir: &Path, animate: bool, ov: Option<&Overlay>) -> Vec<(RgbaImage, u32)> {
    if let Some(ov) = ov {
        if let Some(img) = &ov.image {
            return vec![((**img).clone(), 0)];
        }
        // A user-chosen image wins over the plugin's default state image.
        if btn.image.is_none() {
            if let Some(p) = &ov.state_image {
                let v = load_source(p, animate);
                if !v.is_empty() {
                    return v;
                }
            }
        }
    }
    btn.image.as_deref().map(|f| load_source(&images_dir.join(f), animate)).unwrap_or_default()
}

fn with_title(btn: &Button, ov: Option<&Overlay>) -> Button {
    let mut b = btn.clone();
    if b.title.trim().is_empty() {
        if let Some(t) = ov.and_then(|o| o.title.clone()) {
            b.title = t;
        }
    }
    b
}

/// Like [`render_button`] but with plugin-provided image/title.
pub fn render_button_with(btn: &Button, images_dir: &Path, font: Option<&FontArc>, animate: bool, ov: Option<&Overlay>) -> Rendered {
    let sources = sources_for(btn, images_dir, animate, ov);
    let btn = &with_title(btn, ov);
    render_sources(btn, sources, font)
}

/// PNG preview with plugin overlay.
pub fn preview_png_with(btn: &Button, images_dir: &Path, font: Option<&FontArc>, size: u32, ov: Option<&Overlay>) -> Vec<u8> {
    let src = sources_for(btn, images_dir, false, ov);
    let btn = &with_title(btn, ov);
    let img = compose(src.first().map(|(i, _)| i), btn, font, size);
    let mut buf = Cursor::new(Vec::new());
    let _ = img.write_to(&mut buf, image::ImageFormat::Png);
    buf.into_inner()
}

pub fn render_button(btn: &Button, images_dir: &Path, font: Option<&FontArc>, animate: bool) -> Rendered {
    let sources = btn
        .image
        .as_deref()
        .map(|f| load_source(&images_dir.join(f), animate))
        .unwrap_or_default();
    render_sources(btn, sources, font)
}

fn render_sources(btn: &Button, sources: Vec<(RgbaImage, u32)>, font: Option<&FontArc>) -> Rendered {
    if sources.is_empty() {
        return Rendered { frames: vec![Frame { jpeg: to_device_jpeg(&compose(None, btn, font, KEY_SIZE)), delay_ms: 0 }] };
    }
    Rendered {
        frames: sources
            .iter()
            .map(|(img, d)| Frame { jpeg: to_device_jpeg(&compose(Some(img), btn, font, KEY_SIZE)), delay_ms: *d })
            .collect(),
    }
}

/// PNG preview for the editor (unrotated, first frame).
pub fn preview_png(btn: &Button, images_dir: &Path, font: Option<&FontArc>, size: u32) -> Vec<u8> {
    let src = btn.image.as_deref().map(|f| load_source(&images_dir.join(f), false)).unwrap_or_default();
    let img = compose(src.first().map(|(i, _)| i), btn, font, size);
    let mut buf = Cursor::new(Vec::new());
    let _ = img.write_to(&mut buf, image::ImageFormat::Png);
    buf.into_inner()
}

/// Copy an image into the app's images folder, shrinking big stills so rendering stays cheap.
/// Returns the new file name.
pub fn import_image(src: &Path, images_dir: &Path) -> Result<String, String> {
    std::fs::create_dir_all(images_dir).map_err(|e| e.to_string())?;
    let id = crate::model::new_id();
    if &magic(src)[..3] == b"mbg" {
        let data = std::fs::read(src).map_err(|e| e.to_string())?;
        let gif = unscramble_mbg(&data).ok_or_else(|| format!("{}: unreadable Stream Dock animation", src.display()))?;
        let name = format!("{id}.gif");
        std::fs::write(images_dir.join(&name), gif).map_err(|e| e.to_string())?;
        return Ok(name);
    }
    if is_gif(src) {
        let name = format!("{id}.gif");
        std::fs::copy(src, images_dir.join(&name)).map_err(|e| e.to_string())?;
        return Ok(name);
    }
    let img = ImageReader::open(src)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| format!("{}: {e}", src.display()))?;
    let img = if img.width() > 256 || img.height() > 256 { img.resize(256, 256, FilterType::Lanczos3) } else { img };
    let name = format!("{id}.png");
    img.save_with_format(images_dir.join(&name), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    /// Ink box (min x, min y, max x, max y) of pixels that differ from the start colour.
    fn ink_box(img: &RgbaImage, bg: Rgba<u8>) -> Option<(u32, u32, u32, u32)> {
        let mut b: Option<(u32, u32, u32, u32)> = None;
        for (x, y, p) in img.enumerate_pixels() {
            if p.0[..3] != bg.0[..3] {
                b = Some(match b { None => (x, y, x, y), Some((a, c, d, e)) => (a.min(x), c.min(y), d.max(x), e.max(y)) });
            }
        }
        b
    }

    #[test]
    fn numbers_on_keys_sit_centred() {
        let Some(font) = load_system_font() else { return }; // no font on this machine
        for text in ["1", "8", "42", "100", "7:30", "12\n34"] {
            let bg = Rgba([40, 40, 40, 255]);
            let mut img = RgbaImage::from_pixel(112, 112, bg);
            draw_text(&mut img, &font, text, Rgba([255, 255, 255, 255]), TitlePos::Middle);
            let (x0, y0, x1, y1) = ink_box(&img, bg).expect("text drawn");
            let cx = (x0 + x1) as f32 / 2.0 - 55.5;
            let cy = (y0 + y1) as f32 / 2.0 - 55.5;
            assert!(cx.abs() <= 1.0 && cy.abs() <= 1.0, "{text:?} is off centre by ({cx}, {cy})");
        }
    }

    use super::*;

    #[test]
    fn parses_short_long_and_alpha_colours() {
        assert_eq!(parse_color("#ff8000"), Rgba([255, 128, 0, 255]));
        assert_eq!(parse_color("#FFF"), Rgba([255, 255, 255, 255]));
        assert_eq!(parse_color("#ffffff80"), Rgba([255, 255, 255, 255]));
        assert_eq!(parse_color("white"), Rgba([0, 0, 0, 255]));
        assert_eq!(parse_color("#ééé"), Rgba([0, 0, 0, 255]));
    }

    #[test]
    fn renders_static_and_gif() {
        let dir = std::env::temp_dir().join(format!("ld-test-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        // big PNG gets shrunk on import
        let src = dir.join("src.png");
        RgbaImage::from_pixel(600, 300, Rgba([255, 0, 0, 255])).save(&src).unwrap();
        let name = import_image(&src, &dir.join("images")).unwrap();
        let stored = image::open(dir.join("images").join(&name)).unwrap();
        assert!(stored.width() <= 256);

        let btn = Button { image: Some(name), title: "Hello world".into(), ..Default::default() };
        let r = render_button(&btn, &dir.join("images"), load_system_font().as_ref(), true);
        assert_eq!(r.frames.len(), 1);
        let dec = image::load_from_memory(&r.frames[0].jpeg).unwrap();
        assert_eq!((dec.width(), dec.height()), (64, 64));

        // animated gif keeps its frames
        let gif_path = dir.join("images").join("a.gif");
        {
            let f = std::fs::File::create(&gif_path).unwrap();
            let mut enc = image::codecs::gif::GifEncoder::new(f);
            for c in [0u8, 128, 255] {
                let fr = image::Frame::from_parts(
                    RgbaImage::from_pixel(32, 32, Rgba([c, c, 0, 255])),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(80, 1),
                );
                enc.encode_frame(fr).unwrap();
            }
        }
        let btn = Button { image: Some("a.gif".into()), ..Default::default() };
        let r = render_button(&btn, &dir.join("images"), None, true);
        assert_eq!(r.frames.len(), 3);
        assert_eq!(r.frames[0].delay_ms, 80);
        let r = render_button(&btn, &dir.join("images"), None, false);
        assert_eq!(r.frames.len(), 1);
        assert!(!preview_png(&btn, &dir.join("images"), None, 96).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fit_keeps_whole_image() {
        // 4:1 red banner on black: Fit letterboxes, Fill covers the key.
        let src = RgbaImage::from_pixel(400, 100, Rgba([255, 0, 0, 255]));
        let mut b = Button::default();
        let fit = compose(Some(&src), &b, None, 64);
        assert_eq!(fit.get_pixel(32, 2).0[0], 0); // black bar
        assert_eq!(fit.get_pixel(32, 32).0[0], 255);
        b.image_fit = ImageFit::Fill;
        let fill = compose(Some(&src), &b, None, 64);
        assert_eq!(fill.get_pixel(32, 2).0[0], 255);
    }

    #[test]
    fn decodes_mbg() {
        // Build an .mbg the way Stream Dock does from a real GIF, then decode it.
        let mut gif = Vec::new();
        {
            let mut enc = image::codecs::gif::GifEncoder::new(&mut gif);
            for c in [10u8, 200] {
                enc.encode_frame(image::Frame::from_parts(
                    RgbaImage::from_pixel(126, 126, Rgba([c, 0, 0, 255])),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(40, 1),
                ))
                .unwrap();
            }
        }
        let key = b"GosrSbuaqv7F927olP33M59Eo4fJz9m32WJ39WRhY7iGY4Jo59Lu9o01LE2BQPFY";
        let mut mbg = b"mbg89aHJG9:b".to_vec();
        mbg.extend(gif[6..13].iter().map(|b| b.wrapping_add(1)));
        let rest = &gif[13..];
        mbg.extend(&rest[..rest.len() / 2]);
        mbg.extend(key);
        mbg.extend(&rest[rest.len() / 2..]);
        mbg.extend(key);
        let out = unscramble_mbg(&mbg).expect("decodes");
        assert_eq!(out, gif);
    }
}
