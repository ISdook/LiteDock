//! The tray icon's state and the small card next to it. The icon shows whether the keyboard is connected (or an
//! update waits) and, while a knob with a level is turned, a ring with that level. The card is LiteDock's own
//! hover bubble (ui/traycard.html), in the app's theme; it also pops up for the knob. It never takes focus and
//! clicks pass through it.

use crate::{audio, shared, theme_script, TRAY_LABEL};
use litedock_core::model::{Action, AudioTarget, KbdOp, MediaKey};
use litedock_core::trayicon::{self, Status, TrayIcon};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const CARD_LABEL: &str = "card";
/// The card (250 px) with room for its shadow.
const CARD_W: f64 = 274.0;
const HOVER_DELAY: Duration = Duration::from_millis(350);
/// How long the level stays after the last turn.
const LEVEL_TIME: Duration = Duration::from_millis(1400);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Level {
    title: String,
    sub: String,
    percent: u8,
    label: String,
    muted: bool,
}

struct State {
    /// The pointer is on the tray icon.
    over: bool,
    /// The hover card is up (or about to be).
    hovering: bool,
    /// Clicked: no card again until the pointer has left.
    dismissed: bool,
    level: Option<Level>,
    /// What the icon shows now: (icon, size, light taskbar).
    drawn: Option<(TrayIcon, u32, bool)>,
}

static STATE: Mutex<State> = Mutex::new(State { over: false, hovering: false, dismissed: false, level: None, drawn: None });
static HOVER: AtomicU64 = AtomicU64::new(0);
/// Bumped every time the card shows; a hidden card is freed after a while.
static SHOWN: AtomicU64 = AtomicU64::new(0);
static BUILDING: Mutex<()> = Mutex::new(());

// ---------------------------------------------------------------- icon

#[cfg(windows)]
fn light_taskbar() -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("SystemUsesLightTheme"))
        .map(|v| v != 0)
        .unwrap_or(false)
}
#[cfg(not(windows))]
fn light_taskbar() -> bool {
    false
}

/// The size Windows draws tray icons at, so ours isn't rescaled.
#[cfg(windows)]
fn icon_size() -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
    (unsafe { GetSystemMetrics(SM_CXSMICON) }).clamp(16, 64) as u32
}
#[cfg(not(windows))]
fn icon_size() -> u32 {
    32
}

fn status(app: &AppHandle) -> Status {
    let s = shared(app);
    if s.device_name.lock().unwrap().is_none() {
        Status::Disconnected
    } else if s.update.lock().unwrap().as_ref().is_some_and(|u| u.available) {
        Status::Update
    } else {
        Status::Connected
    }
}

/// Redraws the tray icon if what it shows has changed.
pub fn refresh_icon(app: &AppHandle) {
    let Some(tray) = app.tray_by_id("main") else { return };
    let status = status(app);
    let (size, light) = (icon_size(), light_taskbar());
    let want = {
        let mut st = STATE.lock().unwrap();
        let icon = match &st.level {
            Some(l) => TrayIcon::Ring((!l.muted).then_some(l.percent)),
            None => TrayIcon::Keys(status),
        };
        let want = (icon, size, light);
        if st.drawn == Some(want) {
            return;
        }
        st.drawn = Some(want);
        want
    };
    let image = tauri::image::Image::new_owned(trayicon::draw(want.0, size, light), size, size);
    let _ = tray.set_icon(Some(image));
}

/// The keyboard, the page or an update changed.
pub fn changed(app: &AppHandle) {
    refresh_icon(app);
    let _ = app.emit_to(CARD_LABEL, "card", ());
}

// ---------------------------------------------------------------- hover

pub fn hover(app: &AppHandle) {
    let run = {
        let mut st = STATE.lock().unwrap();
        if st.over || st.dismissed {
            return;
        }
        st.over = true;
        HOVER.fetch_add(1, Ordering::SeqCst) + 1
    };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(HOVER_DELAY);
        let menu_open = app.get_webview_window(TRAY_LABEL).is_some_and(|w| w.is_visible().unwrap_or(false));
        {
            let mut st = STATE.lock().unwrap();
            if HOVER.load(Ordering::SeqCst) != run || !st.over || menu_open {
                return;
            }
            st.hovering = true;
        }
        show_card(&app);
    });
}

pub fn leave(app: &AppHandle) {
    let hide = {
        let mut st = STATE.lock().unwrap();
        st.over = false;
        st.hovering = false;
        st.dismissed = false;
        st.level.is_none()
    };
    if hide {
        hide_card(app);
    }
}

/// The icon was clicked: the card makes way for the menu or the editor.
pub fn dismiss(app: &AppHandle) {
    {
        let mut st = STATE.lock().unwrap();
        st.over = false;
        st.hovering = false;
        st.dismissed = true;
        HOVER.fetch_add(1, Ordering::SeqCst);
    }
    hide_card(app);
}

