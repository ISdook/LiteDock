//! Mirabox K1 Pro HID protocol.
//!
//! Sources: Mirabox's official StreamDock-Device-SDK (K1Pro.py: report id 0x04,
//! 1025-byte output reports, 64x64 JPEG keys rotated 90° clockwise, input codes)
//! and the reverse-engineered "CRT" command set documented by the mirajazz crate.

/// (vendor id, product id) pairs that identify a K1 Pro.
pub const DEVICE_IDS: &[(u16, u16)] = &[
    (0x6603, 0x1015), // K1 Pro (US)
    (0x6603, 0x1019), // K1 Pro (EU)
    (0x5548, 0x1025), // K1 Pro (alt. VID)
];

/// HID usage page of the LCD-key interface (other interfaces are the normal keyboard).
pub const USAGE_PAGE: u16 = 0xFFA0;

pub const KEY_COUNT: usize = 6;
pub const KNOB_COUNT: usize = 3;
pub const KEY_SIZE: u32 = 64;

/// Default output report size in bytes, including the report id (K1 Pro: 1025).
pub const REPORT_LEN: usize = 1025;
/// Report ids to try, in order. The SDK uses 0x04 for the K1 Pro.
pub const REPORT_IDS: &[u8] = &[0x04, 0x00];
/// Size of an input report buffer.
pub const INPUT_LEN: usize = 1025;

/// How packets are framed for this device.
///
/// Every packet is `report_len` bytes: report id + payload. Image data is sent in
/// chunks of `report_len - 1` bytes, minus one more when the report id is non-zero
/// (the last byte of each packet is then padding). This mirrors Mirabox's own
/// transport library (`TransportSession::chunkSize() - 1`); sending 1024 bytes per
/// packet to a K1 Pro makes it drop one byte of every chunk and garbles images.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Framing {
    pub report_id: u8,
    /// Total bytes per packet, including the report id.
    pub report_len: usize,
}

impl Framing {
    pub fn new(report_id: u8, report_len: usize) -> Framing {
        Framing { report_id, report_len: report_len.clamp(65, 4097) }
    }

    /// Image bytes carried by each data packet.
    pub fn chunk(&self) -> usize {
        self.report_len - 1 - usize::from(self.report_id != 0)
    }

    /// A `CRT\0\0` command packet with this body (keyboard settings use these too).
    pub fn command(&self, body: &[u8]) -> Vec<u8> {
        self.packet(body)
    }

    fn packet(&self, body: &[u8]) -> Vec<u8> {
        let mut v = vec![0u8; self.report_len];
        v[0] = self.report_id;
        v[1..4].copy_from_slice(b"CRT");
        // v[4], v[5] stay 0
        let n = body.len().min(self.report_len - 6);
        v[6..6 + n].copy_from_slice(&body[..n]);
        v
    }

    /// Wakes the screen / switches the device to host-controlled display.
    pub fn wake(&self) -> Vec<u8> {
        self.packet(b"DIS")
    }

    /// Brightness 0-100.
    pub fn brightness(&self, percent: u8) -> Vec<u8> {
        self.packet(&[b'L', b'I', b'G', 0, 0, percent.min(100)])
    }

    /// Clear one key slot (see [`slot_for_key`]) or all keys (0xFF).
    pub fn clear(&self, slot: u8) -> Vec<u8> {
        self.packet(&[b'C', b'L', b'E', 0, 0, 0, slot])
    }

    /// Commit / refresh the display after image or clear commands.
    pub fn commit(&self) -> Vec<u8> {
        self.packet(b"STP")
    }

    /// Heartbeat so the device keeps showing our images.
    pub fn keep_alive(&self) -> Vec<u8> {
        self.packet(b"CONNECT")
    }

    /// Screen off.
    pub fn sleep(&self) -> Vec<u8> {
        self.packet(b"HAN")
    }

    /// Packets that upload one JPEG to a key slot. Must be followed by [`Framing::commit`].
    pub fn image(&self, slot: u8, jpeg: &[u8]) -> Vec<Vec<u8>> {
        let len = jpeg.len();
        let mut out = vec![self.packet(&[b'B', b'A', b'T', 0, 0, (len >> 8) as u8, len as u8, slot])];
        for chunk in jpeg.chunks(self.chunk()) {
            let mut v = vec![0u8; self.report_len];
            v[0] = self.report_id;
            v[1..1 + chunk.len()].copy_from_slice(chunk);
            out.push(v);
        }
        out
    }
}

