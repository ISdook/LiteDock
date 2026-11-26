#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod device;
mod os;
mod updater;

use base64::Engine as _;
use device::DevCmd;
use litedock_core::engine::Engine;
use litedock_core::importer::{self, ImportReport};
use litedock_core::model::*;
use litedock_core::protocol::Input;
use litedock_core::render::{self, FontArc, Rendered};
use serde::Serialize;
use std::collections::HashMap;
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
}

type S<'a> = State<'a, Arc<Shared>>;

impl Shared {
    fn rendered(&self, b: &Button, animate: bool) -> Arc<Rendered> {
        let key = format!("{animate}|{}", serde_json::to_string(b).unwrap_or_default());
        if let Some(r) = self.cache.lock().unwrap().get(&key) {
            return r.clone();
        }
        let r = Arc::new(render::render_button(b, &self.paths.images, self.font.as_ref(), animate));
        let mut c = self.cache.lock().unwrap();
        if c.len() > 96 {
            c.clear();
        }
        c.insert(key, r.clone());
        r
    }

    /// Send the current page to the keyboard.
    fn push_page(&self) {
        let (page, animate) = {
            let e = self.engine.lock().unwrap();
            (e.page().clone(), e.cfg.settings.animations)
        };
        let keys = page.keys.iter().map(|k| k.as_ref().map(|b| self.rendered(b, animate))).collect();
        let _ = self.dev.send(DevCmd::Show(keys));
    }

    fn preview(&self, b: &Button) -> String {
        let key = serde_json::to_string(b).unwrap_or_default();
        if let Some(p) = self.previews.lock().unwrap().get(&key) {
            return p.clone();
        }
        let png = render::preview_png(b, &self.paths.images, self.font.as_ref(), 128);
        let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png));
        let mut c = self.previews.lock().unwrap();
        if c.len() > 300 {
            c.clear();
        }
        c.insert(key, url.clone());
        url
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
        .inner_size(1180.0, 740.0)
        .min_inner_size(920.0, 620.0)
        .build();
}

fn quit(app: &AppHandle) {
    let s = shared(app);
    s.save_state();
    let _ = s.dev.send(DevCmd::Quit);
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
        Some(p) => p.keys.iter().map(|k| k.as_ref().map(|b| s.preview(b))).collect(),
        None => vec![],
    }
}

#[tauri::command(async)]
fn preview_button(s: S, button: Button) -> String {
    s.preview(&button)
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
            open_data_folder
        ])
        .setup(move |app| {
            let data = data_dir();
            let paths = Paths {
                config: data.join("config.json"),
                state: data.join("state.json"),
                images: data.join("images"),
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
            });
            if first_run {
                sh.save_config();
            }
            app.manage(sh.clone());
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
