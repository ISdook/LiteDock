//! Configuration and runtime state.

use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::protocol::{KEY_COUNT, KNOB_COUNT};

pub fn new_id() -> String {
    let mut b = [0u8; 8];
    let _ = getrandom::getrandom(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Combo {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub win: bool,
    /// Windows virtual-key code, 0 = modifiers only.
    #[serde(default)]
    pub vk: u16,
}

impl Combo {
    pub fn is_empty(&self) -> bool {
        self.vk == 0 && !self.ctrl && !self.shift && !self.alt && !self.win
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKey {
    PlayPause,
    Next,
    Prev,
    Stop,
    VolumeUp,
    VolumeDown,
    Mute,
}

impl MediaKey {
    pub fn is_volume(self) -> bool {
        matches!(self, MediaKey::VolumeUp | MediaKey::VolumeDown | MediaKey::Mute)
    }
}

/// Whose sound Volume up / Volume down / Mute change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AudioTarget {
    /// The whole PC (the default speakers / headphones), like the volume keys.
    #[default]
    Default,
    /// One output device, whether or not it's the default one.
    Device {
        id: String,
        #[serde(default)]
        name: String,
    },
    /// The default microphone.
    Mic,
    /// The app whose window is in front.
    Focused,
    /// One app, matched by its program file name (e.g. `spotify.exe`), on every output device.
    App {
        exe: String,
        #[serde(default)]
        name: String,
    },
}

impl AudioTarget {
    pub fn is_default(&self) -> bool {
        *self == AudioTarget::Default
    }
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// An action provided by a Stream Deck / Stream Dock compatible plugin.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRef {
    /// Action UUID from the plugin manifest (e.g. `com.hotspot.streamdock.discord.mute`).
    pub uuid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "empty_object")]
    pub settings: serde_json::Value,
    #[serde(default)]
    pub state: u32,
}

fn empty_object() -> serde_json::Value {
    serde_json::Value::Object(Default::default())
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    #[default]
    None,
    Hotkey {
        combos: Vec<Combo>,
    },
    Open {
        path: String,
        #[serde(default)]
        args: String,
    },
    Website {
        url: String,
    },
    Text {
        text: String,
    },
    Media {
        key: MediaKey,
        /// For the volume keys: whose sound to change.
        #[serde(default, skip_serializing_if = "AudioTarget::is_default")]
        target: AudioTarget,
        /// For volume up / down: percent per step (0 = Windows' own 2 %).
        #[serde(default, skip_serializing_if = "is_zero")]
        step: u8,
    },
    Command {
        command: String,
    },
    NextPage,
    PrevPage,
    NextScene,
    PrevScene,
    #[serde(rename_all = "camelCase")]
    GoToScene {
        scene_id: String,
    },
    GoToPage {
        page: usize,
    },
    Brightness {
        delta: i32,
    },
    /// Mouse wheel: `delta` notches, positive = down (or right when `horizontal`).
    Scroll {
        delta: i32,
        #[serde(default)]
        horizontal: bool,
    },
    /// K1 Pro keyboard lighting / layout (Stream Dock's built-in K1 Pro keys).
    Keyboard {
        op: KbdOp,
    },
    /// Several actions in a row (Stream Dock's "Multi Action").
    #[serde(rename_all = "camelCase")]
    Multi {
        steps: Vec<Action>,
        /// Pause between steps, in milliseconds.
        #[serde(default)]
        delay_ms: u32,
    },
    /// Plugin action (Stream Deck / Stream Dock SDK).
    Plugin(PluginRef),
    /// Old LiteDock (<0.2) placeholder for plugin actions; migrated to `Plugin` on load.
    Unsupported {
        uuid: String,
        name: String,
    },
}

/// What a [`Action::Keyboard`] key does to the keyboard part of the K1 Pro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KbdOp {
    BrightnessUp,
    BrightnessDown,
    SpeedUp,
    SpeedDown,
    NextEffect,
    PrevEffect,
    /// Switch between the Windows and Mac layout.
    ToggleOs,
}

