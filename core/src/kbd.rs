//! K1 Pro keyboard settings: lighting, OS mode, sleep, key remapping.
//!
//! These commands use the same HID interface and `CRT\0\0` framing as the LCD keys
//! (see [`crate::protocol::Framing::command`]). Bodies below are the bytes after
//! `CRT\0\0`, matching Mirabox's own keyboard page (Stream Dock "K1Web" 1.0.31).

use serde::Serialize;

/// Lighting effects in device order: the number sent with `LMOD` is the index.
pub const EFFECTS: &[(&str, &str)] = &[
    ("static", "Static"),
    ("gradual", "Gradient"),
    ("breathing", "Breathing"),
    ("wave", "Wave"),
    ("freely", "Ripple"),
    ("windmill", "Windmill"),
    ("fountain", "Fountain"),
    ("fireworks", "Fireworks"),
    ("band", "Band"),
    ("pixel", "Pixel"),
    ("flash", "Flash"),
    ("halo", "Halo"),
    ("rush", "Rush"),
    ("grid", "Grid"),
    ("ripple", "Spread"),
    ("game", "Game"),
];

pub const MAX_SPEED: u8 = 5;

fn body(name: &[u8], args: &[u8]) -> Vec<u8> {
    let mut v = name.to_vec();
    v.extend_from_slice(args);
    v
}

/// Ask for the keyboard's settings; it answers with a `DEVC` report.
pub fn info() -> Vec<u8> {
    body(b"INFO\0", &[0, 0])
}

pub fn effect(index: u8) -> Vec<u8> {
    body(b"LMOD", &[0, index])
}

pub fn speed(level: u8) -> Vec<u8> {
    body(b"LSPD\0", &[level.min(MAX_SPEED), 0, 0])
}

/// Lighting brightness 0–100.
pub fn brightness(percent: u8) -> Vec<u8> {
    body(b"LLUM\0", &[percent.min(100), 0, 0])
}

/// `custom` = one colour (otherwise the effect's own rainbow colours).
/// Hue 0–360, saturation/value 0–100.
pub fn color(custom: bool, rgb: [u8; 3], hue: u16, sat: u8, val: u8) -> Vec<u8> {
    let pct = |p: u8| ((p.min(100) as u32 * 255) / 100) as u8;
    let hue = hue.min(360);
    body(b"COLOR", &[custom as u8, rgb[0], rgb[1], rgb[2], (hue >> 8) as u8, hue as u8, pct(sat), pct(val), 0, 0])
}

/// Keyboard layout: Windows or macOS.
pub fn os(mac: bool) -> Vec<u8> {
    body(b"CPOS\0", &[if mac { b'M' } else { b'W' }, 0, 0])
}

/// Lights off after this many idle seconds; `None` = never.
pub fn sleep(seconds: Option<u32>) -> Vec<u8> {
    let s = seconds.unwrap_or(u32::MAX);
    let mut a = s.to_be_bytes().to_vec();
    a.extend_from_slice(&[0, 0]);
    body(b"SLPT\0", &a)
}

pub const SLEEP_CHOICES: &[u32] = &[60, 300, 600, 900, 1800];

/// Set the keyboard clock (year, month, day, hour, minute, second).
pub fn clock(y: u16, mo: u8, d: u8, h: u8, mi: u8, s: u8) -> Vec<u8> {
    body(b"RTCT\0", &[(y >> 8) as u8, y as u8, mo, d, h, mi, s, 0, 0, 0])
}

/// Ask for a layer's action table (256 entries, one per key usage id); answer `LYDMP`.
pub fn layer_dump(layer: u8) -> Vec<u8> {
    body(b"LYDMP", &[layer.min(3), 0, 0])
}

/// Ask what one key does on a layer; answer `LYGET`.
pub fn key_get(layer: u8, usage: u8) -> Vec<u8> {
    body(b"LYGET", &[layer.min(3), usage])
}

/// What a key sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum KeyAction {
    /// A keyboard key (HID usage).
    Key { usage: u8 },
    /// Media / consumer control (HID consumer usage).
    Media { usage: u16 },
    /// Shortcut: modifier bits (1 Ctrl, 2 Shift, 4 Alt, 8 Win/Cmd) + key.
    Combo { mods: u8, usage: u8 },
    /// Built-in lighting control (220 effect, 221/222 brightness −/+, 223/224 speed −/+, 225 colour).
    Light { code: u8 },
}

