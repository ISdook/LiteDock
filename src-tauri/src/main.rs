#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod device;
mod dragdrop;
mod errlog;
mod os;
mod plugins;
mod store;
mod tray;
mod updater;

use base64::Engine as _;
use device::DevCmd;
use litedock_core::kbd;
use litedock_core::engine::Engine;
use litedock_core::importer::{self, ImportReport};
use litedock_core::model::*;
use litedock_core::protocol::Input;
use litedock_core::render::{self, FontArc, Overlay, Rendered};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

struct Paths {
    data: PathBuf,
    config: PathBuf,
    state: PathBuf,
    images: PathBuf,
    plugins: PathBuf,
}

fn plugin_dirs(p: &Paths) -> Vec<(PathBuf, &'static str)> {
    let mut v = vec![(p.plugins.clone(), "litedock")];
    if let Some(sd) = importer::default_streamdock_dir() {
        v.push((sd.join("plugins"), "streamdock"));
    }
    v
}

struct Shared {
    engine: Mutex<Engine>,
    paths: Paths,
    font: Option<FontArc>,
    dev: mpsc::Sender<DevCmd>,
    device_name: Mutex<Option<String>>,
    cache: Mutex<HashMap<String, Arc<Rendered>>>,
    previews: Mutex<HashMap<String, String>>,
    update: Mutex<Option<updater::UpdateInfo>>,
    upd: Mutex<Upd>,
    host: OnceLock<Arc<plugins::Host>>,
    kbd: Mutex<KbdState>,
    /// Held while a page is drawn and sent, so an older redraw can't land after a newer one.
    drawing: Mutex<()>,
}

/// What we know about the keyboard part (lighting, layers…), filled from its answers.
#[derive(Default)]
struct KbdState {
    info: kbd::KbInfo,
    /// Last layer table per layer (action type per key usage).
    layers: HashMap<u8, Vec<u8>>,
    keys: HashMap<(u8, u8), kbd::KeyAction>,
}

type S<'a> = State<'a, Arc<Shared>>;

impl Shared {
    fn host(&self) -> &Arc<plugins::Host> {
        self.host.get().expect("plugin host")
    }

    fn overlay(&self, context: &str) -> Option<Overlay> {
        self.host.get()?.overlays.lock().unwrap().get(context).cloned()
    }

    fn rendered(&self, b: &Button, animate: bool, ov: Option<&Overlay>) -> Arc<Rendered> {
        let ver = ov.map(|o| o.version).unwrap_or(0);
        let key = format!("{animate}|{ver}|{}", serde_json::to_string(b).unwrap_or_default());
        if let Some(r) = self.cache.lock().unwrap().get(&key) {
            return r.clone();
        }
        let r = Arc::new(render::render_button_with(b, &self.paths.images, self.font.as_ref(), animate, ov));
        let mut c = self.cache.lock().unwrap();
        if c.len() > 128 {
            c.clear();
        }
        c.insert(key, r.clone());
        r
    }

    /// Send the current page to the keyboard (and tell plugins what is showing).
    fn push_page(&self) {
        let _one_at_a_time = self.drawing.lock().unwrap_or_else(|p| p.into_inner());
        let (page, animate, instances) = {
            let e = self.engine.lock().unwrap();
            (e.page().clone(), e.cfg.settings.animations, e.instances())
        };
        if let Some(h) = self.host.get() {
            h.set_visible(instances);
        }
        let keys = page
            .keys
            .iter()
            .enumerate()
            .map(|(i, k)| {
                k.as_ref().map(|b| {
                    let ov = self.overlay(&litedock_core::engine::context_id(&page.id, false, i));
                    self.rendered(b, animate, ov.as_ref())
                })
            })
            .collect();
        let _ = self.dev.send(DevCmd::Show(keys));
    }

    fn preview(&self, b: &Button, ov: Option<&Overlay>) -> String {
        let key = format!("{}|{}", ov.map(|o| o.version).unwrap_or(0), serde_json::to_string(b).unwrap_or_default());
        if let Some(p) = self.previews.lock().unwrap().get(&key) {
            return p.clone();
        }
        let png = render::preview_png_with(b, &self.paths.images, self.font.as_ref(), 128, ov);
        let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png));
        let mut c = self.previews.lock().unwrap();
        if c.len() > 300 {
            c.clear();
        }
        c.insert(key, url.clone());
        url
    }

    fn used_plugin_actions(&self) -> HashSet<String> {
        let e = self.engine.lock().unwrap();
        let mut out = HashSet::new();
        for p in e.cfg.scenes.iter().flat_map(|s| s.pages.iter()) {
            for b in p.keys.iter().flatten() {
                if let Action::Plugin(pr) = &b.action {
                    out.insert(pr.uuid.clone());
                }
            }
            for k in p.knobs.iter().flatten() {
                for a in [&k.left, &k.right, &k.press] {
                    if let Action::Plugin(pr) = a {
                        out.insert(pr.uuid.clone());
                    }
                }
                if let Some(pr) = &k.plugin {
                    out.insert(pr.uuid.clone());
                }
            }
        }
        out
    }

    fn save_state(&self) {
        let _ = self.engine.lock().unwrap().state.save(&self.paths.state);
    }

    fn save_config(&self) {
        let _ = self.engine.lock().unwrap().cfg.save(&self.paths.config);
    }

    fn snapshot(&self) -> (Config, AppState) {
        let e = self.engine.lock().unwrap();
        (e.cfg.clone(), e.state.clone())
    }
}

fn shared(app: &AppHandle) -> Arc<Shared> {
    app.state::<Arc<Shared>>().inner().clone()
}

/// After a scene/page change: remember it, redraw keyboard, tell the editor.
fn after_move(app: &AppHandle) {
    let s = shared(app);
    s.save_state();
    s.push_page();
    let st = s.engine.lock().unwrap().state.clone();
    let _ = app.emit("location", st);
    tray::changed(app);
}

// ---------------------------------------------------------------- theme

/// Theme mode + accent from config.json.
fn theme_settings(app: &AppHandle) -> (String, Option<String>) {
    let s = shared(app);
    let e = s.engine.lock().unwrap();
    (e.cfg.settings.theme_mode().to_string(), e.cfg.settings.accent_hex())
}

/// The accent used when none is chosen (steel blue). Same as DEFAULT_ACCENT in ui/theme.js.
const DEFAULT_ACCENT: &str = "#7389a9";

/// Windows' own "Transparency effects" switch (Settings > Personalization > Colors). When it is off,
/// LiteDock draws solid surfaces in every theme.
#[cfg(windows)]
fn os_transparency() -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("EnableTransparency"))
        .map(|v| v != 0)
        .unwrap_or(true)
}
#[cfg(not(windows))]
fn os_transparency() -> bool {
    true
}

/// Theme payload for theme.js (also sent to the tray menu when the theme changes).
fn theme_payload(app: &AppHandle) -> serde_json::Value {
    let (mode, accent) = theme_settings(app);
    serde_json::json!({
        "mode": mode,
        "accent": accent.unwrap_or_else(|| DEFAULT_ACCENT.into()),
        "strength": shared(app).engine.lock().unwrap().cfg.settings.glass_strength(),
        "transparency": os_transparency(),
    })
}

/// Runs before a window's page loads: theme.js reads it and applies the theme before first paint.
fn theme_script(app: &AppHandle) -> String {
    format!("window.__LD_THEME = {};", theme_payload(app))
}

/// Window background (shown for a moment before the page draws) matching the theme.
fn theme_bg(mode: &str) -> tauri::window::Color {
    match mode {
        // Same as --bg in ui/style.css, so nothing flashes before the page paints.
        "oled" => tauri::window::Color(0, 0, 0, 255),
        "glass" => tauri::window::Color(15, 19, 46, 255),
        _ => tauri::window::Color(10, 12, 18, 255),
    }
}

/// Windows 11 title bar and window border colours, so the top of the window follows the theme
/// (see litedock_core::frame): pure black in OLED, the window's navy in Dark, near-black in Liquid Glass.
/// Windows 10 ignores these and keeps its dark frame.
#[cfg(windows)]
fn set_caption_color(app: &AppHandle, w: &tauri::WebviewWindow) {
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR};
    let Ok(hwnd) = w.hwnd() else { return };
    let (mode, accent) = theme_settings(app);
    let c = litedock_core::frame::frame_colors(&mode, accent.as_deref(), os_transparency());
    let (caption, border, text) = (litedock_core::frame::colorref(c.caption), litedock_core::frame::colorref(c.border), litedock_core::frame::colorref(c.text));
    unsafe {
        let h = hwnd.0 as _;
        DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR as _, &caption as *const u32 as *const _, 4);
        DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR as _, &border as *const u32 as *const _, 4);
        DwmSetWindowAttribute(h, DWMWA_TEXT_COLOR as _, &text as *const u32 as *const _, 4);
    }
}
#[cfg(not(windows))]
fn set_caption_color(_app: &AppHandle, _w: &tauri::WebviewWindow) {}

/// Title bar / native controls: always dark (so are all three themes).
fn theme_frame(_mode: &str) -> Option<tauri::Theme> {
    Some(tauri::Theme::Dark)
}

/// After the theme changed in Settings: update the open windows' frames, and the tray menu's page.
fn apply_window_theme(app: &AppHandle) {
    let (mode, _) = theme_settings(app);
    for label in ["main", TRAY_LABEL] {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.set_theme(theme_frame(&mode));
            let _ = w.set_background_color(Some(theme_bg(&mode)));
            if label == "main" {
                set_caption_color(app, &w);
            }
        }
    }
    // The hover card is built again in the new theme next time.
    tray::discard_card(app);
    // Not to the editor: it already shows the new theme (and may be mid-drag on the colour picker).
    let _ = app.emit_to(TRAY_LABEL, "theme", theme_payload(app));
}

/// A view the editor should open on when it starts ("keyboard", "settings"): set when the tray asks for one
/// before the editor window exists, and taken by `bootstrap`, because an event sent then would be lost.
static PENDING_VIEW: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Brings the editor up on one of its views (from the tray menu).
fn open_view(app: &AppHandle, view: &str) {
    hide_tray_menu(app);
    if app.get_webview_window("main").is_some() {
        show_window(app);
        let _ = app.emit("show-view", view);
    } else {
        *PENDING_VIEW.lock().unwrap() = Some(view.to_string());
        show_window(app);
    }
}