impl Action {
    /// A media key acting on the whole PC.
    pub fn media(key: MediaKey) -> Action {
        Action::Media { key, target: AudioTarget::Default, step: 0 }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TitlePos {
    Top,
    Middle,
    #[default]
    Bottom,
}

/// How an image fills the key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImageFit {
    /// Whole image visible (letterboxed on the background colour).
    #[default]
    Fit,
    /// Fill the key, cropping the edges.
    Fill,
    /// Stretch to the key.
    Stretch,
}

fn white() -> String {
    "#ffffff".into()
}
fn black() -> String {
    "#000000".into()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Button {
    #[serde(default)]
    pub title: String,
    #[serde(default = "white")]
    pub title_color: String,
    #[serde(default)]
    pub title_pos: TitlePos,
    /// File name inside the app's images folder.
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub image_fit: ImageFit,
    #[serde(default = "black")]
    pub bg_color: String,
    #[serde(default)]
    pub action: Action,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Knob {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub left: Action,
    #[serde(default)]
    pub right: Action,
    #[serde(default)]
    pub press: Action,
    /// A plugin dial action (gets dialRotate / dialDown / dialUp). Overrides left/right/press.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<PluginRef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    #[serde(default = "new_id")]
    pub id: String,
    #[serde(default)]
    pub keys: Vec<Option<Button>>,
    #[serde(default)]
    pub knobs: Vec<Option<Knob>>,
}

impl Default for Page {
    fn default() -> Self {
        Page { id: new_id(), keys: vec![None; KEY_COUNT], knobs: vec![None; KNOB_COUNT] }
    }
}

impl Page {
    pub fn normalize(&mut self) {
        self.keys.resize(KEY_COUNT, None);
        self.knobs.resize(KNOB_COUNT, None);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    #[serde(default = "new_id")]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub pages: Vec<Page>,
}

fn default_brightness() -> u8 {
    80
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_brightness")]
    pub brightness: u8,
    /// Play animated GIFs on the keys.
    #[serde(default = "yes")]
    pub animations: bool,
    #[serde(default = "yes")]
    pub auto_update: bool,
    #[serde(default = "yes")]
    pub start_with_windows: bool,
    /// "auto" (download, install when idle), "download" (download, ask), "notify", "off".
    /// Missing in older configs: follows `auto_update`.
    #[serde(default)]
    pub update_mode: Option<String>,
    /// Hours between update checks.
    #[serde(default = "six")]
    pub update_every_hours: u32,
    /// Show the What's new panel after an update.
    #[serde(default = "yes")]
    pub show_whats_new: bool,
    /// Open the editor when LiteDock is started by hand (not at Windows start).
    #[serde(default = "yes")]
    pub open_editor_on_start: bool,
    /// Look of the app: "dark", "oled" or "glass" (Liquid Glass as a theme of its own). (Light and System were removed in 0.5.5; old values read as dark.)
    #[serde(default = "dark")]
    pub theme: String,
    /// Custom accent colour ("#rrggbb"); None = LiteDock's default steel blue.
    #[serde(default)]
    pub accent: Option<String>,
    /// Surface material: "liquid" (Liquid Glass), "frosted" or "solid". None = not chosen yet (configs from
    /// before 0.5.6: the editor keeps what was picked in its old Glass effects switch).
    #[serde(default)]
    pub glass: Option<String>,
    /// Liquid Glass strength, 0–100 (blur, edge bending, rims and glow); None = the default, 50.
    #[serde(default)]
    pub glass_strength: Option<u8>,
    /// Zoom of the editor window in percent (Ctrl + / Ctrl - / Ctrl 0, Ctrl + wheel, Settings); None = 100.
    #[serde(default)]
    pub zoom: Option<u16>,
}

/// The zoom steps the editor offers, in percent (Ctrl + and Ctrl - move between them).
pub const ZOOM_STEPS: [u16; 9] = [67, 75, 80, 90, 100, 110, 125, 140, 150];

fn dark() -> String {
    "dark".into()
}

impl Settings {
    /// The theme mode, falling back to dark for anything else (including the old "light" and "system").
    pub fn theme_mode(&self) -> &str {
        match self.theme.as_str() {
            "oled" => "oled",
            "glass" => "glass",
            _ => "dark",
        }
    }

    /// The surface material if it's one LiteDock knows ("liquid", "frosted" or "solid"); None otherwise.
    pub fn glass_mode(&self) -> Option<&str> {
        match self.glass.as_deref() {
            Some(g @ ("liquid" | "frosted" | "solid")) => Some(g),
            _ => None,
        }
    }

    /// Editor zoom in percent, kept within 67–150 (100 when unset).
    pub fn zoom_percent(&self) -> u16 {
        self.zoom.unwrap_or(100).clamp(ZOOM_STEPS[0], ZOOM_STEPS[ZOOM_STEPS.len() - 1])
    }

    /// Liquid Glass strength, 0–100 (50 when unset; larger saved values are capped at 100).
    pub fn glass_strength(&self) -> u8 {
        self.glass_strength.unwrap_or(50).min(100)
    }

    /// The accent colour if it's a valid "#rrggbb" (anything else = the default).
    pub fn accent_hex(&self) -> Option<String> {
        let a = self.accent.as_deref()?.trim().to_ascii_lowercase();
        (a.len() == 7 && a.starts_with('#') && a[1..].chars().all(|c| c.is_ascii_hexdigit())).then_some(a)
    }
}

fn six() -> u32 {
    6
}

impl Settings {
    pub fn update_mode(&self) -> &str {
        match self.update_mode.as_deref() {
            Some(m @ ("auto" | "download" | "notify" | "off")) => m,
            _ if self.auto_update => "auto",
            _ => "notify",
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            brightness: 80,
            animations: true,
            auto_update: true,
            start_with_windows: true,
            update_mode: None,
            update_every_hours: 6,
            show_whats_new: true,
            open_editor_on_start: true,
            theme: dark(),
            accent: None,
            glass: None,
            glass_strength: None,
            zoom: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub scenes: Vec<Scene>,
}

fn one() -> u32 {
    1
}

/// Knobs the K1 Pro ships with: scenes / volume / pages.
pub fn default_knobs() -> Vec<Option<Knob>> {
    vec![
        Some(Knob { title: "Scenes".into(), left: Action::PrevScene, right: Action::NextScene, ..Default::default() }),
        Some(Knob {
            title: "Volume".into(),
            left: Action::media(MediaKey::VolumeDown),
            right: Action::media(MediaKey::VolumeUp),
            press: Action::media(MediaKey::Mute),
            plugin: None,
        }),
        Some(Knob { title: "Pages".into(), left: Action::PrevPage, right: Action::NextPage, ..Default::default() }),
    ]
}

impl Default for Config {
    fn default() -> Self {
        let mut page = Page::default();
        page.knobs = default_knobs();
        Config {
            version: 1,
            settings: Settings::default(),
            scenes: vec![Scene { id: new_id(), name: "Main".into(), pages: vec![page] }],
        }
    }
}

impl Config {
    /// Makes sure every scene has at least one page and every page has 6 keys / 3 knobs.
    pub fn normalize(&mut self) {
        if self.scenes.is_empty() {
            *self = Config { settings: self.settings.clone(), ..Config::default() };
        }
        for s in &mut self.scenes {
            if s.pages.is_empty() {
                let mut p = Page::default();
                p.knobs = default_knobs();
                s.pages.push(p);
            }
            for p in &mut s.pages {
                p.normalize();
                // Migrate pre-0.2 plugin placeholders.
                let fix = |a: &mut Action| {
                    if let Action::Unsupported { uuid, name } = a {
                        *a = Action::Plugin(PluginRef { uuid: uuid.clone(), name: name.clone(), settings: empty_object(), state: 0 });
                    }
                    // Stream Dock built-ins imported by LiteDock < 0.4 as "plugin not installed".
                    if let Action::Plugin(pr) = a {
                        if let Some(n) = crate::builtin::native(&pr.uuid, &pr.settings, &pr.name) {
                            *a = n.key;
                        }
                    }
                };
                for b in p.keys.iter_mut().flatten() {
                    fix(&mut b.action);
                }
                for k in p.knobs.iter_mut().flatten() {
                    if let Some(n) = k.plugin.as_ref().and_then(|pr| crate::builtin::native(&pr.uuid, &pr.settings, &pr.name)) {
                        k.plugin = None;
                        (k.left, k.right, k.press) = n.knob;
                    }
                    fix(&mut k.left);
                    fix(&mut k.right);
                    fix(&mut k.press);
                }
            }
        }
    }

    pub fn load(path: &Path) -> Config {
        let mut c = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Config>(&b).ok())
            .unwrap_or_default();
        c.normalize();
        c
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_atomic(path, &serde_json::to_vec_pretty(self).unwrap())
    }

    /// Add imported scenes. Scene and page ids already in use get new ones (plugins find their key by page
    /// id), and "switch to scene" actions inside the imported scenes follow.
    pub fn append_scenes(&mut self, mut scenes: Vec<Scene>) {
        let mut pages: std::collections::HashSet<String> = self.scenes.iter().flat_map(|s| s.pages.iter().map(|p| p.id.clone())).collect();
        let mut renamed = std::collections::HashMap::new();
        for sc in &mut scenes {
            if self.scene_index(&sc.id).is_some() {
                let id = new_id();
                renamed.insert(std::mem::replace(&mut sc.id, id.clone()), id);
            }
            for p in &mut sc.pages {
                if !pages.insert(p.id.clone()) {
                    p.id = new_id();
                    pages.insert(p.id.clone());
                }
            }
        }
        fn follow(a: &mut Action, renamed: &std::collections::HashMap<String, String>) {
            match a {
                Action::GoToScene { scene_id } => {
                    if let Some(n) = renamed.get(scene_id) {
                        *scene_id = n.clone();
                    }
                }
                Action::Multi { steps, .. } => steps.iter_mut().for_each(|s| follow(s, renamed)),
                _ => {}
            }
        }
        for p in scenes.iter_mut().flat_map(|s| s.pages.iter_mut()) {
            for b in p.keys.iter_mut().flatten() {
                follow(&mut b.action, &renamed);
            }
            for k in p.knobs.iter_mut().flatten() {
                for a in [&mut k.left, &mut k.right, &mut k.press] {
                    follow(a, &renamed);
                }
            }
        }
        self.scenes.extend(scenes);
    }

    pub fn scene_index(&self, id: &str) -> Option<usize> {
        self.scenes.iter().position(|s| s.id == id)
    }
}

/// Where the user is. Saved on every change so the app reopens on the same scene/page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    #[serde(default)]
    pub scene_id: String,
    #[serde(default)]
    pub page: usize,
    /// Scene before the last scene switch (for "previous scene" style actions).
    #[serde(default)]
    pub last_scene_id: String,
}

impl AppState {
    pub fn load(path: &Path) -> AppState {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_atomic(path, &serde_json::to_vec_pretty(self).unwrap())
    }

    /// Clamp to something that exists in `cfg`.
    pub fn fix(&mut self, cfg: &Config) {
        let si = cfg.scene_index(&self.scene_id).unwrap_or(0);
        self.scene_id = cfg.scenes[si].id.clone();
        let n = cfg.scenes[si].pages.len();
        if self.page >= n {
            self.page = n - 1;
        }
    }
}

pub fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    #[test]
    fn zoom_is_kept_in_range() {
        let mut s = super::Settings::default();
        assert_eq!(s.zoom_percent(), 100);
        s.zoom = Some(10);
        assert_eq!(s.zoom_percent(), 67);
        s.zoom = Some(400);
        assert_eq!(s.zoom_percent(), 150);
        s.zoom = Some(125);
        assert_eq!(s.zoom_percent(), 125);
        // old configs without the field read as 100%
        let c: super::Config = serde_json::from_str(r#"{"settings":{"theme":"oled"}}"#).unwrap();
        assert_eq!(c.settings.zoom_percent(), 100);
    }

    use super::*;

    #[test]
    fn appended_scenes_get_unique_ids() {
        let mut cfg = Config::default();
        let mut copy = cfg.scenes[0].clone();
        copy.pages[0].keys[0] = Some(Button { action: Action::GoToScene { scene_id: copy.id.clone() }, ..Default::default() });
        cfg.append_scenes(vec![copy]);
        let (a, b) = (&cfg.scenes[0], &cfg.scenes[1]);
        assert_ne!(a.id, b.id);
        assert_ne!(a.pages[0].id, b.pages[0].id);
        assert_eq!(b.pages[0].keys[0].as_ref().unwrap().action, Action::GoToScene { scene_id: b.id.clone() });
    }

    #[test]
    fn glass_setting_default_and_validate() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.glass_mode(), None);
        for g in ["liquid", "frosted", "solid"] {
            let s: Settings = serde_json::from_str(&format!(r#"{{"glass":"{g}"}}"#)).unwrap();
            assert_eq!(s.glass_mode(), Some(g));
        }
        let s: Settings = serde_json::from_str(r#"{"glass":"chrome"}"#).unwrap();
        assert_eq!(s.glass_mode(), None);
        assert_eq!(s.glass_strength(), 50);
        let s: Settings = serde_json::from_str(r#"{"glassStrength":80}"#).unwrap();
        assert_eq!(s.glass_strength(), 80);
        let s: Settings = serde_json::from_str(r#"{"glassStrength":250}"#).unwrap();
        assert_eq!(s.glass_strength(), 100);
        // Saved back as written (camelCase key, same value), so a round trip keeps the choice.
        let s: Settings = serde_json::from_str(r#"{"glass":"frosted"}"#).unwrap();
        assert!(serde_json::to_string(&s).unwrap().contains(r#""glass":"frosted""#));
    }

    #[test]
    fn theme_settings_default_and_validate() {
        // Configs from before themes: Dark with the default accent (looks the same as before).
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!((s.theme_mode(), s.accent_hex()), ("dark", None));
        let s: Settings = serde_json::from_str(r##"{"theme":"oled","accent":"#FFFF00"}"##).unwrap();
        assert_eq!((s.theme_mode(), s.accent_hex()), ("oled", Some("#ffff00".into())));
        let s: Settings = serde_json::from_str(r#"{"theme":"glass"}"#).unwrap();
        assert_eq!(s.theme_mode(), "glass");
        let s: Settings = serde_json::from_str(r##"{"theme":"neon","accent":"red"}"##).unwrap();
        assert_eq!((s.theme_mode(), s.accent_hex()), ("dark", None));
        // Light and System were removed: configs that saved them open in Dark.
        for old in ["light", "system"] {
            let s: Settings = serde_json::from_str(&format!(r#"{{"theme":"{old}"}}"#)).unwrap();
            assert_eq!(s.theme_mode(), "dark");
        }
    }

    #[test]
    fn media_volume_target_json() {
        // Old files have no target / step: the whole PC, Windows' own step.
        let a: Action = serde_json::from_str(r#"{"type":"media","key":"volumeUp"}"#).unwrap();
        assert_eq!(a, Action::media(MediaKey::VolumeUp));
        assert_eq!(serde_json::to_string(&a).unwrap(), r#"{"type":"media","key":"volumeUp"}"#);
        let app = Action::Media { key: MediaKey::VolumeDown, target: AudioTarget::App { exe: "spotify.exe".into(), name: "Spotify".into() }, step: 5 };
        let json = serde_json::to_string(&app).unwrap();
        assert_eq!(json, r#"{"type":"media","key":"volumeDown","target":{"kind":"app","exe":"spotify.exe","name":"Spotify"},"step":5}"#);
        assert_eq!(serde_json::from_str::<Action>(&json).unwrap(), app);
        let f: Action = serde_json::from_str(r#"{"type":"media","key":"mute","target":{"kind":"focused"}}"#).unwrap();
        assert!(matches!(f, Action::Media { target: AudioTarget::Focused, .. }));
    }
}