/// Device slot for a key, by position (0 = top-left, row by row, 5 = bottom-right).
///
/// The K1 Pro numbers its screens the same way it numbers key presses, which is
/// not left-to-right: top row = 5, 3, 1 and bottom row = 6, 4, 2 (confirmed on a real K1 Pro).
pub fn slot_for_key(index: usize) -> u8 {
    [5, 3, 1, 6, 4, 2][index.min(5)]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Input {
    Key { index: usize, pressed: bool },
    KnobPress { knob: usize, pressed: bool },
    KnobTurn { knob: usize, dir: i8 },
}

/// Parses an input report. Accepts buffers with or without a leading report-id byte.
pub fn parse_input(buf: &[u8]) -> Option<Input> {
    let base = if buf.len() >= 3 && &buf[0..3] == b"ACK" {
        0
    } else if buf.len() >= 4 && &buf[1..4] == b"ACK" {
        1
    } else {
        return None;
    };
    let code = *buf.get(base + 9)?;
    let state = *buf.get(base + 10)?;
    if state > 1 {
        return None;
    }
    let pressed = state == 1;
    let key = match code {
        0x05 => Some(0),
        0x03 => Some(1),
        0x01 => Some(2),
        0x06 => Some(3),
        0x04 => Some(4),
        0x02 => Some(5),
        _ => None,
    };
    if let Some(index) = key {
        return Some(Input::Key { index, pressed });
    }
    let knob_press = match code {
        0x25 => Some(0),
        0x30 => Some(1),
        0x31 => Some(2),
        _ => None,
    };
    if let Some(knob) = knob_press {
        return Some(Input::KnobPress { knob, pressed });
    }
    let turn = match code {
        0x50 => Some((0, -1)),
        0x51 => Some((0, 1)),
        0x60 => Some((1, -1)),
        0x61 => Some((1, 1)),
        0x90 => Some((2, -1)),
        0x91 => Some((2, 1)),
        _ => None,
    };
    if let Some((knob, dir)) = turn {
        // The SDK only treats state 0 as a rotation tick.
        if state != 0 {
            return None;
        }
        return Some(Input::KnobTurn { knob, dir });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(code: u8, state: u8, with_id: bool) -> Vec<u8> {
        let mut v = vec![0u8; 512];
        v[0..3].copy_from_slice(b"ACK");
        v[9] = code;
        v[10] = state;
        if with_id {
            v.insert(0, 4);
        }
        v
    }

    #[test]
    fn parses_keys_and_knobs() {
        assert_eq!(parse_input(&report(0x05, 1, false)), Some(Input::Key { index: 0, pressed: true }));
        assert_eq!(parse_input(&report(0x02, 0, true)), Some(Input::Key { index: 5, pressed: false }));
        assert_eq!(parse_input(&report(0x30, 1, true)), Some(Input::KnobPress { knob: 1, pressed: true }));
        assert_eq!(parse_input(&report(0x91, 0, true)), Some(Input::KnobTurn { knob: 2, dir: 1 }));
        assert_eq!(parse_input(&report(0x50, 0, false)), Some(Input::KnobTurn { knob: 0, dir: -1 }));
        assert_eq!(parse_input(&report(0x50, 1, false)), None);
        assert_eq!(parse_input(&[0u8; 32]), None);
    }

    #[test]
    fn builds_packets() {
        // K1 Pro: report id 4, 1025-byte reports -> 1023 image bytes per packet.
        let f = Framing::new(4, 1025);
        assert_eq!(f.chunk(), 1023);
        let p = f.brightness(80);
        assert_eq!(p.len(), 1025);
        assert_eq!(&p[0..12], &[4, b'C', b'R', b'T', 0, 0, b'L', b'I', b'G', 0, 0, 80]);
        let img: Vec<u8> = (0..2500u32).map(|i| (i % 251) as u8 + 1).collect();
        let ps = f.image(3, &img);
        assert_eq!(ps.len(), 1 + 3);
        assert_eq!(&ps[0][6..14], &[b'B', b'A', b'T', 0, 0, 0x09, 0xC4, 3]);
        assert!(ps.iter().all(|p| p.len() == 1025 && p[0] == 4));
        // every data packet: id + 1023 data + zero pad
        assert!(ps[1..3].iter().all(|p| p[1024] == 0));
        let data: Vec<u8> = ps[1..].iter().flat_map(|p| p[1..1024].to_vec()).take(2500).collect();
        assert_eq!(data, img);
        // Devices without a report id use the whole payload (mirajazz behaviour).
        assert_eq!(Framing::new(0, 1025).chunk(), 1024);
    }

    #[test]
    fn slots_match_input_codes() {
        // Pressing a key reports the same code that addresses its screen.
        for code in 1u8..=6 {
            let mut v = vec![0u8; 512];
            v[0..3].copy_from_slice(b"ACK");
            v[9] = code;
            v[10] = 1;
            let Some(Input::Key { index, .. }) = parse_input(&v) else { panic!() };
            assert_eq!(slot_for_key(index), code);
        }
    }
}