/// Remap a key (`usage` = the physical key's HID usage) on a layer.
pub fn key_set(layer: u8, usage: u8, action: &KeyAction) -> Vec<u8> {
    let mut a = vec![layer.min(3), usage];
    match *action {
        KeyAction::Key { usage: u } => {
            // Modifier keys use their own action type.
            a.push(if (224..=230).contains(&u) { 2 } else { 1 });
            a.push(u);
        }
        KeyAction::Media { usage: u } => a.extend_from_slice(&[3, u as u8, (u >> 8) as u8]),
        KeyAction::Combo { mods, usage: u } => a.extend_from_slice(&[4, mods, 0, u]),
        KeyAction::Light { code } => a.extend_from_slice(&[8, code]),
    }
    body(b"LYSET", &a)
}

/// Put one key back to what it does by default.
pub fn key_reset(usage: u8) -> Vec<u8> {
    body(b"REKEY", &[usage, 0, 0])
}

/// Factory reset of key mapping and lighting (what Stream Dock's "Factory Default" sends).
pub fn factory_reset() -> Vec<Vec<u8>> {
    vec![body(b"LYRST", &[255, 0, 0]), body(b"REREC", &[0, 0])]
}

/// The keyboard's current settings, from its `DEVC` answer.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KbInfo {
    pub effect: Option<u8>,
    pub speed: Option<u8>,
    pub brightness: Option<u8>,
    /// true = macOS layout.
    pub mac: Option<bool>,
    pub firmware: Option<String>,
    /// Custom colour on (otherwise rainbow).
    pub custom_color: Option<bool>,
    /// [hue 0–360, saturation 0–100, value 0–100] when the firmware reports it.
    pub hsv: Option<[u16; 3]>,
    /// Idle seconds before the lights go off; None = never.
    pub sleep: Option<u32>,
    pub sleep_known: bool,
}

/// Something the keyboard told us.
#[derive(Debug, Clone, PartialEq)]
pub enum KbReply {
    Info(KbInfo),
    /// Action type per key usage id for one layer (0 = default).
    LayerDump { layer: u8, actions: Vec<u8> },
    /// What one key does.
    Key { layer: u8, usage: u8, action: Option<KeyAction> },
}

/// Recognise keyboard answers. `buf` may start with the report id.
pub fn parse_reply(buf: &[u8]) -> Option<KbReply> {
    let starts = |at: usize, tag: &[u8]| buf.len() >= at + tag.len() && &buf[at..at + tag.len()] == tag;
    let base = [0usize, 1].into_iter().find(|&b| starts(b, b"DEVC") || starts(b, b"LYDMP") || starts(b, b"LYGET"))?;
    let d = &buf[base..];
    if d.starts_with(b"DEVC") {
        return parse_devc(d).map(KbReply::Info);
    }
    if d.starts_with(b"LYDMP") {
        let layer = *d.get(5)?;
        let actions = d.get(6..262)?.to_vec();
        return Some(KbReply::LayerDump { layer, actions });
    }
    // LYGET
    let (layer, usage, kind) = (*d.get(5)?, *d.get(6)?, *d.get(7)?);
    let p = |i: usize| d.get(8 + i).copied().unwrap_or(0);
    let action = match kind {
        1 | 2 => Some(KeyAction::Key { usage: p(0) }),
        3 => Some(KeyAction::Media { usage: p(0) as u16 | (p(1) as u16) << 8 }),
        4 => Some(KeyAction::Combo { mods: p(0), usage: p(2) }),
        8 => Some(KeyAction::Light { code: p(0) }),
        _ => None,
    };
    Some(KbReply::Key { layer, usage, action })
}