// ---------------------------------------------------------------- knob level

/// What a knob changes, if it is something with a level.
#[derive(Clone)]
enum Kind {
    Volume(AudioTarget),
    Lcd,
    Backlight,
    Speed,
}

fn kind_of(action: &Action) -> Option<Kind> {
    match action {
        Action::Media { key, target, .. } if key.is_volume() => Some(Kind::Volume(target.clone())),
        Action::Brightness { .. } => Some(Kind::Lcd),
        Action::Keyboard { op: KbdOp::BrightnessUp | KbdOp::BrightnessDown } => Some(Kind::Backlight),
        Action::Keyboard { op: KbdOp::SpeedUp | KbdOp::SpeedDown } => Some(Kind::Speed),
        _ => None,
    }
}

fn read_level(app: &AppHandle, knob: usize, kind: &Kind) -> Option<Level> {
    let sub = format!("Knob {}", knob + 1);
    let plain = |title: &str, percent: u8, label: String| Some(Level { title: title.into(), sub: sub.clone(), percent, label, muted: false });
    let s = shared(app);
    match kind {
        Kind::Volume(target) => {
            // Windows applies the volume keys a moment after they are sent.
            std::thread::sleep(Duration::from_millis(50));
            let l = audio::level(target)?;
            let label = if l.muted { "Muted".into() } else { format!("{}%", l.percent) };
            Some(Level { title: l.name, sub, percent: l.percent, label, muted: l.muted })
        }
        Kind::Lcd => {
            let b = s.engine.lock().unwrap().cfg.settings.brightness;
            plain("Key brightness", b, format!("{b}%"))
        }
        Kind::Backlight => {
            let b = s.kbd.lock().unwrap().info.brightness?;
            plain("Backlight", b, format!("{b}%"))
        }
        Kind::Speed => {
            let v = s.kbd.lock().unwrap().info.speed?;
            plain("Effect speed", v.saturating_mul(20), v.to_string())
        }
    }
}

