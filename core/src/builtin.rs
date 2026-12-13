//! Actions that are built into the Mirabox Stream Dock app itself (not plugins you can
//! download): K1 Pro lighting keys, the Win/Mac switch, Multimedia and device brightness.
//! LiteDock runs them itself.

use serde_json::Value;

use crate::model::{Action, KbdOp, MediaKey};

/// A built-in action as LiteDock runs it.
#[derive(Debug, Clone, PartialEq)]
pub struct Native {
    /// On a key (or a knob press).
    pub key: Action,
    /// On a knob: turn left, turn right, press.
    pub knob: (Action, Action, Action),
    /// The exact meaning was guessed (the import report asks the user to check it).
    pub guess: bool,
}

const PREFIX: &str = "com.hotspot.streamdock.";

/// One of Stream Dock's built-in device keys (`com.hotspot.streamdock.device.*`, e.g. a
/// K1 Pro RGB or Win/Mac key) that [`native`] doesn't map. They aren't plugins, so they're
/// flagged ⚠ instead of being listed as plugins to install.
pub fn is_unsupported_device_key(uuid: &str) -> bool {
    let Some(short) = uuid.strip_prefix(PREFIX) else { return false };
    short.to_ascii_lowercase().starts_with("device.") && native(uuid, &Value::Null, "").is_none()
}

/// Stream Dock's "Multi Action" (a list of actions run one after another).
pub fn is_multi_action(uuid: &str) -> bool {
    uuid.strip_prefix(PREFIX).is_some_and(|s| s.starts_with("multiactions."))
}

fn kbd(op: KbdOp) -> Action {
    Action::Keyboard { op }
}

fn pair(down: KbdOp, up: KbdOp, on: KbdOp) -> Native {
    Native { key: kbd(on), knob: (kbd(down), kbd(up), Action::None), guess: false }
}

fn idx(settings: &Value) -> Option<i64> {
    settings.get("actionIdx").and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())))
}

/// Media key named in a text (a title, an image file name, a setting).
fn media_in(text: &str) -> Option<MediaKey> {
    let t = text.to_ascii_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| t.contains(x));
    Some(if has(&["play", "pause"]) {
        MediaKey::PlayPause
    } else if has(&["prev", "last", "back"]) {
        MediaKey::Prev
    } else if has(&["next", "skip", "forward"]) {
        MediaKey::Next
    } else if has(&["stop"]) {
        MediaKey::Stop
    } else if has(&["mute"]) {
        MediaKey::Mute
    } else if has(&["vol+", "volume up", "volup", "louder"]) {
        MediaKey::VolumeUp
    } else if has(&["vol-", "volume down", "voldown", "quieter"]) {
        MediaKey::VolumeDown
    } else {
        return None;
    })
}