/// The editor's zoom (Settings > Appearance & style, Ctrl + / Ctrl - / Ctrl 0, Ctrl + wheel). WebView2's own
/// zoom, so the page lays itself out for the smaller or larger space and stays sharp.
fn apply_zoom(app: &AppHandle, w: &tauri::WebviewWindow) {
    let z = shared(app).engine.lock().unwrap().cfg.settings.zoom_percent();
    let _ = w.set_zoom(z as f64 / 100.0);
}

/// Re-applies the saved zoom to the open editor (after a backup restore or any other config change).
fn apply_zoom_now(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        apply_zoom(app, &w);
    }
}

/// Windows' Transparency effects switch as last seen (2 = not read yet).
static LAST_TRANSPARENCY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);

/// Follows Windows' Transparency effects switch while LiteDock runs (checked when the editor gets focus,
/// which is when someone comes back from Windows Settings): frames, tray menu and editor all switch.
fn follow_os_transparency(app: &AppHandle) {
    let now = os_transparency() as u8;
    let prev = LAST_TRANSPARENCY.swap(now, Ordering::Relaxed);
    if prev != 2 && prev != now {
        apply_window_theme(app);
        let _ = app.emit_to("main", "os-transparency", now == 1);
    }
}

/// Zoom the editor now (the page saves the choice with the rest of the settings).
#[tauri::command]
fn set_zoom(app: AppHandle, percent: u16) {
    use litedock_core::model::ZOOM_STEPS;
    let p = percent.clamp(ZOOM_STEPS[0], ZOOM_STEPS[ZOOM_STEPS.len() - 1]);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_zoom(p as f64 / 100.0);
    }
}

fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let mode = theme_settings(app).0;
    let built = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("LiteDock")
        .initialization_script(theme_script(app))
        .theme(theme_frame(&mode))
        .background_color(theme_bg(&mode))
        .inner_size(1360.0, 860.0)
        .min_inner_size(1080.0, 680.0)
        .on_new_window(popup_handler(app.clone()))
        .build();
    if let Ok(w) = built {
        set_caption_color(app, &w);
        apply_zoom(app, &w);
        follow_os_transparency(app);
        let app2 = app.clone();
        // Closing the editor always ends a key test, so the LCD keys work again.
        w.on_window_event(move |ev| {
            if matches!(ev, tauri::WindowEvent::Focused(true)) {
                follow_os_transparency(&app2);
            }
            if matches!(ev, tauri::WindowEvent::Destroyed | tauri::WindowEvent::CloseRequested { .. }) {
                KEY_TEST.store(false, Ordering::Relaxed);
            }
            if matches!(ev, tauri::WindowEvent::CloseRequested { .. }) {
                dragdrop::detach();
            }
        });
        // Also accept links dragged from a web browser (Tauri's own handler only takes files).
        // If this can't attach, Tauri's file drop handler stays in place.
        #[cfg(windows)]
        {
            let w2 = w.clone();
            let _ = app.run_on_main_thread(move || {
                if !dragdrop::attach(&w2) {
                    errlog::warn("editor", "Couldn't set up dropping browser links on keys; dropping files still works.");
                }
            });
        }
    }
}

/// While the editor's Key test page is open, LCD keys and knobs only light up there.
static KEY_TEST: AtomicBool = AtomicBool::new(false);

#[tauri::command]
fn kbd_test_mode(on: bool) {
    KEY_TEST.store(on, Ordering::Relaxed);
}

fn quit(app: &AppHandle) {
    let s = shared(app);
    s.save_state();
    let _ = s.dev.send(DevCmd::Quit);
    if let Some(h) = s.host.get() {
        h.stop_all();
    }
    std::thread::sleep(Duration::from_millis(300));
    app.exit(0);
}

// ---------------------------------------------------------------- keyboard settings

fn on_kbd_reply(app: &AppHandle, reply: kbd::KbReply) {
    let s = shared(app);
    match reply {
        kbd::KbReply::Info(info) => {
            s.kbd.lock().unwrap().info = info.clone();
            let _ = app.emit("kbd-info", info);
        }
        kbd::KbReply::LayerDump { layer, actions } => {
            // Ask for the details of every changed key on this layer.
            let changed: Vec<u8> = actions.iter().enumerate().filter(|(_, a)| **a != 0).map(|(u, _)| u as u8).collect();
            {
                let mut st = s.kbd.lock().unwrap();
                st.keys.retain(|(l, _), _| *l != layer);
                st.layers.insert(layer, actions);
            }
            let _ = app.emit("kbd-layer", serde_json::json!({ "layer": layer, "changed": changed }));
            if !changed.is_empty() {
                let _ = s.dev.send(DevCmd::Kbd(changed.iter().map(|u| kbd::key_get(layer, *u)).collect()));
            }
        }
        kbd::KbReply::Key { layer, usage, action } => {
            {
                let mut st = s.kbd.lock().unwrap();
                match &action {
                    Some(a) => {
                        st.keys.insert((layer, usage), a.clone());
                    }
                    None => {
                        st.keys.remove(&(layer, usage));
                    }
                }
            }
            let _ = app.emit("kbd-key", serde_json::json!({ "layer": layer, "usage": usage, "action": action }));
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KbdView {
    connected: bool,
    info: kbd::KbInfo,
    effects: Vec<(&'static str, &'static str)>,
    sleep_choices: &'static [u32],
}

#[tauri::command]
fn kbd_state(s: S) -> KbdView {
    #[cfg(debug_assertions)]
    if std::env::var("LITEDOCK_FAKE_KBD").is_ok() {
        let mut st = s.kbd.lock().unwrap();
        if st.info.firmware.is_none() {
            st.info = kbd::KbInfo { effect: Some(3), speed: Some(3), brightness: Some(80), mac: Some(false), firmware: Some("V3.K1_PRO.03.006".into()), custom_color: Some(false), hsv: None, sleep: Some(300), sleep_known: true };
        }
        return KbdView { connected: true, info: st.info.clone(), effects: kbd::EFFECTS.to_vec(), sleep_choices: kbd::SLEEP_CHOICES };
    }
    KbdView {
        connected: s.device_name.lock().unwrap().is_some(),
        info: s.kbd.lock().unwrap().info.clone(),
        effects: kbd::EFFECTS.to_vec(),
        sleep_choices: kbd::SLEEP_CHOICES,
    }
}

/// One keyboard setting change from the editor.
#[derive(serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum KbdSet {
    Effect { index: u8 },
    Speed { level: u8 },
    Brightness { value: u8 },
    Color { custom: bool, rgb: [u8; 3], hue: u16, sat: u8, val: u8 },
    Os { mac: bool },
    Sleep { seconds: Option<u32> },
    Clock,
    Refresh,
    FactoryReset,
}

#[tauri::command]
fn kbd_set(app: AppHandle, s: S, set: KbdSet) {
    let reset = matches!(set, KbdSet::FactoryReset);
    let mut st = s.kbd.lock().unwrap();
    let info = &mut st.info;
    let cmds = match set {
        KbdSet::Effect { index } => {
            info.effect = Some(index);
            vec![kbd::effect(index)]
        }
        KbdSet::Speed { level } => {
            info.speed = Some(level);
            vec![kbd::speed(level)]
        }
        KbdSet::Brightness { value } => {
            info.brightness = Some(value);
            vec![kbd::brightness(value)]
        }
        KbdSet::Color { custom, rgb, hue, sat, val } => {
            info.custom_color = Some(custom);
            info.hsv = Some([hue, sat as u16, val as u16]);
            vec![kbd::color(custom, rgb, hue, sat, val)]
        }
        KbdSet::Os { mac } => {
            info.mac = Some(mac);
            vec![kbd::os(mac)]
        }
        KbdSet::Sleep { seconds } => {
            info.sleep = seconds;
            info.sleep_known = true;
            vec![kbd::sleep(seconds)]
        }
        KbdSet::Clock => {
            let (y, mo, d, h, mi, sec) = os::local_time();
            vec![kbd::clock(y, mo, d, h, mi, sec)]
        }
        KbdSet::Refresh => vec![kbd::info()],
        KbdSet::FactoryReset => {
            st.keys.clear();
            st.layers.clear();
            let mut v = kbd::factory_reset();
            v.push(kbd::info());
            v
        }
    };
    drop(st);
    let _ = s.dev.send(DevCmd::Kbd(cmds));
    if reset {
        // The reset also clears the LCD keys: draw them again.
        let anim = s.engine.lock().unwrap().cfg.settings.animations;
        let _ = s.dev.send(DevCmd::Animations(anim));
    }
    let _ = app.emit_to("tray", "kbd-changed", ());
}

/// Read one layer's key mapping (answers arrive as kbd-layer / kbd-key events).
#[tauri::command]
fn kbd_layer(s: S, layer: u8) -> Vec<serde_json::Value> {
    let _ = s.dev.send(DevCmd::Kbd(vec![kbd::layer_dump(layer)]));
    // What we already know, so the view fills in at once.
    let st = s.kbd.lock().unwrap();
    st.keys
        .iter()
        .filter(|((l, _), _)| *l == layer)
        .map(|((_, u), a)| serde_json::json!({ "usage": u, "action": a }))
        .collect()
}

/// Remap a key (`action` = None puts it back to default).
#[tauri::command]
fn kbd_bind(s: S, layer: u8, usage: u8, action: Option<kbd::KeyAction>) {
    let cmds = match &action {
        Some(a) => vec![kbd::key_set(layer, usage, a), kbd::key_get(layer, usage)],
        None => vec![kbd::key_reset(usage), kbd::layer_dump(layer)],
    };
    {
        let mut st = s.kbd.lock().unwrap();
        match action {
            Some(a) => {
                st.keys.insert((layer, usage), a);
            }
            None => {
                st.keys.retain(|(_, u), _| *u != usage);
            }
        }
    }
    let _ = s.dev.send(DevCmd::Kbd(cmds));
}

// ---------------------------------------------------------------- tray menu

const TRAY_LABEL: &str = "tray";
const TRAY_W: f64 = 300.0;
const TRAY_H: f64 = 348.0;
/// Bumped every time the menu opens; a hidden menu is freed after a while.
static TRAY_GEN: AtomicU64 = AtomicU64::new(0);
static TRAY_HIDDEN_AT: Mutex<Option<std::time::Instant>> = Mutex::new(None);
static TRAY_SHOWN_AT: Mutex<Option<std::time::Instant>> = Mutex::new(None);

fn toggle_tray_menu(app: &AppHandle, at: tauri::PhysicalPosition<f64>) {
    // A right click while the menu is open first takes focus away (hiding it): treat as "close".
    if TRAY_HIDDEN_AT.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
        return;
    }
    TRAY_GEN.fetch_add(1, Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        // Place the menu next to the cursor, inside the screen's work area (above the taskbar).
        let mon = app.monitor_from_point(at.x, at.y).ok().flatten().or_else(|| app.primary_monitor().ok().flatten());
        let scale = mon.as_ref().map(|m| m.scale_factor()).unwrap_or(1.0);
        let (w, h) = (TRAY_W * scale, TRAY_H * scale);
        let (mut x, mut y) = (at.x - w + 8.0 * scale, at.y - h - 8.0 * scale);
        if let Some(m) = &mon {
            let wa = m.work_area();
            let (l, t) = (wa.position.x as f64, wa.position.y as f64);
            let (r, b) = (l + wa.size.width as f64, t + wa.size.height as f64);
            if y < t {
                y = (at.y + 8.0 * scale).min(b - h); // taskbar at the top
            }
            x = x.clamp(l + 4.0 * scale, (r - w - 4.0 * scale).max(l));
            y = y.clamp(t + 4.0 * scale, (b - h - 4.0 * scale).max(t));
        }
        let pos = tauri::PhysicalPosition::new(x.round() as i32, y.round() as i32);
        let w = match app.get_webview_window(TRAY_LABEL) {
            Some(w) => {
                let _ = app.emit_to(TRAY_LABEL, "tray-refresh", ());
                w
            }
            None => {
                let built = WebviewWindowBuilder::new(&app, TRAY_LABEL, WebviewUrl::App("tray.html".into()))
                    .title("LiteDock")
                    .inner_size(TRAY_W, TRAY_H)
                    .resizable(false)
                    .decorations(false)
                    .shadow(true)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .visible(false)
                    .initialization_script(theme_script(&app))
                    .background_color(theme_bg(&theme_settings(&app).0))
                    .build();
                match built {
                    Ok(w) => {
                        let a = app.clone();
                        w.on_window_event(move |ev| {
                            if let tauri::WindowEvent::Focused(false) = ev {
                                // Ignore the focus flicker right after opening.
                                if TRAY_SHOWN_AT.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
                                    return;
                                }
                                hide_tray_menu(&a);
                            }
                        });
                        w
                    }
                    Err(_) => return,
                }
            }
        };
        let _ = w.set_position(pos);
        *TRAY_SHOWN_AT.lock().unwrap() = Some(std::time::Instant::now());
        let _ = w.show();
        let _ = w.set_focus();
        *TRAY_HIDDEN_AT.lock().unwrap() = None;
    });
}