/// A knob was turned or pressed: show the new level on the icon and the card. Quick turns are folded together.
pub fn knob(app: &AppHandle, knob: usize, action: &Action) {
    static TX: OnceLock<Mutex<Sender<(usize, Kind)>>> = OnceLock::new();
    let Some(kind) = kind_of(action) else { return };
    let tx = TX.get_or_init(|| {
        let (tx, rx) = channel::<(usize, Kind)>();
        let app = app.clone();
        std::thread::spawn(move || {
            while let Ok(mut req) = rx.recv() {
                loop {
                    while let Ok(newer) = rx.try_recv() {
                        req = newer;
                    }
                    if let Some(level) = read_level(&app, req.0, &req.1) {
                        set_level(&app, Some(level));
                    }
                    match rx.recv_timeout(LEVEL_TIME) {
                        Ok(next) => req = next,
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                set_level(&app, None);
            }
        });
        Mutex::new(tx)
    });
    let _ = tx.lock().unwrap().send((knob, kind));
}

/// A game or presentation fills the screen: nothing may pop up over it.
#[cfg(windows)]
fn full_screen() -> bool {
    use windows_sys::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN};
    let mut state = 0;
    let ok = unsafe { SHQueryUserNotificationState(&mut state) } >= 0;
    ok && [QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN].contains(&state)
}
#[cfg(not(windows))]
fn full_screen() -> bool {
    false
}

fn set_level(app: &AppHandle, level: Option<Level>) {
    let (show, hide) = {
        let mut st = STATE.lock().unwrap();
        let had = st.level.is_some();
        st.level = level;
        (st.level.is_some(), had && st.level.is_none() && !st.hovering)
    };
    refresh_icon(app);
    if show && !full_screen() {
        show_card(app);
    } else if hide {
        hide_card(app);
    } else {
        let _ = app.emit_to(CARD_LABEL, "card", ());
    }
}

// ---------------------------------------------------------------- card window

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Card {
    Status { connected: bool, scene: String, page: usize, pages: usize, update: Option<String> },
    Level(Level),
}

#[tauri::command]
pub fn card_content(app: AppHandle) -> Card {
    if let Some(level) = STATE.lock().unwrap().level.clone() {
        return Card::Level(level);
    }
    let s = shared(&app);
    let (cfg, st) = s.snapshot();
    let scene = cfg.scenes.iter().find(|sc| sc.id == st.scene_id);
    let connected = s.device_name.lock().unwrap().is_some();
    let update = s.update.lock().unwrap().as_ref().filter(|u| u.available).map(|u| u.latest.clone());
    Card::Status {
        connected,
        scene: scene.map(|sc| sc.name.clone()).unwrap_or_default(),
        page: st.page + 1,
        pages: scene.map(|sc| sc.pages.len()).unwrap_or(1),
        update,
    }
}

/// Where the card goes, in screen pixels: above the tray icon (below it when the taskbar is at the top),
/// inside the screen's work area.
fn place(app: &AppHandle, height: f64) -> (i32, i32, i32, i32) {
    let icon = app.tray_by_id("main").and_then(|t| t.rect().ok().flatten()).map(|r| {
        let p = r.position.to_physical::<f64>(1.0);
        let s = r.size.to_physical::<f64>(1.0);
        (p.x, p.y, s.width, s.height)
    });
    let mon = icon
        .and_then(|(x, y, w, h)| app.monitor_from_point(x + w / 2.0, y + h / 2.0).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(m) = mon else { return (0, 0, CARD_W as i32, height as i32) };
    let scale = m.scale_factor();
    let (w, h) = (CARD_W * scale, height * scale);
    let wa = m.work_area();
    let (l, t) = (wa.position.x as f64, wa.position.y as f64);
    let (r, b) = (l + wa.size.width as f64, t + wa.size.height as f64);
    let (mut x, mut y) = (r - w, b - h);
    if let Some((ix, iy, iw, ih)) = icon {
        x = ix + iw / 2.0 - w / 2.0;
        y = if iy - h < t { iy + ih } else { iy - h };
    }
    x = x.clamp(l, (r - w).max(l));
    y = y.clamp(t, (b - h).max(t));
    (x.round() as i32, y.round() as i32, w.round() as i32, h.round() as i32)
}

/// Shows or hides without ever taking the keyboard focus from what the user is doing.
#[cfg(windows)]
fn set_shown(w: &WebviewWindow, at: Option<(i32, i32, i32, i32)>) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE};
    let Ok(hwnd) = w.hwnd() else { return };
    let h = hwnd.0 as _;
    unsafe {
        match at {
            Some((x, y, cx, cy)) => {
                SetWindowPos(h, HWND_TOPMOST, x, y, cx, cy, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
            None => {
                ShowWindow(h, SW_HIDE);
            }
        }
    }
}
#[cfg(not(windows))]
fn set_shown(w: &WebviewWindow, at: Option<(i32, i32, i32, i32)>) {
    match at {
        Some((x, y, cx, cy)) => {
            let _ = w.set_size(tauri::PhysicalSize::new(cx as u32, cy as u32));
            let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
            let _ = w.show();
        }
        None => {
            let _ = w.hide();
        }
    }
}

/// Asks the page to draw what is current; it answers with `card_ready`, which shows the window.
fn show_card(app: &AppHandle) {
    SHOWN.fetch_add(1, Ordering::SeqCst);
    let _building = BUILDING.lock().unwrap();
    if app.get_webview_window(CARD_LABEL).is_some() {
        let _ = app.emit_to(CARD_LABEL, "card", ());
        return;
    }
    let built = WebviewWindowBuilder::new(app, CARD_LABEL, WebviewUrl::App("traycard.html".into()))
        .title("LiteDock")
        .inner_size(CARD_W, 100.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .initialization_script(theme_script(app))
        .build();
    if let Ok(w) = built {
        let _ = w.set_ignore_cursor_events(true);
    }
}

/// The page has drawn itself, `height` px high.
#[tauri::command(async)]
pub fn card_ready(app: AppHandle, height: f64) {
    let wanted = || {
        let st = STATE.lock().unwrap();
        st.hovering || st.level.is_some() && !full_screen()
    };
    let Some(w) = app.get_webview_window(CARD_LABEL) else { return };
    if !wanted() {
        return;
    }
    let at = place(&app, height.clamp(40.0, 400.0));
    if wanted() {
        set_shown(&w, Some(at));
    }
}

fn hide_card(app: &AppHandle) {
    let Some(w) = app.get_webview_window(CARD_LABEL) else { return };
    set_shown(&w, None);
    // Keep it for quick reuse, then free the WebView (low memory at idle).
    let shown = SHOWN.load(Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(45));
        if SHOWN.load(Ordering::SeqCst) == shown {
            discard_card(&app);
        }
    });
}

pub fn discard_card(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(CARD_LABEL) {
        let _ = w.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_knobs_with_a_level_show_it() {
        assert!(kind_of(&Action::media(MediaKey::VolumeUp)).is_some());
        assert!(kind_of(&Action::media(MediaKey::Mute)).is_some());
        assert!(kind_of(&Action::Brightness { delta: 5 }).is_some());
        assert!(kind_of(&Action::media(MediaKey::Next)).is_none());
        assert!(kind_of(&Action::NextPage).is_none());
    }
}