/// LiteDock's version of a Stream Dock built-in action, or None if `uuid` isn't one.
/// `hint` is any text that may say what the key does (its title, its image's file name).
pub fn native(uuid: &str, settings: &Value, hint: &str) -> Option<Native> {
    let short = uuid.strip_prefix(PREFIX)?;
    let low = short.to_ascii_lowercase();
    if let Some(dev) = low.strip_prefix("device.") {
        if dev == "brightness" {
            let down = idx(settings) == Some(1);
            let b = |d: i32| Action::Brightness { delta: d };
            return Some(Native { key: b(if down { -10 } else { 10 }), knob: (b(-10), b(10), Action::None), guess: false });
        }
        // K1 Pro (and similar) keyboard keys: k1proLED+, k1proLEDSPEED-, k1proLEDMODECHANGE, k1proWinqMac…
        return Some(if dev.contains("ledspeed+") {
            pair(KbdOp::SpeedDown, KbdOp::SpeedUp, KbdOp::SpeedUp)
        } else if dev.contains("ledspeed-") {
            pair(KbdOp::SpeedDown, KbdOp::SpeedUp, KbdOp::SpeedDown)
        } else if dev.contains("ledmode") {
            pair(KbdOp::PrevEffect, KbdOp::NextEffect, KbdOp::NextEffect)
        } else if dev.ends_with("led+") {
            pair(KbdOp::BrightnessDown, KbdOp::BrightnessUp, KbdOp::BrightnessUp)
        } else if dev.ends_with("led-") {
            pair(KbdOp::BrightnessDown, KbdOp::BrightnessUp, KbdOp::BrightnessDown)
        } else if dev.contains("winqmac") || dev.contains("winmac") || dev.contains("macwin") {
            Native { key: kbd(KbdOp::ToggleOs), knob: (Action::None, Action::None, kbd(KbdOp::ToggleOs)), guess: false }
        } else {
            return None;
        });
    }
    if low == "system.multimedia" {
        // The setting is a list index whose order isn't documented, so read the
        // key's title / picture / settings first and only then guess from the index.
        let mut texts: Vec<String> = vec![hint.to_string()];
        if let Some(o) = settings.as_object() {
            texts.extend(o.values().filter_map(|v| v.as_str().map(str::to_string)));
        }
        let (key, guess) = match texts.iter().find_map(|t| media_in(t)) {
            Some(k) => (k, false),
            None => {
                const ORDER: [MediaKey; 7] = [
                    MediaKey::PlayPause,
                    MediaKey::Prev,
                    MediaKey::Next,
                    MediaKey::Stop,
                    MediaKey::Mute,
                    MediaKey::VolumeUp,
                    MediaKey::VolumeDown,
                ];
                let i = idx(settings).unwrap_or(0).clamp(0, ORDER.len() as i64 - 1) as usize;
                (ORDER[i], true)
            }
        };
        let knob = if key.is_volume() {
            (Action::media(MediaKey::VolumeDown), Action::media(MediaKey::VolumeUp), Action::media(MediaKey::Mute))
        } else {
            (Action::media(MediaKey::Prev), Action::media(MediaKey::Next), Action::media(MediaKey::PlayPause))
        };
        return Some(Native { key: Action::media(key), knob, guess });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_k1_pro_keys() {
        let k = |u: &str| native(&format!("{PREFIX}device.{u}"), &json!({}), "").unwrap().key;
        assert_eq!(k("k1proLED+"), kbd(KbdOp::BrightnessUp));
        assert_eq!(k("k1proLED-"), kbd(KbdOp::BrightnessDown));
        assert_eq!(k("k1proLEDSPEED+"), kbd(KbdOp::SpeedUp));
        assert_eq!(k("k1proLEDSPEED-"), kbd(KbdOp::SpeedDown));
        assert_eq!(k("k1proLEDMODECHANGE"), kbd(KbdOp::NextEffect));
        assert_eq!(k("k1proWinqMac"), kbd(KbdOp::ToggleOs));
        assert!(native("com.someone.k1proLED+", &json!({}), "").is_none());
        assert!(native(&format!("{PREFIX}discord.mute"), &json!({}), "").is_none());
        // Device keys LiteDock doesn't know are flagged (⚠), not treated as plugins.
        assert!(is_unsupported_device_key(&format!("{PREFIX}device.k1proRGBCUSTOM")));
        assert!(!is_unsupported_device_key(&format!("{PREFIX}device.k1proLED+")));
        assert!(!is_unsupported_device_key(&format!("{PREFIX}discord.mute")));
        assert!(!is_unsupported_device_key("com.someone.device.x"));
    }

    #[test]
    fn maps_multimedia() {
        let m = |s: Value, hint: &str| native("com.hotspot.streamdock.system.multimedia", &s, hint).unwrap();
        assert_eq!(m(json!({"actionIdx": 3}), "Next song").key, Action::media(MediaKey::Next));
        let g = m(json!({"actionIdx": 0}), "");
        assert_eq!(g.key, Action::media(MediaKey::PlayPause));
        assert!(g.guess);
        assert_eq!(m(json!({"actionIdx": 5}), "").knob.1, Action::media(MediaKey::VolumeUp));
    }

    #[test]
    fn maps_device_brightness() {
        let n = native("com.hotspot.streamdock.device.brightness", &json!({"actionIdx": 1}), "").unwrap();
        assert_eq!(n.key, Action::Brightness { delta: -10 });
    }
}