fn hide_tray_menu(app: &AppHandle) {
    let Some(w) = app.get_webview_window(TRAY_LABEL) else { return };
    if !w.is_visible().unwrap_or(false) {
        return;
    }
    let _ = w.hide();
    *TRAY_HIDDEN_AT.lock().unwrap() = Some(std::time::Instant::now());
    // Keep it around briefly so reopening is instant, then free the WebView (low memory at idle).
    let generation = TRAY_GEN.load(Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(45));
        if TRAY_GEN.load(Ordering::SeqCst) == generation {
            if let Some(w) = app.get_webview_window(TRAY_LABEL) {
                if !w.is_visible().unwrap_or(true) {
                    let _ = w.destroy();
                }
            }
        }
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TrayScene {
    id: String,
    name: String,
    pages: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TrayInfo {
    version: &'static str,
    device: Option<String>,
    scenes: Vec<TrayScene>,
    scene_id: String,
    page: usize,
    brightness: u8,
    update: Option<String>,
}

#[tauri::command]
fn tray_info(s: S) -> TrayInfo {
    let (cfg, st) = s.snapshot();
    TrayInfo {
        version: updater::CURRENT,
        device: s.device_name.lock().unwrap().clone(),
        scenes: cfg.scenes.iter().map(|sc| TrayScene { id: sc.id.clone(), name: sc.name.clone(), pages: sc.pages.len() }).collect(),
        scene_id: st.scene_id,
        page: st.page,
        brightness: cfg.settings.brightness,
        update: s.update.lock().unwrap().as_ref().filter(|u| u.available).map(|u| u.latest.clone()),
    }
}

/// Everything the tray menu can do.
#[tauri::command(async)]
fn tray_do(app: AppHandle, s: S, what: String, value: Option<i64>, scene: Option<String>) {
    match what.as_str() {
        "open" => {
            hide_tray_menu(&app);
            show_window(&app);
        }
        "update" => {
            hide_tray_menu(&app);
            show_window(&app);
            let _ = app.emit("check-update", ());
        }
        "openKeyboard" => open_view(&app, "keyboard"),
        "openSettings" => open_view(&app, "settings"),
        "quit" => {
            hide_tray_menu(&app);
            quit(&app);
        }
        "hide" => hide_tray_menu(&app),
        "size" => {
            // The page measured itself: fit the window, keeping its bottom edge where it was.
            let Some(w) = app.get_webview_window(TRAY_LABEL) else { return };
            let h = value.unwrap_or(TRAY_H as i64).clamp(200, 700) as f64;
            let scale = w.scale_factor().unwrap_or(1.0);
            if let (Ok(pos), Ok(size)) = (w.outer_position(), w.inner_size()) {
                let new_h = (h * scale).round() as i32;
                if (new_h - size.height as i32).abs() > 2 {
                    let _ = w.set_size(tauri::LogicalSize::new(TRAY_W, h));
                    let _ = w.set_position(tauri::PhysicalPosition::new(pos.x, pos.y + size.height as i32 - new_h));
                }
            }
        }
        "brightness" => {
            let b = value.unwrap_or(80).clamp(0, 100) as u8;
            s.engine.lock().unwrap().cfg.settings.brightness = b;
            let _ = s.dev.send(DevCmd::Brightness(b));
            s.save_config();
            let _ = app.emit("brightness", b);
        }
        "scene" | "page" => {
            let moved = {
                let mut e = s.engine.lock().unwrap();
                let st = e.state.clone();
                let scenes: Vec<(String, usize)> = e.cfg.scenes.iter().map(|sc| (sc.id.clone(), sc.pages.len().max(1))).collect();
                let cur = scenes.iter().position(|(id, _)| *id == st.scene_id).unwrap_or(0);
                let step = value.unwrap_or(1);
                if what == "scene" {
                    let target = match &scene {
                        Some(id) => id.clone(),
                        None if scenes.is_empty() => return,
                        None => scenes[(cur as i64 + step).rem_euclid(scenes.len() as i64) as usize].0.clone(),
                    };
                    e.go(&target, 0)
                } else {
                    let pages = scenes.get(cur).map(|x| x.1).unwrap_or(1) as i64;
                    let id = st.scene_id.clone();
                    e.go(&id, (st.page as i64 + step).rem_euclid(pages) as usize)
                }
            };
            if moved {
                after_move(&app);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- commands

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Boot {
    config: Config,
    state: AppState,
    version: &'static str,
    device: Option<String>,
    update: Option<updater::UpdateInfo>,
    data_dir: String,
    portable: bool,
    streamdock_found: bool,
    /// Version the user last saw the "What's new" panel for, when it differs from this one.
    whats_new_since: Option<String>,
    /// LiteDock crashed last time and the user hasn't dismissed the notice yet.
    last_crash: Option<CrashInfo>,
    /// The view the tray asked for before this window existed ("keyboard", "settings").
    open_view: Option<String>,
}

#[derive(Serialize)]
struct CrashInfo {
    when: String,
    what: String,
}

#[tauri::command]
fn bootstrap(app: AppHandle, s: S) -> Boot {
    // The page is up: apply the frame colours and zoom again (the first start of WebView2 can reset them).
    if let Some(w) = app.get_webview_window("main") {
        set_caption_color(&app, &w);
        apply_zoom(&app, &w);
    }
    let (config, state) = s.snapshot();
    Boot {
        config,
        state,
        version: updater::CURRENT,
        device: s.device_name.lock().unwrap().clone(),
        update: s.update.lock().unwrap().clone(),
        data_dir: s.paths.data.display().to_string(),
        portable: updater::portable_dir().is_some(),
        streamdock_found: importer::default_streamdock_dir().map(|d| d.join("profiles").is_dir()).unwrap_or(false),
        whats_new_since: {
            let seen = std::fs::read_to_string(s.paths.data.join("seen-version.txt")).unwrap_or_default().trim().to_string();
            (seen != updater::CURRENT).then_some(seen)
        },
        last_crash: errlog::last_crash().map(|(when, what)| CrashInfo { when, what }),
        open_view: PENDING_VIEW.lock().unwrap().take(),
    }
}

// ---------------------------------------------------------------- changelog

use litedock_core::changelog::{parse as parse_changelog, Entry as ChangelogEntry, CHANGELOG};

#[tauri::command]
fn changelog() -> Vec<ChangelogEntry> {
    parse_changelog(CHANGELOG)
}

/// The user closed the "What's new" panel for this version.
#[tauri::command]
fn changelog_seen(s: S) {
    let _ = std::fs::write(s.paths.data.join("seen-version.txt"), updater::CURRENT);
}

#[tauri::command(async)]
fn previews(s: S, scene_id: String, page: usize) -> Vec<Option<String>> {
    let page = {
        let e = s.engine.lock().unwrap();
        e.cfg
            .scenes
            .iter()
            .find(|sc| sc.id == scene_id)
            .and_then(|sc| sc.pages.get(page))
            .cloned()
    };
    match page {
        Some(p) => p
            .keys
            .iter()
            .enumerate()
            .map(|(i, k)| {
                k.as_ref().map(|b| {
                    let ov = s.overlay(&litedock_core::engine::context_id(&p.id, false, i));
                    s.preview(b, ov.as_ref())
                })
            })
            .collect(),
        None => vec![],
    }
}

#[tauri::command(async)]
fn preview_button(s: S, button: Button, context: Option<String>) -> String {
    let ov = context.and_then(|c| s.overlay(&c));
    s.preview(&button, ov.as_ref())
}

fn apply_settings(s: &Shared, before: &Settings, after: &Settings) {
    if before.brightness != after.brightness {
        let _ = s.dev.send(DevCmd::Brightness(after.brightness));
    }
    if before.animations != after.animations {
        let _ = s.dev.send(DevCmd::Animations(after.animations));
    }
    if before.start_with_windows != after.start_with_windows {
        os::set_autostart(after.start_with_windows);
    }
}

#[tauri::command]
fn save_config(app: AppHandle, s: S, config: Config) -> AppState {
    let before = s.engine.lock().unwrap().cfg.settings.clone();
    let state = {
        let mut e = s.engine.lock().unwrap();
        e.set_config(config);
        e.state.clone()
    };
    let after = s.engine.lock().unwrap().cfg.settings.clone();
    s.save_config();
    s.save_state();
    apply_settings(&s, &before, &after);
    if before.theme != after.theme || before.accent != after.accent || before.glass_strength != after.glass_strength {
        apply_window_theme(&app);
    }
    if before.zoom_percent() != after.zoom_percent() {
        apply_zoom_now(&app);
    }
    s.push_page();
    let used = s.used_plugin_actions();
    s.host().stop_unused(&used);
    state
}

#[tauri::command]
fn set_location(app: AppHandle, s: S, scene_id: String, page: usize) -> AppState {
    s.engine.lock().unwrap().go(&scene_id, page);
    after_move(&app);
    s.engine.lock().unwrap().state.clone()
}

#[tauri::command(async)]
fn test_action(app: AppHandle, s: S, action: Action, context: Option<String>) {
    if let (Action::Plugin(pr), Some(ctx)) = (&action, context) {
        // Press and release the key, like on the keyboard.
        use litedock_core::engine::{PluginEvent, PluginEventKind};
        let index = ctx.rsplit_once(":k").and_then(|(_, i)| i.parse::<usize>().ok()).unwrap_or(0);
        for kind in [PluginEventKind::KeyDown, PluginEventKind::KeyUp] {
            let ev = PluginEvent {
                context: ctx.clone(),
                action: pr.clone(),
                coords: litedock_core::engine::key_coords(index),
                controller: "Keypad",
                kind,
            };
            s.host().input(&ev);
            std::thread::sleep(Duration::from_millis(60));
        }
        return;
    }
    let out = s.engine.lock().unwrap().perform(&action);
    apply_outcome(&app, out);
}

/// Do what the engine asked for after a key press, knob turn or test.
fn apply_outcome(h: &AppHandle, out: litedock_core::engine::Outcome) {
    let s = shared(h);
    if out.moved {
        after_move(h);
    }
    if let Some(b) = out.brightness {
        let _ = s.dev.send(DevCmd::Brightness(b));
        s.save_config();
        let _ = h.emit("brightness", b);
    }
    if let Some(op) = out.kbd {
        kbd_op(h, op);
    }
    match out.run {
        Some(Action::Multi { steps, delay_ms }) => {
            let h = h.clone();
            std::thread::spawn(move || run_steps(&h, &steps, delay_ms));
        }
        Some(a) => {
            let h = h.clone();
            std::thread::spawn(move || run_os(&h, &a));
        }
        None => {}
    }
    for ev in &out.plugin {
        s.host().input(ev);
    }
}

/// Run an action on the PC. Keys sent to a program that runs as administrator are
/// silently dropped by Windows, so say so (log + a notice in the editor) instead of failing quietly.
fn run_os(h: &AppHandle, a: &Action) {
    if matches!(a, Action::Hotkey { .. } | Action::Text { .. } | Action::Scroll { .. }) {
        if let Some(app) = os::foreground_blocks_input() {
            input_blocked(h, &app);
        }
    }
    os::run(a);
}

fn input_blocked(h: &AppHandle, app: &str) {
    static LAST: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    // Once per program every 10 minutes is enough.
    if last.as_ref().is_some_and(|(a, t)| a == app && t.elapsed() < Duration::from_secs(600)) {
        return;
    }
    *last = Some((app.to_string(), std::time::Instant::now()));
    drop(last);
    errlog::warn(
        "keys",
        &format!("{app} runs as administrator, so Windows blocked the keys LiteDock sent to it. Restart LiteDock as administrator (Settings → General) to use your keys there."),
    );
    let _ = h.emit("input-blocked", serde_json::json!({ "app": app }));
}

/// LiteDock runs as administrator (keys then also work in games that run as administrator).
#[tauri::command]
fn admin_status() -> bool {
    os::is_elevated()
}

/// Restart LiteDock as administrator (Windows asks the user first).
#[tauri::command]
fn restart_as_admin(app: AppHandle) -> Result<(), String> {
    if os::restart_elevated() {
        shared(&app).save_config();
        quit(&app);
        Ok(())
    } else {
        Err("LiteDock wasn't restarted as administrator (Windows' question was answered No).".into())
    }
}

/// A Multi Action: each step in turn, waiting `delay_ms` between them.
fn run_steps(h: &AppHandle, steps: &[Action], delay_ms: u32) {
    for (i, step) in steps.iter().enumerate() {
        if i > 0 && delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(delay_ms as u64));
        }
        let out = shared(h).engine.lock().unwrap().perform(step);
        match out.run {
            // Run in this thread so the steps stay in order.
            Some(Action::Multi { steps, delay_ms }) => run_steps(h, &steps, delay_ms),
            Some(a) => {
                run_os(h, &a);
                apply_outcome(h, litedock_core::engine::Outcome { run: None, ..out });
            }
            None => apply_outcome(h, out),
        }
    }
}

/// A K1 Pro lighting / layout key (LED+, LED-, speed, effect, Win/Mac).
fn kbd_op(h: &AppHandle, op: KbdOp) {
    let s = shared(h);
    let mut st = s.kbd.lock().unwrap();
    let i = &mut st.info;
    let n = kbd::EFFECTS.len() as i32;
    let step = |v: Option<u8>, def: u8, d: i32, max: i32| (v.unwrap_or(def) as i32 + d).clamp(0, max) as u8;
    let cmd = match op {
        KbdOp::BrightnessUp | KbdOp::BrightnessDown => {
            let b = step(i.brightness, 100, if op == KbdOp::BrightnessUp { 10 } else { -10 }, 100);
            i.brightness = Some(b);
            kbd::brightness(b)
        }
        KbdOp::SpeedUp | KbdOp::SpeedDown => {
            let v = step(i.speed, 3, if op == KbdOp::SpeedUp { 1 } else { -1 }, 5);
            i.speed = Some(v);
            kbd::speed(v)
        }
        KbdOp::NextEffect | KbdOp::PrevEffect => {
            let e = (i.effect.unwrap_or(0) as i32 + if op == KbdOp::NextEffect { 1 } else { -1 }).rem_euclid(n) as u8;
            i.effect = Some(e);
            kbd::effect(e)
        }
        KbdOp::ToggleOs => {
            let mac = !i.mac.unwrap_or(false);
            i.mac = Some(mac);
            kbd::os(mac)
        }
    };
    let info = i.clone();
    drop(st);
    let _ = s.dev.send(DevCmd::Kbd(vec![cmd]));
    let _ = h.emit("kbd-info", info);
    let _ = h.emit_to("tray", "kbd-changed", ());
}

// ---------------------------------------------------------------- plugins

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PluginList {
    plugins: Vec<plugins::Plugin>,
    has_node: bool,
    streamdock_plugins: bool,
}

#[tauri::command(async)]
fn list_plugins(s: S) -> PluginList {
    PluginList {
        plugins: s.host().list().iter().map(|p| (**p).clone()).collect(),
        has_node: s.host().has_node(),
        streamdock_plugins: importer::default_streamdock_dir().map(|d| d.join("plugins").is_dir()).unwrap_or(false),
    }
}

/// URL of the plugin's settings page for this key/knob (None = no settings page).
#[tauri::command(async)]
fn inspector_url(s: S, context: String) -> Option<String> {
    s.host().inspector_url(&context)
}

/// Default settings + whether the plugin can start, used when an action is added.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ActionDefaults {
    settings: serde_json::Value,
    dial: bool,
}

#[tauri::command(async)]
fn plugin_action_defaults(s: S, uuid: String) -> Option<ActionDefaults> {
    s.host().find_action(&uuid).map(|(_, a)| ActionDefaults { settings: a.default_settings.clone(), dial: a.is_dial() })
}

fn reload_plugins(s: &Shared) {
    // Stop everything so the keys on screen start their plugins again with the new files.
    s.host().stop_all();
    s.host().reload(&plugin_dirs(&s.paths));
    s.cache.lock().unwrap().clear();
    s.push_page();
}

#[tauri::command(async)]
fn install_plugin(app: AppHandle, s: S, folder: bool) -> Result<Option<String>, String> {
    let picked = if folder {
        app.dialog().file().set_title("Select a plugin folder (*.sdPlugin)").blocking_pick_folder()
    } else {
        app.dialog()
            .file()
            .set_title("Select a plugin package")
            .add_filter("Stream Deck / Stream Dock plugin", &["streamDeckPlugin", "streamdeckplugin", "zip", "sdPlugin"])
            .add_filter("All files", &["*"])
            .blocking_pick_file()
    };
    let Some(f) = picked else { return Ok(None) };
    let names = install_files(&s, &[f.into_path().map_err(|e| e.to_string())?])?;
    Ok(names.into_iter().next())
}

/// Download each file and install it; returns the installed plugin folder names.
fn install_items(s: &Shared, items: &[store::Item]) -> Result<Vec<String>, String> {
    let tmp = s.paths.data.join("downloads");
    let mut files = Vec::new();
    for it in items {
        let f = store::download(&it.url, &tmp).map_err(|e| if items.len() > 1 { format!("{}: {e}", it.name) } else { e })?;
        files.push(f);
    }
    install_files(s, &files)
}

fn install_files(s: &Shared, files: &[PathBuf]) -> Result<Vec<String>, String> {
    // Running plugins keep their files open; stop them so an update can overwrite them.
    s.host().stop_all();
    let mut names = Vec::new();
    let mut err = None;
    for f in files {
        match plugins::install(f, &s.paths.plugins) {
            Ok(n) => names.push(n),
            Err(e) => err = Some(e),
        }
        if f.starts_with(s.paths.data.join("downloads")) {
            let _ = std::fs::remove_file(f);
        }
    }
    reload_plugins(s);
    // Show the plugins' own names ("Discord") rather than folder names.
    let list = s.host().list();
    let names = names
        .into_iter()
        .map(|folder| {
            let dir = s.paths.plugins.join(&folder);
            list.iter().find(|p| p.dir == dir).map(|p| p.name.clone()).unwrap_or_else(|| folder.trim_end_matches(".sdPlugin").to_string())
        })
        .collect::<Vec<_>>();
    match err {
        Some(e) if names.is_empty() => Err(e),
        _ => Ok(names),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkResult {
    /// Plugins that were installed.
    installed: Vec<String>,
    /// The link needs a sign-in, so it was opened in the store window instead.
    opened_store: bool,
}

/// Install from a pasted link: a Stream Dock store page, Elgato Marketplace page,
/// GitHub repo/release, or a direct plugin file link.
#[tauri::command(async)]
fn install_plugin_link(app: AppHandle, s: S, url: String) -> Result<LinkResult, String> {
    let items = match store::classify(&url)? {
        store::Link::Elgato(u) => {
            open_store_window(&app, &u)?;
            return Ok(LinkResult { installed: vec![], opened_store: true });
        }
        store::Link::Mirabox(id) => store::resolve_mirabox(&id, false)?,
        store::Link::GitHub { owner, repo } => vec![store::resolve_github(&owner, &repo)?],
        store::Link::Direct(u) => vec![store::Item { name: u.clone(), url: u }],
    };
    Ok(LinkResult { installed: install_items(&s, &items)?, opened_store: false })
}

/// Open a plugin store inside LiteDock. Its Get/Download buttons install straight into LiteDock.
#[tauri::command(async)]
fn open_store(app: AppHandle, store: String, search: Option<String>) -> Result<(), String> {
    let found;
    let url = match (store.as_str(), search.as_deref().map(str::trim)) {
        ("elgato", _) => "https://marketplace.elgato.com/stream-deck/plugins",
        // The Stream Dock store's own search page, e.g. for a plugin an import needs.
        (_, Some(q)) if !q.is_empty() => {
            let mut u = url::Url::parse("https://space.key123.vip/search?lang=en").unwrap();
            u.query_pairs_mut().append_pair("searchContent", q);
            found = u.to_string();
            &found
        }
        _ => "https://space.key123.vip/StreamDock/plugins?lang=en",
    };
    #[cfg(debug_assertions)]
    if let Ok(test_url) = std::env::var("LITEDOCK_STORE_URL") {
        return open_store_window(&app, &test_url);
    }
    open_store_window(&app, url)
}

const STORE_LABEL: &str = "store";

fn open_store_window(app: &AppHandle, url: &str) -> Result<(), String> {
    let u: tauri::Url = url.parse().map_err(|_| "Bad link".to_string())?;
    if let Some(w) = app.get_webview_window(STORE_LABEL) {
        let _ = w.navigate(u);
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let (a1, a2, a3) = (app.clone(), app.clone(), app.clone());
    let tmp = shared(app).paths.data.join("downloads");
    WebviewWindowBuilder::new(app, STORE_LABEL, WebviewUrl::External(u))
        .title("LiteDock – plugin store")
        .inner_size(1240.0, 860.0)
        .initialization_script(store::STORE_SCRIPT)
        .on_navigation(move |url| match url.scheme() {
            "http" | "https" | "about" | "data" | "blob" => true,
            _ => {
                store_link(&a1, url.as_str());
                false
            }
        })
        .on_new_window(move |url, _features| match url.scheme() {
            // Sign-in popups (Google, Discord, Twitch…).
            "http" | "https" | "about" => tauri::webview::NewWindowResponse::Allow,
            _ => {
                store_link(&a2, url.as_str());
                tauri::webview::NewWindowResponse::Deny
            }
        })
        .on_download(move |_w, ev| {
            let is_plugin_file = |p: &std::path::Path| {
                let n = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                n.ends_with(".streamdeckplugin") || n.ends_with(".sdplugin") || n.ends_with(".zip")
            };
            match ev {
                tauri::webview::DownloadEvent::Requested { destination, .. } => {
                    if is_plugin_file(destination) {
                        if let Some(name) = destination.file_name().map(|n| n.to_owned()) {
                            let _ = std::fs::create_dir_all(&tmp);
                            *destination = tmp.join(name);
                        }
                    }
                }
                tauri::webview::DownloadEvent::Finished { url, path: Some(p), success: true } if is_plugin_file(&p) => {
                    let app = a3.clone();
                    // Downloads from the Stream Dock / Elgato stores install straight away. Anything
                    // else (another site opened from the store window) is only installed after a yes.
                    let host = url.host_str().unwrap_or("").to_string();
                    let trusted = store::is_trusted_store_host(&host);
                    std::thread::spawn(move || {
                        if !trusted {
                            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            let from = if host.is_empty() { "an unknown source".to_string() } else { host.clone() };
                            let yes = app
                                .dialog()
                                .message(format!("“{name}” was downloaded from {from}, not from the Stream Dock or Elgato store.\n\nPlugins run as programs on this PC. Install it only if you trust where it came from."))
                                .title("Install this plugin?")
                                .kind(tauri_plugin_dialog::MessageDialogKind::Warning)
                                .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom("Install".into(), "Don't install".into()))
                                .blocking_show();
                            if !yes {
                                let _ = std::fs::remove_file(&p);
                                store_toast(&app, "not installed.", false);
                                return;
                            }
                        }
                        let r = install_files(&shared(&app), &[p]);
                        store_result(&app, r);
                    });
                }
                _ => {}
            }
            true
        })
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// A store button handed us an app link (`StreamDock://…`, `streamdeck://…`).
fn store_link(app: &AppHandle, link: &str) {
    if let Some((event, id)) = store::parse_deeplink(link) {
        let e = event.to_ascii_lowercase();
        if !e.contains("plugin") {
            store_result(app, Err("only plugins can be installed in LiteDock (not icons, scenes or backgrounds).".into()));
            return;
        }
        // The Stream Dock store only gives this link after its own free/owned check, so a paid
        // plugin is trusted only when the link comes from the store's own page, not another site.
        let from_store = app
            .get_webview_window(STORE_LABEL)
            .and_then(|w| w.url().ok())
            .and_then(|u| u.host_str().map(store::is_mirabox_host))
            .unwrap_or(false);
        store_toast(app, "installing…", false);
        let app = app.clone();
        std::thread::spawn(move || {
            let r = store::resolve_mirabox(&id, from_store).and_then(|items| install_items(&shared(&app), &items));
            store_result(&app, r);
        });
        return;
    }
    // Keep a note of app links we don't understand yet, to support them later.
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(shared(app).paths.data.join("store.log")) {
        use std::io::Write;
        let _ = writeln!(f, "{}", link.chars().take(600).collect::<String>());
    }
    let scheme = link.split(':').next().unwrap_or("").to_ascii_lowercase();
    let msg = if scheme.starts_with("streamdeck") || scheme.starts_with("elgato") {
        "this Elgato button only talks to Elgato's own Stream Deck app. If the plugin has a direct download (many link one on GitHub or their website), click it here or paste that link into LiteDock."
    } else {
        "that button opens another app, which LiteDock can't use."
    };
    store_result(app, Err(msg.into()));
}

fn store_result(app: &AppHandle, r: Result<Vec<String>, String>) {
    match &r {
        Ok(names) => store_toast(app, &format!("installed {} — its actions are in the editor's library.", names.join(", ")), false),
        Err(e) => {
            errlog::warn("store", &format!("plugin install failed: {e}"));
            store_toast(app, e, true)
        }
    }
    let _ = app.emit("store-install", r.map_err(|e| e.to_string()));
}

/// Show a message inside the store window (the editor may be closed).
fn store_toast(app: &AppHandle, msg: &str, err: bool) {
    let Some(w) = app.get_webview_window(STORE_LABEL) else { return };
    let js = format!(
        r#"(function(m,err){{var d=document.getElementById('__litedock_toast');if(!d){{d=document.createElement('div');d.id='__litedock_toast';d.style.cssText='position:fixed;z-index:2147483647;left:50%;bottom:28px;transform:translateX(-50%);max-width:640px;padding:12px 18px;border-radius:10px;font:14px/1.4 Segoe UI,sans-serif;color:#fff;box-shadow:0 8px 30px rgba(0,0,0,.45)';document.documentElement.appendChild(d);}}d.textContent=m;d.style.background=err?'#b3261e':'#1f6f43';clearTimeout(d._t);d._t=setTimeout(function(){{d.remove()}},err?9000:5000);}})({},{})"#,
        serde_json::to_string(&format!("LiteDock: {msg}")).unwrap_or_default(),
        err
    );
    let _ = w.eval(js);
}

/// Copy every plugin from Stream Dock's folder into LiteDock (so they survive uninstalling Stream Dock).
#[tauri::command(async)]
fn copy_streamdock_plugins(s: S) -> Result<usize, String> {
    let src = importer::default_streamdock_dir().map(|d| d.join("plugins")).ok_or("Stream Dock plugins folder not found")?;
    let mut n = 0;
    for e in std::fs::read_dir(&src).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        if p.is_dir() && p.to_string_lossy().to_ascii_lowercase().ends_with(".sdplugin") && !s.paths.plugins.join(e.file_name()).exists() {
            if plugins::install(&p, &s.paths.plugins).is_ok() {
                n += 1;
            }
        }
    }
    reload_plugins(&s);
    Ok(n)
}

#[tauri::command(async)]
fn remove_plugin(s: S, uuid: String) -> Result<(), String> {
    let p = s.host().plugin(&uuid).ok_or("Plugin not found")?;
    if p.source != "litedock" {
        return Err("This plugin lives in Stream Dock's folder; remove it there.".into());
    }
    s.host().stop_all();
    let removed = std::fs::remove_dir_all(&p.dir).map_err(|e| e.to_string());
    reload_plugins(&s); // also when removing failed, to start the stopped plugins again
    removed
}

#[tauri::command(async)]
fn get_node(s: S) -> Result<(), String> {
    plugins::download_node(&s.paths.data.join("runtime"))?;
    reload_plugins(&s);
    Ok(())
}

#[tauri::command(async)]
fn open_plugins_folder(s: S) {
    let _ = std::fs::create_dir_all(&s.paths.plugins);
    os::run(&Action::Open { path: s.paths.plugins.display().to_string(), args: String::new() });
}

/// Save an icon made in the editor (PNG data URL) into the images folder.
#[tauri::command(async)]
fn save_icon(s: S, data_url: String) -> Result<String, String> {
    let img = plugins::decode_image(&data_url).ok_or("Bad image")?;
    let name = format!("{}.png", new_id());
    std::fs::create_dir_all(&s.paths.images).map_err(|e| e.to_string())?;
    img.save(s.paths.images.join(&name)).map_err(|e| e.to_string())?;
    Ok(name)
}

/// Copy a plugin's file (e.g. an action icon) into the images folder.
#[tauri::command(async)]
fn plugin_icon(s: S, uuid: String) -> Option<String> {
    let (_, a) = s.host().find_action(&uuid)?;
    let p = a.states.first().and_then(|st| st.image.clone()).or(a.icon)?;
    if p.extension().map(|e| e.eq_ignore_ascii_case("svg")).unwrap_or(false) {
        let img = plugins::render_svg(&std::fs::read(&p).ok()?, 144)?;
        let name = format!("{}.png", new_id());
        img.save(s.paths.images.join(&name)).ok()?;
        return Some(name);
    }
    render::import_image(&p, &s.paths.images).ok()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DropResult {
    title: String,
    action: Action,
    image: Option<String>,
}

/// Something was dragged from Explorer onto a key.
#[tauri::command(async)]
fn drop_path(s: S, path: String) -> DropResult {
    let e = os::drop_entry(&path);
    let image = e.icon.and_then(|img| {
        let name = format!("{}.png", new_id());
        img.save(s.paths.images.join(&name)).ok().map(|_| name)
    });
    DropResult { title: e.title, action: e.action, image }
}

#[tauri::command(async)]
fn pick_image(app: AppHandle, s: S) -> Result<Option<String>, String> {
    let Some(f) = app
        .dialog()
        .file()
        .set_title("Choose a key image")
        .add_filter("Images", &["png", "jpg", "jpeg", "gif", "bmp", "webp", "ico"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = f.into_path().map_err(|e| e.to_string())?;
    render::import_image(&path, &s.paths.images).map(Some)
}

#[tauri::command(async)]
fn pick_path(app: AppHandle) -> Option<String> {
    app.dialog()
        .file()
        .set_title("Choose a program, shortcut or file")
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok())
        .map(|p| p.display().to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportResult {
    config: Config,
    state: AppState,
    report: ImportReport,
}

/// source: "auto" (Stream Dock's own folder) | "folder" | "archive"; mode: "replace" | "append"
#[tauri::command(async)]
fn import_streamdock(app: AppHandle, s: S, source: String, mode: String, only_k1: bool) -> Result<Option<ImportResult>, String> {
    let imported = match source.as_str() {
        "auto" => {
            let dir = importer::default_streamdock_dir().filter(|d| d.join("profiles").is_dir()).ok_or(
                "Stream Dock's data folder was not found (%APPDATA%\\HotSpot\\StreamDock). Use “From folder…” or “From backup file…”.",
            )?;
            importer::import_streamdock_dir(&dir, &s.paths.images, only_k1)?
        }
        "folder" => {
            let Some(f) = app.dialog().file().set_title("Select the StreamDock data folder").blocking_pick_folder() else {
                return Ok(None);
            };
            importer::import_streamdock_dir(&f.into_path().map_err(|e| e.to_string())?, &s.paths.images, only_k1)?
        }
        _ => {
            let Some(f) = app
                .dialog()
                .file()
                .set_title("Select a Stream Dock export / backup")
                .add_filter("Stream Dock export", &["zip", "streamDockProfile", "sdProfile", "streamdockprofile"])
                .add_filter("All files", &["*"])
                .blocking_pick_file()
            else {
                return Ok(None);
            };
            importer::import_streamdock_archive(&f.into_path().map_err(|e| e.to_string())?, &s.paths.images, only_k1)?
        }
    };
    let (scenes, report) = imported;
    let mut cfg = s.engine.lock().unwrap().cfg.clone();
    if mode == "replace" {
        cfg.scenes = scenes;
    } else {
        cfg.append_scenes(scenes);
    }
    let state = {
        let mut e = s.engine.lock().unwrap();
        e.set_config(cfg);
        if mode == "replace" {
            let first = e.cfg.scenes[0].id.clone();
            e.go(&first, 0);
        }
        e.state.clone()
    };
    s.save_config();
    after_move(&app);
    Ok(Some(ImportResult { config: s.snapshot().0, state, report }))
}

#[tauri::command(async)]
fn export_backup(app: AppHandle, s: S) -> Result<Option<String>, String> {
    let Some(f) = app
        .dialog()
        .file()
        .set_title("Save LiteDock backup")
        .set_file_name("LiteDock-backup.zip")
        .add_filter("LiteDock backup", &["zip"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = f.into_path().map_err(|e| e.to_string())?;
    let cfg = s.engine.lock().unwrap().cfg.clone();
    importer::export_backup(&cfg, &s.paths.images, &path)?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command(async)]
fn import_backup(app: AppHandle, s: S) -> Result<Option<ImportResult>, String> {
    let Some(f) = app.dialog().file().set_title("Restore LiteDock backup").add_filter("LiteDock backup", &["zip"]).blocking_pick_file() else {
        return Ok(None);
    };
    let cfg = importer::import_backup(&f.into_path().map_err(|e| e.to_string())?, &s.paths.images)?;
    let before = s.engine.lock().unwrap().cfg.settings.clone();
    let state = {
        let mut e = s.engine.lock().unwrap();
        e.set_config(cfg);
        e.state.clone()
    };
    let after = s.engine.lock().unwrap().cfg.settings.clone();
    apply_settings(&s, &before, &after);
    s.save_config();
    apply_window_theme(&app);
    apply_zoom_now(&app); // a restored backup can bring another zoom
    after_move(&app);
    Ok(Some(ImportResult { config: s.snapshot().0, state, report: ImportReport::default() }))
}

// ---------------------------------------------------------------- updates

/// Unix time of the last LCD key/knob use (auto-install waits until the keyboard is idle).
static LAST_INPUT: AtomicU64 = AtomicU64::new(0);

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct UpdStatus {
    /// idle | checking | latest | available | downloading | ready | installing | error
    state: &'static str,
    info: Option<updater::UpdateInfo>,
    downloaded: u64,
    total: Option<u64>,
    /// Unix seconds.
    last_checked: Option<u64>,
    error: Option<String>,
    mode: String,
    every_hours: u32,
}

#[derive(Default)]
struct Upd {
    status: UpdStatus,
    ready: Option<PathBuf>,
    downloading: bool,
}

fn upd_checked_file(s: &Shared) -> PathBuf {
    s.paths.data.join("update-checked.txt")
}

fn upd_snapshot(s: &Shared) -> UpdStatus {
    let settings = s.engine.lock().unwrap().cfg.settings.clone();
    let mut st = s.upd.lock().unwrap().status.clone();
    if st.state.is_empty() {
        st.state = "idle";
    }
    if st.last_checked.is_none() {
        st.last_checked = std::fs::read_to_string(upd_checked_file(s)).ok().and_then(|t| t.trim().parse().ok());
    }
    st.mode = settings.update_mode().to_string();
    st.every_hours = settings.update_every_hours.clamp(1, 168);
    st
}

fn upd_set(app: &AppHandle, f: impl FnOnce(&mut Upd)) {
    let s = shared(app);
    f(&mut s.upd.lock().unwrap());
    let _ = app.emit("update-status", upd_snapshot(&s));
}

/// Look for a new version; downloads it in the background when the mode says so.
fn run_check(app: &AppHandle, manual: bool) -> Result<UpdStatus, String> {
    let s = shared(app);
    upd_set(app, |u| {
        if !u.downloading && u.ready.is_none() {
            u.status.state = "checking";
        }
        u.status.error = None;
    });
    let result = updater::check();
    let now = now_secs();
    let _ = std::fs::write(upd_checked_file(&s), now.to_string());
    match result {
        Ok(info) => {
            *s.update.lock().unwrap() = Some(info.clone());
            let _ = app.emit("update", info.clone());
            tray::changed(app);
            let mode = s.engine.lock().unwrap().cfg.settings.update_mode().to_string();
            let already = {
                let u = s.upd.lock().unwrap();
                u.ready.is_some() && u.status.info.as_ref().map(|i| i.latest == info.latest).unwrap_or(false) || u.downloading
            };
            upd_set(app, |u| {
                u.status.last_checked = Some(now);
                if !already {
                    u.status.state = if info.available { "available" } else { "latest" };
                    u.ready = None;
                }
                u.status.info = Some(info.clone());
            });
            if info.available && !already && (mode == "auto" || mode == "download" || manual && mode != "off") && !(manual && mode == "notify") {
                start_download(app);
            }
            Ok(upd_snapshot(&s))
        }
        Err(e) => {
            upd_set(app, |u| {
                u.status.last_checked = Some(now);
                if !u.downloading && u.ready.is_none() {
                    u.status.state = "error";
                }
                u.status.error = Some(e.clone());
            });
            errlog::warn("updater", &format!("update check failed: {e}"));
            Err(e)
        }
    }
}

fn start_download(app: &AppHandle) {
    let s = shared(app);
    let info = {
        let mut u = s.upd.lock().unwrap();
        if u.downloading {
            return;
        }
        let Some(info) = u.status.info.clone().filter(|i| i.available) else { return };
        u.downloading = true;
        info
    };
    upd_set(app, |u| {
        u.status.state = "downloading";
        u.status.downloaded = 0;
        u.status.total = None;
    });
    let app = app.clone();
    std::thread::spawn(move || {
        let r = updater::download_update_with(&info, &mut |done, total| {
            upd_set(&app, |u| {
                u.status.downloaded = done;
                u.status.total = total;
            });
        });
        match r {
            Ok(path) => {
                upd_set(&app, |u| {
                    u.downloading = false;
                    u.ready = Some(path);
                    u.status.state = "ready";
                });
                maybe_auto_install(&app);
            }
            Err(e) => {
                errlog::error("updater", &format!("download of v{} failed: {e}", info.latest));
                upd_set(&app, |u| {
                    u.downloading = false;
                    u.status.state = "error";
                    u.status.error = Some(e);
                })
            }
        }
    });
}

/// Auto mode: install a downloaded update once nobody is using LiteDock
/// (editor closed, no LCD key or knob used for 2 minutes). LiteDock restarts in the tray.
fn maybe_auto_install(app: &AppHandle) -> bool {
    let s = shared(app);
    if s.engine.lock().unwrap().cfg.settings.update_mode() != "auto" {
        return false;
    }
    let Some(path) = s.upd.lock().unwrap().ready.clone() else { return false };
    let idle = now_secs().saturating_sub(LAST_INPUT.load(Ordering::Relaxed)) >= 120;
    if app.get_webview_window("main").is_some() || !idle || KEY_TEST.load(Ordering::Relaxed) {
        return false;
    }
    upd_set(app, |u| u.status.state = "installing");
    if updater::launch_update(&path).is_ok() {
        quit(app);
        return true;
    }
    upd_set(app, |u| u.status.state = "ready");
    false
}

fn auto_update_loop(app: AppHandle) {
    std::thread::sleep(Duration::from_secs(20));
    loop {
        let s = shared(&app);
        let (mode, hours) = {
            let st = &s.engine.lock().unwrap().cfg.settings;
            (st.update_mode().to_string(), st.update_every_hours.clamp(1, 168) as u64)
        };
        if mode != "off" {
            let last = upd_snapshot(&s).last_checked.unwrap_or(0);
            let busy = s.upd.lock().unwrap().downloading;
            if !busy && now_secs().saturating_sub(last) >= hours * 3600 {
                let _ = run_check(&app, false);
            }
            if maybe_auto_install(&app) {
                return;
            }
        }
        std::thread::sleep(Duration::from_secs(60));
    }
}

#[tauri::command]
fn update_status(s: S) -> UpdStatus {
    upd_snapshot(&s)
}

#[tauri::command(async)]
fn check_update(app: AppHandle) -> Result<UpdStatus, String> {
    run_check(&app, true)
}

/// Restart into the new version now (downloads first if needed).
#[tauri::command(async)]
fn install_update(app: AppHandle, s: S) -> Result<(), String> {
    let result = install_now(&app, &s);
    if let Err(e) = &result {
        // Don't leave the editor showing "Downloading…" or "Installing…" for good.
        upd_set(&app, |u| {
            if matches!(u.status.state, "downloading" | "installing") {
                u.status.state = "error";
                u.status.error = Some(e.clone());
            }
        });
    }
    result
}

fn install_now(app: &AppHandle, s: &Shared) -> Result<(), String> {
    let ready = s.upd.lock().unwrap().ready.clone();
    let path = match ready {
        Some(p) => p,
        None => {
            let info = match s.update.lock().unwrap().clone() {
                Some(i) if i.available => i,
                _ => updater::check()?,
            };
            if !info.available {
                return Err("You already have the latest version.".into());
            }
            upd_set(app, |u| {
                u.status.info = Some(info.clone());
                u.status.state = "downloading";
            });
            let a = app.clone();
            updater::download_update_with(&info, &mut |done, total| {
                upd_set(&a, |u| {
                    u.status.downloaded = done;
                    u.status.total = total;
                })
            })?
        }
    };
    upd_set(app, |u| u.status.state = "installing");
    updater::launch_update(&path)?;
    quit(app);
    Ok(())
}

#[tauri::command]
fn open_url(url: String) {
    if url.starts_with("https://") {
        os::open_url(&url);
    }
}

#[tauri::command]
fn open_data_folder(s: S) {
    os::run(&Action::Open { path: s.paths.data.display().to_string(), args: String::new() });
}

// ---------------------------------------------------------------- audio

/// Output devices and apps with sound, for the volume target picker.
#[tauri::command]
async fn audio_targets() -> audio::AudioList {
    tauri::async_runtime::spawn_blocking(audio::list).await.unwrap_or_default()
}

// ---------------------------------------------------------------- error log

/// Log files the editor may show.
const LOGS: [&str; 3] = [errlog::FILE, "device.log", "plugins.log"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LogView {
    name: String,
    path: String,
    /// The end of the file (the whole file when it's small).
    text: String,
    bytes: u64,
    errors: usize,
    crashes: usize,
}

/// An error from the editor or tray page (JavaScript errors, failed commands).
#[tauri::command]
fn log_error(source: String, message: String, level: Option<String>) {
    let source: String = source.chars().filter(|c| c.is_ascii_alphanumeric() || " -_.:/".contains(*c)).take(60).collect();
    let level = if level.as_deref() == Some("warn") { "WARN" } else { "ERROR" };
    errlog::write(level, &format!("ui {source}"), &message);
}

#[tauri::command]
fn read_log(s: S, name: String) -> Result<LogView, String> {
    if !LOGS.contains(&name.as_str()) {
        return Err("unknown log".into());
    }
    let path = s.paths.data.join(&name);
    let data = std::fs::read(&path).unwrap_or_default();
    const SHOW: usize = 200 * 1024;
    let start = data.len().saturating_sub(SHOW);
    let mut text = String::from_utf8_lossy(&data[start..]).into_owned();
    if start > 0 {
        // Start at a whole line.
        if let Some(i) = text.find('\n') {
            text.drain(..=i);
        }
    }
    let all = String::from_utf8_lossy(&data);
    Ok(LogView {
        name,
        path: path.display().to_string(),
        text,
        bytes: data.len() as u64,
        errors: all.matches(" [ERROR] ").count(),
        crashes: all.matches(" [CRASH] ").count(),
    })
}

#[tauri::command]
fn open_log(s: S, name: String) {
    if !LOGS.contains(&name.as_str()) {
        return;
    }
    let path = s.paths.data.join(&name);
    if !path.exists() {
        let _ = std::fs::write(&path, "");
    }
    os::run(&Action::Open { path: path.display().to_string(), args: String::new() });
}

#[tauri::command]
fn clear_error_log() {
    errlog::clear();
}

#[tauri::command]
fn crash_seen() {
    errlog::crash_seen();
}

// ---------------------------------------------------------------- startup

/// Portable copies keep everything in a `data` folder next to LiteDock.exe.
fn data_dir() -> PathBuf {
    if let Some(dir) = updater::portable_dir() {
        return dir.join("data");
    }
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("LiteDock")
}

/// A settings file that can't be read: move it aside (so it can be recovered), log why,
/// and start with defaults. Returns true when it was moved.
fn keep_broken_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    // Checked against the real type: valid JSON with a wrong value would otherwise load as defaults and
    // be overwritten by the next save.
    let Err(e) = serde_json::from_slice::<T>(&bytes) else { return false };
    {
        let (y, mo, d, h, mi, sec) = os::local_time();
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
        let copy = path.with_file_name(format!("{stem}.broken-{y:04}{mo:02}{d:02}-{h:02}{mi:02}{sec:02}.json"));
        if std::fs::rename(path, &copy).is_err() {
            let _ = std::fs::copy(path, &copy);
        }
        errlog::error("startup", &format!("{} couldn't be read ({e}); LiteDock starts with defaults. The old file was saved as {}", path.display(), copy.display()));
    }
    true
}

/// Bridges the plugin host to the app.
struct AppHost {
    app: AppHandle,
    /// A redraw is already scheduled.
    pending: Arc<AtomicBool>,
    log: PathBuf,
}

impl plugins::HostApp for AppHost {
    fn refresh(&self) {
        // Coalesce bursts of setImage/setTitle into one redraw.
        if self.pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let app = self.app.clone();
        let pending = self.pending.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(40));
            pending.store(false, Ordering::Release);
            if let Some(s) = app.try_state::<Arc<Shared>>() {
                s.push_page();
            }
            let _ = app.emit("plugin-refresh", ());
        });
    }

    fn update_action(&self, context: &str, f: &dyn Fn(&mut PluginRef)) {
        let s = shared(&self.app);
        let changed = {
            let mut e = s.engine.lock().unwrap();
            match e.plugin_at_mut(context) {
                Some(pr) => {
                    f(pr);
                    true
                }
                None => false,
            }
        };
        if changed {
            s.save_config();
            let cfg = s.engine.lock().unwrap().cfg.clone();
            let _ = self.app.emit("config", cfg);
        }
    }

    fn settings_of(&self, context: &str) -> Option<PluginRef> {
        let s = shared(&self.app);
        let mut e = s.engine.lock().unwrap();
        e.plugin_at_mut(context).map(|p| p.clone())
    }

    fn open_url(&self, url: &str) {
        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("discord:") || url.starts_with("spotify:") {
            os::open_url(url);
        }
    }

    fn start_html(&self, plugin: &plugins::Plugin, url: String) {
        let label = html_label(&plugin.uuid);
        let Ok(u) = url.parse() else { return };
        let app = self.app.clone();
        let title = format!("LiteDock plugin – {}", plugin.name);
        // Never build a window on the caller's thread: callers include synchronous
        // commands, where creating a window deadlocks WebView2 (the whole app froze).
        std::thread::spawn(move || {
            // A page that is still closing keeps its name for a moment.
            for _ in 0..50 {
                if app.get_webview_window(&label).is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            if app.get_webview_window(&label).is_some() {
                return;
            }
            let _ = WebviewWindowBuilder::new(&app, label, WebviewUrl::CustomProtocol(u))
                .title(title)
                .visible(false)
                .skip_taskbar(true)
                .on_new_window(popup_handler(app.clone()))
                .build();
        });
    }

    fn stop_html(&self, plugin_uuid: &str) {
        // Not on another thread: a late close would take down the page of a plugin started right after.
        if let Some(w) = self.app.get_webview_window(&html_label(plugin_uuid)) {
            let _ = w.destroy();
        }
    }

    fn log(&self, msg: &str) {
        if let Ok(meta) = std::fs::metadata(&self.log) {
            if meta.len() > 512 * 1024 {
                let _ = std::fs::remove_file(&self.log);
            }
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&self.log) {
            use std::io::Write;
            let _ = writeln!(f, "{msg}");
        }
    }
}

static POPUP_IDS: AtomicU64 = AtomicU64::new(1);

/// `window.open` from plugin pages and settings pages. Stream Dock settings pages open
/// their sign-in / authorization screens as child windows that talk to their opener,
/// so plugin pages get a real LiteDock window; web links go to the default browser.
fn popup_handler(app: AppHandle) -> Box<dyn Fn(tauri::Url, tauri::webview::NewWindowFeatures) -> tauri::webview::NewWindowResponse<tauri::Wry> + Send> {
    Box::new(move |url, features| {
        use tauri::webview::NewWindowResponse;
        let plugin_page = url.scheme() == "plugin" || url.host_str() == Some("plugin.localhost");
        if plugin_page || url.as_str() == "about:blank" {
            let label = format!("popup-{}", POPUP_IDS.fetch_add(1, Ordering::Relaxed));
            let built = WebviewWindowBuilder::new(&app, label, WebviewUrl::External("about:blank".parse().unwrap()))
                .title("LiteDock")
                .inner_size(560.0, 560.0)
                .window_features(features)
                .on_new_window(popup_handler(app.clone()))
                .on_document_title_changed(|w, t| {
                    if !t.trim().is_empty() {
                        let _ = w.set_title(&t);
                    }
                })
                .build();
            return match built {
                Ok(window) => NewWindowResponse::Create { window },
                Err(_) => NewWindowResponse::Deny,
            };
        }
        if matches!(url.scheme(), "http" | "https" | "discord" | "spotify" | "mailto") {
            os::open_url(url.as_str());
        }
        NewWindowResponse::Deny
    })
}

fn html_label(uuid: &str) -> String {
    let clean: String = uuid.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    format!("plg-{clean}")
}

fn main() {
    os::wait_for_previous();
    updater::clean_up();
    let hidden = std::env::args().any(|a| a == "--hidden");
    // Started by the updater: always open the window so the user sees the new version.
    // --show: started by "Restart as administrator", open the window too.
    let updated = std::env::args().any(|a| a == "--updated" || a == "--show");
    // First, so even a crash during startup ends up in errors.log.
    errlog::init(&data_dir());

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_window(app)))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            admin_status,
            restart_as_admin,
            bootstrap,
            set_zoom,
            previews,
            preview_button,
            save_config,
            set_location,
            test_action,
            pick_image,
            pick_path,
            import_streamdock,
            export_backup,
            import_backup,
            check_update,
            install_update,
            open_url,
            open_data_folder,
            list_plugins,
            inspector_url,
            plugin_action_defaults,
            install_plugin,
            install_plugin_link,
            tray_info,
            kbd_state,
            kbd_set,
            kbd_layer,
            kbd_bind,
            kbd_test_mode,
            changelog,
            changelog_seen,
            update_status,
            tray_do,
            open_store,
            copy_streamdock_plugins,
            remove_plugin,
            get_node,
            open_plugins_folder,
            save_icon,
            plugin_icon,
            drop_path,
            log_error,
            audio_targets,
            read_log,
            open_log,
            clear_error_log,
            crash_seen,
            tray::card_content,
            tray::card_ready
        ])
        .register_uri_scheme_protocol("plugin", |ctx, req| {
            let app = ctx.app_handle();
            let file = app.try_state::<Arc<Shared>>().and_then(|s| s.host.get().and_then(|h| h.file_for_url_path(req.uri().path())));
            match file {
                Some(f) => {
                    let (body, mime) = plugins::serve_file(&f);
                    tauri::http::Response::builder().header("Content-Type", mime).header("Access-Control-Allow-Origin", "*").body(body).unwrap()
                }
                None => tauri::http::Response::builder().status(404).body(Vec::new()).unwrap(),
            }
        })
        .setup(move |app| {
            let data = data_dir();
            let paths = Paths {
                config: data.join("config.json"),
                state: data.join("state.json"),
                images: data.join("images"),
                plugins: data.join("plugins"),
                data,
            };
            let _ = std::fs::create_dir_all(&paths.images);
            let log_path = paths.data.join("device.log");
            let _ = std::fs::write(&log_path, format!("LiteDock {}\n", updater::CURRENT));
            let _ = device::LOG_PATH.set(log_path);
            let first_run = !paths.config.exists();
            let broken = keep_broken_json::<Config>(&paths.config);
            keep_broken_json::<AppState>(&paths.state);
            let mut cfg = Config::load(&paths.config);
            if first_run && updater::portable_dir().is_some() {
                // A portable copy shouldn't add itself to Windows startup unless asked.
                cfg.settings.start_with_windows = false;
            }
            let state = AppState::load(&paths.state);
            let engine = Engine::new(cfg, state);
            let settings = engine.cfg.settings.clone();
            let (tx, rx) = mpsc::channel();
            let sh = Arc::new(Shared {
                engine: Mutex::new(engine),
                paths,
                font: render::load_system_font(),
                dev: tx.clone(),
                device_name: Mutex::new(None),
                cache: Mutex::new(HashMap::new()),
                previews: Mutex::new(HashMap::new()),
                update: Mutex::new(None),
                upd: Mutex::new(Upd::default()),
                host: OnceLock::new(),
                kbd: Mutex::new(KbdState::default()),
                drawing: Mutex::new(()),
            });
            if first_run || broken {
                sh.save_config();
            }
            app.manage(sh.clone());
            let host = plugins::Host::new(
                Arc::new(AppHost { app: app.handle().clone(), pending: Arc::new(AtomicBool::new(false)), log: sh.paths.data.join("plugins.log") }),
                plugin_dirs(&sh.paths),
                &sh.paths.data,
            );
            let _ = sh.host.set(host.clone());
            let h = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(5));
                host.monitor_tick();
                // the taskbar's colour or size may have changed
                tray::refresh_icon(&h);
            });
            os::set_autostart(settings.start_with_windows);

            let _ = tx.send(DevCmd::Brightness(settings.brightness));
            let _ = tx.send(DevCmd::Animations(settings.animations));
            sh.push_page();

            let h = app.handle().clone();
            let on_input: device::InputFn = Arc::new(move |input: Input| {
                let s = shared(&h);
                LAST_INPUT.store(now_secs(), Ordering::Relaxed);
                // Key test page open: show the press, but don't run the key's action.
                if KEY_TEST.load(Ordering::Relaxed) {
                    let _ = h.emit("input", input);
                    return;
                }
                let (knob, out) = {
                    let mut e = s.engine.lock().unwrap();
                    // looked up first: the press or turn itself may switch page
                    (e.knob_action(&input), e.handle_input(input))
                };
                let _ = h.emit("input", input);
                apply_outcome(&h, out);
                if let Some((knob, action)) = knob {
                    tray::knob(&h, knob, &action);
                }
            });
            let h = app.handle().clone();
            let on_status: device::StatusFn = Arc::new(move |name: Option<String>| {
                *shared(&h).device_name.lock().unwrap() = name.clone();
                let _ = h.emit("device", name);
                tray::changed(&h);
            });
            let h = app.handle().clone();
            let on_kbd: device::KbdFn = Arc::new(move |reply: kbd::KbReply| on_kbd_reply(&h, reply));
            device::spawn(tx, rx, on_input, on_status, on_kbd);

            // Tray: left click opens the editor, right click opens LiteDock's own menu.
            let mut tray = TrayIconBuilder::with_id("main")
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, ev| match ev {
                    TrayIconEvent::Enter { .. } | TrayIconEvent::Move { .. } => tray::hover(tray.app_handle()),
                    TrayIconEvent::Leave { .. } => tray::leave(tray.app_handle()),
                    TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => {
                        tray::dismiss(tray.app_handle());
                        hide_tray_menu(tray.app_handle());
                        show_window(tray.app_handle());
                    }
                    TrayIconEvent::Click { button: MouseButton::Right, button_state: MouseButtonState::Up, position, .. } => {
                        tray::dismiss(tray.app_handle());
                        toggle_tray_menu(tray.app_handle(), position);
                    }
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            tray::refresh_icon(app.handle());
            if std::env::var("LITEDOCK_CARD_TEST").is_ok() {
                let h = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(10));
                    tray::hover(&h);
                    std::thread::sleep(Duration::from_secs(12));
                    tray::leave(&h);
                    std::thread::sleep(Duration::from_secs(3));
                    for _ in 0..40 {
                        tray::knob(&h, 1, &Action::Brightness { delta: 0 });
                        std::thread::sleep(Duration::from_millis(500));
                    }
                });
            }

            let open_editor = shared(app.handle()).engine.lock().unwrap().cfg.settings.open_editor_on_start;
            if updated || (!hidden && open_editor) {
                show_window(app.handle());
            }
            #[cfg(debug_assertions)]
            if std::env::var("LITEDOCK_TRAY_TEST").is_ok() {
                toggle_tray_menu(app.handle(), tauri::PhysicalPosition::new(1560.0, 990.0));
            }
            let h = app.handle().clone();
            std::thread::spawn(move || auto_update_loop(h));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building LiteDock") // the panic hook logs it
        .run(|_app, ev| {
            // Closing the editor window frees the WebView; LiteDock keeps running in the tray.
            if let RunEvent::ExitRequested { api, code, .. } = ev {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}

#[cfg(test)]
mod changelog_tests {
    #[test]
    fn changelog_has_this_version() {
        let log = super::parse_changelog(super::CHANGELOG);
        assert!(!log.is_empty());
        assert_eq!(log[0].version, super::updater::CURRENT, "add a CHANGELOG.md entry for this version");
        assert!(log.iter().all(|e| !e.items.is_empty()));
        // Every entry is dated YYYY-MM-DD (not a fixed date, so the test keeps passing at the next release).
        for e in &log {
            let d = e.date.as_bytes();
            assert!(
                d.len() == 10 && d[4] == b'-' && d[7] == b'-' && d.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()),
                "bad date {:?} for v{}",
                e.date,
                e.version
            );
        }
    }
}
