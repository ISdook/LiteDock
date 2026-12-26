//! The tray icon, drawn at the size Windows shows it: six keys with a status dot, or, while a knob with a level
//! is turned, a ring that shows it. Plain RGBA, so it can be tested anywhere.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Connected,
    Disconnected,
    /// Connected, and a new version of LiteDock is waiting.
    Update,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayIcon {
    Keys(Status),
    /// Percent full; `None` = muted.
    Ring(Option<u8>),
}

type Rgb = [u8; 3];

struct Palette {
    key: Rgb,
    lit: Rgb,
    off: Rgb,
    track: Rgb,
    arc: Rgb,
}

/// For Windows' dark taskbar (the usual one) and its light one.
const DARK_TASKBAR: Palette = Palette { key: [242, 244, 248], lit: [169, 196, 236], off: [125, 122, 132], track: [105, 101, 112], arc: [169, 196, 236] };
const LIGHT_TASKBAR: Palette = Palette { key: [38, 41, 50], lit: [59, 111, 196], off: [150, 148, 156], track: [178, 176, 184], arc: [45, 100, 190] };
const GREEN: Rgb = [61, 220, 132];
const RED: Rgb = [255, 107, 107];
const BLUE: Rgb = [74, 168, 255];

struct Canvas {
    size: u32,
    px: Vec<u8>,
}

impl Canvas {
    fn new(size: u32) -> Canvas {
        Canvas { size, px: vec![0; (size * size * 4) as usize] }
    }

    /// Paints where `dist` (signed distance to the shape in pixels, negative inside) covers a pixel.
    fn paint(&mut self, color: Rgb, dist: impl Fn(f32, f32) -> f32) {
        for y in 0..self.size {
            for x in 0..self.size {
                let cover = (0.5 - dist(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                let i = ((y * self.size + x) * 4) as usize;
                let under = self.px[i + 3] as f32 / 255.0;
                let alpha = cover + under * (1.0 - cover);
                for k in 0..3 {
                    let v = (color[k] as f32 * cover + self.px[i + k] as f32 * under * (1.0 - cover)) / alpha;
                    self.px[i + k] = v.round() as u8;
                }
                self.px[i + 3] = (alpha * 255.0).round() as u8;
            }
        }
    }

    /// Makes a round hole, so the status dot stands clear of the keys on any taskbar colour.
    fn cut(&mut self, cx: f32, cy: f32, r: f32) {
        for y in 0..self.size {
            for x in 0..self.size {
                let cover = (0.5 - (circle(x as f32 + 0.5, y as f32 + 0.5, cx, cy) - r)).clamp(0.0, 1.0);
                let i = ((y * self.size + x) * 4 + 3) as usize;
                self.px[i] = (self.px[i] as f32 * (1.0 - cover)).round() as u8;
            }
        }
    }
}

fn circle(x: f32, y: f32, cx: f32, cy: f32) -> f32 {
    ((x - cx).powi(2) + (y - cy).powi(2)).sqrt()
}

fn round_rect(x: f32, y: f32, left: f32, top: f32, w: f32, h: f32, r: f32) -> f32 {
    let qx = (x - (left + w / 2.0)).abs() - (w / 2.0 - r);
    let qy = (y - (top + h / 2.0)).abs() - (h / 2.0 - r);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

fn keys(c: &mut Canvas, status: Status, p: &Palette) {
    let s = c.size as f32;
    // Whole pixels, so the keys stay sharp at 16 px.
    let gap = (s / 16.0).round().max(1.0);
    let w = ((s - 2.0 * gap) / 3.0).floor();
    let h = w + (s / 24.0).round();
    let left = ((s - 3.0 * w - 2.0 * gap) / 2.0).floor();
    let top = ((s - 2.0 * h - gap) / 2.0).floor();
    for i in 0..6 {
        let (x0, y0) = (left + (i % 3) as f32 * (w + gap), top + (i / 3) as f32 * (h + gap));
        let color = match (status, i) {
            (Status::Disconnected, _) => p.off,
            (_, 0) => p.lit,
            _ => p.key,
        };
        c.paint(color, |x, y| round_rect(x, y, x0, y0, w, h, w * 0.27));
    }
    let (cx, cy, r) = (s * 0.76, s * 0.76, s * 0.21);
    c.cut(cx, cy, r + (s / 16.0).max(1.0));
    let dot = match status {
        Status::Connected => GREEN,
        Status::Disconnected => RED,
        Status::Update => BLUE,
    };
    c.paint(dot, |x, y| circle(x, y, cx, cy) - r);
}

fn ring(c: &mut Canvas, level: Option<u8>, p: &Palette) {
    use std::f32::consts::TAU;
    let s = c.size as f32;
    let (mid, r, half) = (s / 2.0, s * 0.39, s * 0.085);
    c.paint(p.track, |x, y| (circle(x, y, mid, mid) - r).abs() - half);
    let Some(level) = level else {
        c.paint(RED, |x, y| circle(x, y, mid, mid) - s * 0.17);
        return;
    };
    let end = level.min(100) as f32 / 100.0 * TAU;
    if level > 0 {
        // Clockwise from the top, with round ends.
        let tip = (mid + r * end.sin(), mid - r * end.cos());
        c.paint(p.arc, |x, y| {
            let angle = (x - mid).atan2(mid - y).rem_euclid(TAU);
            if angle <= end {
                (circle(x, y, mid, mid) - r).abs() - half
            } else {
                circle(x, y, mid, mid - r).min(circle(x, y, tip.0, tip.1)) - half
            }
        });
    }
    c.paint(p.key, |x, y| circle(x, y, mid, mid) - s * 0.15);
}

/// `size` × `size` RGBA pixels (not premultiplied).
pub fn draw(icon: TrayIcon, size: u32, light_taskbar: bool) -> Vec<u8> {
    let p = if light_taskbar { &LIGHT_TASKBAR } else { &DARK_TASKBAR };
    let mut c = Canvas::new(size);
    match icon {
        TrayIcon::Keys(status) => keys(&mut c, status, p),
        TrayIcon::Ring(level) => ring(&mut c, level, p),
    }
    c.px
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(px: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * size + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    #[test]
    fn dot_shows_the_state_at_every_size() {
        for size in [16, 20, 24, 32, 48] {
            let at = (size as f32 * 0.76) as u32;
            for (status, color) in [(Status::Connected, GREEN), (Status::Disconnected, RED), (Status::Update, BLUE)] {
                let px = draw(TrayIcon::Keys(status), size, false);
                assert_eq!(px.len(), (size * size * 4) as usize);
                assert_eq!(pixel(&px, size, at, at), [color[0], color[1], color[2], 255], "{status:?} at {size}");
                // no dark box behind the keys
                assert_eq!(pixel(&px, size, 0, 0)[3], 0);
            }
        }
    }

    #[test]
    fn ring_fills_clockwise() {
        let (size, top, r) = (32, 16.0_f32, 32.0 * 0.39);
        let left = |level| pixel(&draw(TrayIcon::Ring(level), size, false), size, (top - r) as u32, 16);
        let right = |level| pixel(&draw(TrayIcon::Ring(level), size, false), size, (top + r) as u32, 16);
        let arc = DARK_TASKBAR.arc;
        assert_eq!(&right(Some(30))[..3], &arc);
        assert_ne!(&left(Some(30))[..3], &arc);
        assert_eq!(&left(Some(90))[..3], &arc);
        assert_ne!(&right(None)[..3], &arc);
    }
}
