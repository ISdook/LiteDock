#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod device;
mod os;
mod plugins;
mod updater;

use base64::Engine as _;
use device::DevCmd;
use litedock_core::engine::Engine;
use litedock_core::importer::{self, ImportReport};
use litedock_core::model::*;
use litedock_core::protocol::Input;
use litedock_core::render::{self, FontArc, Overlay, Rendered};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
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
    host: OnceLock<Arc<plugins::Host>>,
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
}

fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("LiteDock")
        .inner_size(1360.0, 860.0)
        .min_inner_size(1080.0, 680.0)
        .build();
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
}

#[tauri::command]
fn bootstrap(s: S) -> Boot {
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
    }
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
fn save_config(s: S, config: Config) -> AppState {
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

#[tauri::command]
fn test_action(app: AppHandle, s: S, action: Action) {
    let out = s.engine.lock().unwrap().perform(&action);
    if out.moved {
        after_move(&app);
    }
    if let Some(a) = out.run {
        std::thread::spawn(move || os::run(&a));
    }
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
    let name = plugins::install(&f.into_path().map_err(|e| e.to_string())?, &s.paths.plugins)?;
    reload_plugins(&s);
    Ok(Some(name))
}

/// Copy every plugin from Stream Dock's folder into LiteDock (so they survive uninstalling Stream Dock).
#[tauri::command(async)]
fn copy_streamdock_plugins(s: S) -> Result<usize, String> {
    let src = importer::default_streamdock_dir().map(|d| d.join("plugins")).ok_or("Stream Dock plugins folder not found")?;
    let mut n = 0;
    for e in std::fs::read_dir(&src).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        if p.is_dir() && p.to_string_lossy().ends_with(".sdPlugin") && !s.paths.plugins.join(e.file_name()).exists() {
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
    std::fs::remove_dir_all(&p.dir).map_err(|e| e.to_string())?;
    reload_plugins(&s);
    Ok(())
}

#[tauri::command(async)]
fn get_node(s: S) -> Result<(), String> {
    plugins::download_node(&s.paths.data.join("runtime"))?;
    s.push_page();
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
    let (mut scenes, report) = imported;
    let mut cfg = s.engine.lock().unwrap().cfg.clone();
    if mode == "replace" {
        cfg.scenes = scenes;
    } else {
        for sc in &mut scenes {
            if cfg.scene_index(&sc.id).is_some() {
                sc.id = new_id();
            }
        }
        cfg.scenes.extend(scenes);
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
    after_move(&app);
    Ok(Some(ImportResult { config: s.snapshot().0, state, report: ImportReport::default() }))
}

#[tauri::command(async)]
fn check_update(app: AppHandle, s: S) -> Result<updater::UpdateInfo, String> {
    let info = updater::check()?;
    *s.update.lock().unwrap() = Some(info.clone());
    let _ = app.emit("update", info.clone());
    Ok(info)
}

#[tauri::command(async)]
fn install_update(app: AppHandle, s: S) -> Result<(), String> {
    let info = match s.update.lock().unwrap().clone() {
        Some(i) if i.available => i,
        _ => updater::check()?,
    };
    if !info.available {
        return Err("You already have the latest version.".into());
    }
    let installer = updater::download_update(&info)?;
    updater::launch_update(&installer, false)?;
    quit(&app);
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

fn auto_update_loop(app: AppHandle) {
    std::thread::sleep(Duration::from_secs(30));
    loop {
        let s = shared(&app);
        let enabled = s.engine.lock().unwrap().cfg.settings.auto_update;
        let mut wait = Duration::from_secs(6 * 3600);
        if enabled {
            if let Ok(info) = updater::check() {
                *s.update.lock().unwrap() = Some(info.clone());
                let _ = app.emit("update", info.clone());
                if info.available {
                    if app.get_webview_window("main").is_some() {
                        // Editor open: the banner offers "Install now"; try again later.
                        wait = Duration::from_secs(10 * 60);
                    } else if let Ok(path) = updater::download_update(&info) {
                        if updater::launch_update(&path, true).is_ok() {
                            quit(&app);
                            return;
                        }
                    }
                }
            }
        }
        std::thread::sleep(wait);
    }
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
        if self.app.get_webview_window(&label).is_some() {
            return;
        }
        if let Ok(u) = url.parse() {
            let _ = WebviewWindowBuilder::new(&self.app, label, WebviewUrl::CustomProtocol(u))
                .title(format!("LiteDock plugin – {}", plugin.name))
                .visible(false)
                .skip_taskbar(true)
                .build();
        }
    }

    fn stop_html(&self, plugin_uuid: &str) {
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

fn html_label(uuid: &str) -> String {
    let clean: String = uuid.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    format!("plg-{clean}")
}

fn main() {
    let hidden = std::env::args().any(|a| a == "--hidden");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_window(app)))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            bootstrap,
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
            copy_streamdock_plugins,
            remove_plugin,
            get_node,
            open_plugins_folder,
            save_icon,
            plugin_icon,
            drop_path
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
                host: OnceLock::new(),
            });
            if first_run {
                sh.save_config();
            }
            app.manage(sh.clone());
            let host = plugins::Host::new(
                Arc::new(AppHost { app: app.handle().clone(), pending: Arc::new(AtomicBool::new(false)), log: sh.paths.data.join("plugins.log") }),
                plugin_dirs(&sh.paths),
                &sh.paths.data,
            );
            let _ = sh.host.set(host.clone());
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(5));
                host.monitor_tick();
            });
            os::set_autostart(settings.start_with_windows);

            let _ = tx.send(DevCmd::Brightness(settings.brightness));
            let _ = tx.send(DevCmd::Animations(settings.animations));
            sh.push_page();

            let h = app.handle().clone();
            let on_input: device::InputFn = Arc::new(move |input: Input| {
                let s = shared(&h);
                let out = s.engine.lock().unwrap().handle_input(input);
                let _ = h.emit("input", input);
                if out.moved {
                    after_move(&h);
                }
                if let Some(b) = out.brightness {
                    let _ = s.dev.send(DevCmd::Brightness(b));
                    s.save_config();
                    let _ = h.emit("brightness", b);
                }
                if let Some(a) = out.run {
                    std::thread::spawn(move || os::run(&a));
                }
                for ev in &out.plugin {
                    s.host().input(ev);
                }
            });
            let h = app.handle().clone();
            let on_status: device::StatusFn = Arc::new(move |name: Option<String>| {
                *shared(&h).device_name.lock().unwrap() = name.clone();
                let _ = h.emit("device", name);
            });
            device::spawn(tx, rx, on_input, on_status);

            // Tray
            let open = MenuItem::with_id(app, "open", "Open LiteDock", true, None::<&str>)?;
            let upd = MenuItem::with_id(app, "update", "Check for updates", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &upd, &sep, &quit_i])?;
            let mut tray = TrayIconBuilder::with_id("main")
                .tooltip("LiteDock")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id().as_ref() {
                    "open" => show_window(app),
                    "update" => {
                        show_window(app);
                        let _ = app.emit("check-update", ());
                    }
                    "quit" => quit(app),
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                        show_window(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            if !hidden {
                show_window(app.handle());
            }
            let h = app.handle().clone();
            std::thread::spawn(move || auto_update_loop(h));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building LiteDock")
        .run(|_app, ev| {
            // Closing the editor window frees the WebView; LiteDock keeps running in the tray.
            if let RunEvent::ExitRequested { api, code, .. } = ev {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}