fn parse_devc(d: &[u8]) -> Option<KbInfo> {
    // Older firmware: fixed bytes. Newer: JSON after the header.
    if d.len() > 11 && d[9] != 0 {
        let fw_end = d[11..].iter().position(|&b| b == 0).map(|p| 11 + p).unwrap_or(d.len());
        return Some(KbInfo {
            effect: Some(d[7]),
            speed: Some(d[8]),
            mac: Some(d[9] == b'M'),
            brightness: Some(d[10]),
            firmware: Some(String::from_utf8_lossy(&d[11..fw_end]).to_string()).filter(|s| !s.is_empty()),
            ..Default::default()
        });
    }
    let start = d.iter().position(|&b| b == b'{')?;
    let end = d.iter().rposition(|&b| b == b'}')?;
    let v: serde_json::Value = serde_json::from_slice(d.get(start..=end)?).ok()?;
    let led = &v["led_info"];
    let num = |x: &serde_json::Value| x.as_u64();
    let hsv = led["hsv"].as_array().filter(|a| a.len() >= 3).map(|a| {
        let g = |i: usize| a[i].as_u64().unwrap_or(0);
        // Firmware stores saturation/value as 0–255.
        [g(0).min(360) as u16, (g(1) * 100 / 255).min(100) as u16, (g(2) * 100 / 255).min(100) as u16]
    });
    let os = v["os"].as_str().map(|s| s.to_string()).or_else(|| v["os"][0].as_str().map(|s| s.to_string()));
    let slpt = num(&v["slpt"]);
    Some(KbInfo {
        effect: num(&led["mode"]).map(|x| x as u8),
        speed: num(&led["speed"]).map(|x| x as u8),
        brightness: num(&led["brightness"]).map(|x| x.min(100) as u8),
        mac: os.map(|s| s.starts_with('M')),
        firmware: v["version"].as_str().map(|s| s.to_string()),
        custom_color: num(&led["flag"]).map(|f| f != 0),
        hsv,
        sleep: slpt.filter(|&s| s != 0 && s < u32::MAX as u64).map(|s| s as u32),
        sleep_known: slpt.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_commands_like_stream_dock() {
        assert_eq!(effect(3), b"LMOD\0\x03".to_vec());
        assert_eq!(speed(4), b"LSPD\0\x04\0\0".to_vec());
        assert_eq!(brightness(80), b"LLUM\0\x50\0\0".to_vec());
        assert_eq!(os(true), b"CPOS\0M\0\0".to_vec());
        assert_eq!(color(true, [255, 0, 0], 300, 100, 50), vec![b'C', b'O', b'L', b'O', b'R', 1, 255, 0, 0, 1, 44, 255, 127, 0, 0]);
        assert_eq!(sleep(Some(300)), vec![b'S', b'L', b'P', b'T', 0, 0, 0, 1, 44, 0, 0]);
        assert_eq!(sleep(None)[5..9], [255, 255, 255, 255]);
        assert_eq!(key_set(1, 41, &KeyAction::Key { usage: 57 }), b"LYSET\x01\x29\x01\x39".to_vec());
        assert_eq!(key_set(0, 41, &KeyAction::Key { usage: 225 })[7], 2);
        assert_eq!(key_set(0, 58, &KeyAction::Media { usage: 0x223 }), b"LYSET\0\x3a\x03\x23\x02".to_vec());
        assert_eq!(key_set(0, 58, &KeyAction::Combo { mods: 10, usage: 22 }), b"LYSET\0\x3a\x04\x0a\0\x16".to_vec());
        assert_eq!(key_get(2, 4), b"LYGET\x02\x04".to_vec());
    }

    #[test]
    fn parses_replies() {
        let mut r = vec![4u8];
        r.extend_from_slice(b"DEVC\0\0\0\0\0\0\0");
        r.extend_from_slice(br#"{"led_info":{"mode":3,"speed":2,"brightness":70,"flag":1,"hsv":[240,255,128]},"os":["M"],"version":"V3.K1_PRO.03.006","slpt":600}"#);
        r.resize(512, 0);
        let KbReply::Info(i) = parse_reply(&r).unwrap() else { panic!() };
        assert_eq!((i.effect, i.speed, i.brightness, i.mac, i.custom_color), (Some(3), Some(2), Some(70), Some(true), Some(true)));
        assert_eq!(i.hsv, Some([240, 100, 50]));
        assert_eq!(i.sleep, Some(600));
        assert_eq!(i.firmware.as_deref(), Some("V3.K1_PRO.03.006"));

        let mut bin = b"DEVC\0\0\x01\x05\x03W\x64V3.K1".to_vec();
        bin.resize(64, 0);
        let KbReply::Info(i) = parse_reply(&bin).unwrap() else { panic!() };
        assert_eq!((i.effect, i.speed, i.mac, i.brightness, i.firmware.as_deref()), (Some(5), Some(3), Some(false), Some(100), Some("V3.K1")));

        let mut d = b"LYDMP\x02".to_vec();
        d.extend(std::iter::repeat(0).take(256));
        d[6 + 41] = 1;
        let KbReply::LayerDump { layer, actions } = parse_reply(&d).unwrap() else { panic!() };
        assert_eq!((layer, actions.len(), actions[41]), (2, 256, 1));

        let g = b"\x04LYGET\x00\x3a\x03\x23\x02\x00";
        assert_eq!(parse_reply(g), Some(KbReply::Key { layer: 0, usage: 58, action: Some(KeyAction::Media { usage: 0x223 }) }));
        assert!(parse_reply(b"ACK\0\0OK").is_none());
    }
}
