//! Plugin host compatible with the Elgato Stream Deck SDK and Mirabox Stream Dock SDK.
//!
//! Plugins are folders named `<uuid>.sdPlugin` with a `manifest.json`. They are started
//! only when one of their actions is used, and talk to us over a local WebSocket using
//! the standard protocol (`registerPlugin`, `keyDown`, `setImage`, `setSettings`, ...).
//! Kinds: Node.js (`CodePath` ends with .js/.mjs/.cjs), executables (.exe), HTML (run in
//! a hidden WebView) and code-less hotkey plugins (actions carry hotkey settings).

use base64::Engine as _;
use litedock_core::engine::Instance;
use litedock_core::model::{Combo, PluginRef};
use litedock_core::render::Overlay;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tungstenite::protocol::Role;
use tungstenite::{Message, WebSocket};

pub const DEVICE_ID: &str = "LITEDOCK-K1PRO";
/// Reported to plugins as the host version (Stream Dock 3.x so Mirabox plugins enable their Stream Dock code paths).
pub const HOST_VERSION: &str = "3.10.188.226";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Node,
    Exe,
    Html,
    /// No code: actions are hotkeys (Stream Dock "hotkey plugins").
    Hotkeys,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateDef {
    #[serde(skip)]
    pub image: Option<PathBuf>,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginAction {
    pub uuid: String,
    pub name: String,
    pub tooltip: String,
    /// URL of the list icon for the editor.
    pub icon_url: Option<String>,
    #[serde(skip)]
    pub icon: Option<PathBuf>,
    pub states: Vec<StateDef>,
    /// Relative path of the property inspector page.
    pub property_inspector: Option<String>,
    pub controllers: Vec<String>,
    pub visible: bool,
    #[serde(skip)]
    pub default_settings: Value,
    pub disable_automatic_states: bool,
    /// Can go on a key / on a knob.
    pub key: bool,
    pub dial: bool,
}

impl PluginAction {
    pub fn is_dial(&self) -> bool {
        self.controllers.iter().any(|c| c.eq_ignore_ascii_case("knob") || c.eq_ignore_ascii_case("encoder"))
    }
    pub fn is_key(&self) -> bool {
        self.controllers.is_empty() || self.controllers.iter().any(|c| c.eq_ignore_ascii_case("keypad"))
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plugin {
    pub uuid: String,
    pub name: String,
    pub category: String,
    pub version: String,
    pub author: String,
    pub icon_url: Option<String>,
    pub kind: Kind,
    /// "litedock" (installed into LiteDock) or "streamdock" (read from Stream Dock's folder).
    pub source: String,
    pub needs_node: bool,
    pub actions: Vec<PluginAction>,
    #[serde(skip)]
    pub dir: PathBuf,
    #[serde(skip)]
    pub code: Option<String>,
    #[serde(skip)]
    pub monitor: Vec<String>,
}

fn strip_bom(b: &[u8]) -> &[u8] {
    b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b)
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(strip_bom(&std::fs::read(p).ok()?)).ok()
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").trim().to_string()
}

/// Elgato image paths usually omit the extension.
pub fn resolve_image(dir: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() {
        return None;
    }
    let base = dir.join(rel.trim_start_matches(['/', '\\']));
    if base.is_file() {
        return Some(base);
    }
    for ext in ["png", "svg", "gif", "jpg", "jpeg", "webp"] {
        for suffix in ["", "@2x"] {
            let p = PathBuf::from(format!("{}{suffix}.{ext}", base.display()));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// URL the editor (and plugin web pages) use to load files from a plugin folder.
pub fn file_url(plugin_uuid: &str, rel: &str) -> String {
    let rel = rel.replace('\\', "/");
    let enc: String = url_escape(plugin_uuid);
    let path: String = rel.split('/').map(url_escape).collect::<Vec<_>>().join("/");
    if cfg!(windows) {
        format!("http://plugin.localhost/{enc}/{path}")
    } else {
        format!("plugin://localhost/{enc}/{path}")
    }
}

fn url_escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn url_unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            // `get` instead of slicing: the two bytes after '%' may be part of a longer character.
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn rel_url(plugin: &str, dir: &Path, p: &Path) -> Option<String> {
    p.strip_prefix(dir).ok().map(|r| file_url(plugin, &r.to_string_lossy()))
}

/// Parse one `*.sdPlugin` folder.
pub fn load_plugin(dir: &Path, source: &str) -> Option<Plugin> {
    let m = read_json(&dir.join("manifest.json"))?;
    let folder = dir.file_name()?.to_string_lossy().to_string();
    let uuid = match s(&m, "UUID") {
        u if !u.is_empty() => u,
        _ => folder.trim_end_matches(".sdPlugin").to_string(),
    };
    let en = ["en.json", "en_US.json", "en-US.json", "en_us.json"]
        .iter()
        .find_map(|f| read_json(&dir.join(f)))
        .unwrap_or(Value::Null);
    let loc = |key: &str, field: &str, fallback: String| -> String {
        let v = if key.is_empty() { en.get(field) } else { en.get(key).and_then(|a| a.get(field)) };
        v.and_then(|x| x.as_str()).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).unwrap_or(fallback)
    };
    let code = [s(&m, "CodePathWin"), s(&m, "CodePath")].into_iter().find(|c| !c.is_empty());
    let kind = match code.as_deref().map(|c| c.to_ascii_lowercase()) {
        None => Kind::Hotkeys,
        Some(c) if c.ends_with(".js") || c.ends_with(".mjs") || c.ends_with(".cjs") => Kind::Node,
        Some(c) if c.ends_with(".html") || c.ends_with(".htm") => Kind::Html,
        Some(_) => Kind::Exe,
    };
    let plugin_pi = s(&m, "PropertyInspectorPath");
    let mut actions = Vec::new();
    for a in m.get("Actions").and_then(|x| x.as_array()).cloned().unwrap_or_default() {
        let au = s(&a, "UUID");
        if au.is_empty() {
            continue;
        }
        let icon = resolve_image(dir, &s(&a, "Icon"));
        let states = a
            .get("States")
            .and_then(|x| x.as_array())
            .map(|st| {
                st.iter()
                    .map(|x| StateDef { image: resolve_image(dir, &s(x, "Image")), title: s(x, "Title") })
                    .collect()
            })
            .unwrap_or_default();
        let pi = match s(&a, "PropertyInspectorPath") {
            p if !p.is_empty() => Some(p),
            _ if !plugin_pi.is_empty() => Some(plugin_pi.clone()),
            _ => None,
        };
        actions.push(PluginAction {
            name: loc(&au, "Name", s(&a, "Name")),
            tooltip: loc(&au, "Tooltip", s(&a, "Tooltip")),
            icon_url: icon.as_ref().and_then(|p| rel_url(&uuid, dir, p)),
            icon,
            states,
            property_inspector: pi,
            controllers: a
                .get("Controllers")
                .and_then(|x| x.as_array())
                .map(|c| c.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default(),
            visible: a.get("VisibleInActionsList").and_then(|x| x.as_bool()).unwrap_or(true),
            default_settings: a.get("Settings").cloned().filter(|v| v.is_object()).unwrap_or_else(|| json!({})),
            disable_automatic_states: a.get("DisableAutomaticStates").and_then(|x| x.as_bool()).unwrap_or(false),
            key: false,
            dial: false,
            uuid: au,
        });
        let last = actions.last_mut().unwrap();
        last.key = last.is_key();
        last.dial = last.is_dial();
    }
    let icon = resolve_image(dir, &s(&m, "CategoryIcon")).or_else(|| resolve_image(dir, &s(&m, "Icon")));
    let name = loc("", "Name", s(&m, "Name"));
    Some(Plugin {
        category: loc("", "Category", match s(&m, "Category") {
            c if c.is_empty() => name.clone(),
            c => c,
        }),
        name,
        version: s(&m, "Version"),
        author: s(&m, "Author"),
        icon_url: icon.as_ref().and_then(|p| rel_url(&uuid, dir, p)),
        needs_node: matches!(kind, Kind::Node),
        kind,
        source: source.to_string(),
        actions,
        code,
        monitor: m
            .get("ApplicationsToMonitor")
            .and_then(|a| a.get("windows"))
            .and_then(|x| x.as_array())
            .map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect())
            .unwrap_or_default(),
        dir: dir.to_path_buf(),
        uuid,
    })
}

/// LiteDock's own plugin folder first, then Stream Dock's.
pub fn discover(dirs: &[(PathBuf, &str)]) -> Vec<Plugin> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (dir, source) in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() && p.to_string_lossy().to_ascii_lowercase().ends_with(".sdplugin") {
                if let Some(pl) = load_plugin(&p, source) {
                    if seen.insert(pl.uuid.clone()) {
                        out.push(pl);
                    }
                }
            }
        }
    }
    out.sort_by_key(|p| p.category.to_lowercase());
    out
}

/// Hotkey from a code-less Stream Dock hotkey plugin action's settings.
pub fn hotkey_from_settings(v: &Value) -> Option<Combo> {
    let b = |k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
    let vk = v.get("VKeyCode").and_then(|x| x.as_i64()).unwrap_or(-1);
    let c = Combo {
        ctrl: b("KeyCtrl") || b("RKeyCtrl"),
        shift: b("KeyShift") || b("RKeyShift"),
        alt: b("KeyOption") || b("RKeyOption"),
        win: b("KeyCmd") || b("RKeyCmd"),
        vk: if (1..=0xFE).contains(&vk) { vk as u16 } else { 0 },
    };
    (!c.is_empty()).then_some(c)
}

/// Decode a `data:` URL (png/jpeg/gif/webp/svg) or raw base64 image into RGBA.
pub fn decode_image(data: &str) -> Option<image::RgbaImage> {
    let data = data.trim();
    let (meta, body) = match data.strip_prefix("data:") {
        Some(rest) => rest.split_once(',')?,
        None => ("", data),
    };
    let bytes = if meta.contains(";base64") || meta.is_empty() {
        base64::engine::general_purpose::STANDARD.decode(body.trim()).ok()?
    } else {
        url_unescape(body).into_bytes()
    };
    if meta.contains("svg") || bytes.trim_ascii_start().starts_with(b"<svg") || bytes.trim_ascii_start().starts_with(b"<?xml") {
        return render_svg(&bytes, 144);
    }
    image::load_from_memory(&bytes).ok().map(|i| i.to_rgba8())
}

pub fn render_svg(bytes: &[u8], size: u32) -> Option<image::RgbaImage> {
    let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
    let ts = tree.size();
    let scale = size as f32 / ts.width().max(ts.height()).max(1.0);
    let mut pm = resvg::tiny_skia::Pixmap::new(size, size)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pm.as_mut());
    // tiny-skia stores premultiplied RGBA
    let mut px = pm.take();
    for c in px.chunks_mut(4) {
        let a = c[3] as u32;
        if a > 0 && a < 255 {
            for v in &mut c[..3] {
                *v = ((*v as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    image::RgbaImage::from_raw(size, size, px)
}

// ------------------------------------------------------------------ host

/// Callbacks into the rest of the app.
pub trait HostApp: Send + Sync + 'static {
    /// A visible key's look changed (redraw device + editor).
    fn refresh(&self);
    /// Plugin changed an action's settings or state: update config.
    fn update_action(&self, context: &str, f: &dyn Fn(&mut PluginRef));
    fn settings_of(&self, context: &str) -> Option<PluginRef>;
    fn open_url(&self, url: &str);
    fn start_html(&self, plugin: &Plugin, url: String);
    fn stop_html(&self, plugin_uuid: &str);
    fn log(&self, msg: &str);
}

struct Conn {
    tx: Sender<String>,
    plugin: String,
    id: u64,
}

static CONN_IDS: AtomicU64 = AtomicU64::new(1);

pub struct Host {
    pub port: u16,
    plugins: RwLock<Vec<Arc<Plugin>>>,
    /// plugin uuid -> connection
    conns: Mutex<HashMap<String, Conn>>,
    /// context -> property inspector connection
    pis: Mutex<HashMap<String, Conn>>,
    /// messages waiting for a plugin to register
    pending: Mutex<HashMap<String, Vec<String>>>,
    procs: Mutex<HashMap<String, Child>>,
    /// plugin uuid -> last lines the plugin wrote to stderr (shown in errors.log if it dies)
    stderr: Mutex<HashMap<String, Tail>>,
    started: Mutex<HashSet<String>>,
    visible: Mutex<HashMap<String, Instance>>,
    pub overlays: Mutex<HashMap<String, Overlay>>,
    global: Mutex<Value>,
    global_path: PathBuf,
    runtime_dir: PathBuf,
    version: AtomicU64,
    app: Arc<dyn HostApp>,
    running_apps: Mutex<HashSet<String>>,
}

fn info_json(plugin: &Plugin) -> String {
    json!({
        "application": {"font": "Segoe UI", "language": "en", "platform": "windows", "platformVersion": "10.0.22631", "version": HOST_VERSION},
        "plugin": {"uuid": plugin.uuid, "version": plugin.version},
        "devicePixelRatio": 1,
        "colors": {
            "buttonPressedBackgroundColor": "#303030FF", "buttonPressedBorderColor": "#646464FF",
            "buttonPressedTextColor": "#969696FF", "disabledColor": "#7389A959",
            "highlightColor": "#7389A9FF", "mouseDownColor": "#6A7F9FFF"
        },
        "devices": [{"id": DEVICE_ID, "name": "K1 Pro", "size": {"columns": 3, "rows": 2}, "type": 0}]
    })
    .to_string()
}

impl Host {
    pub fn new(app: Arc<dyn HostApp>, plugin_dirs: Vec<(PathBuf, &'static str)>, data_dir: &Path) -> Arc<Host> {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind plugin socket");
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
        let global_path = data_dir.join("plugin-settings.json");
        let host = Arc::new(Host {
            port,
            plugins: RwLock::new(discover(&plugin_dirs).into_iter().map(Arc::new).collect()),
            conns: Mutex::new(HashMap::new()),
            pis: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            procs: Mutex::new(HashMap::new()),
            stderr: Mutex::new(HashMap::new()),
            started: Mutex::new(HashSet::new()),
            visible: Mutex::new(HashMap::new()),
            overlays: Mutex::new(HashMap::new()),
            global: Mutex::new(read_json(&global_path).unwrap_or_else(|| json!({}))),
            global_path,
            runtime_dir: data_dir.join("runtime"),
            version: AtomicU64::new(1),
            app,
            running_apps: Mutex::new(HashSet::new()),
        });
        let h = host.clone();
        std::thread::Builder::new()
            .name("plugin-ws".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let h = h.clone();
                    std::thread::spawn(move || h.serve(stream));
                }
            })
            .ok();
        host
    }

    pub fn reload(&self, dirs: &[(PathBuf, &str)]) {
        *self.plugins.write().unwrap() = discover(dirs).into_iter().map(Arc::new).collect();
    }

    pub fn list(&self) -> Vec<Arc<Plugin>> {
        self.plugins.read().unwrap().clone()
    }

    pub fn find_action(&self, action_uuid: &str) -> Option<(Arc<Plugin>, PluginAction)> {
        self.plugins.read().unwrap().iter().find_map(|p| {
            p.actions.iter().find(|a| a.uuid == action_uuid).map(|a| (p.clone(), a.clone()))
        })
    }

    pub fn plugin(&self, uuid: &str) -> Option<Arc<Plugin>> {
        self.plugins.read().unwrap().iter().find(|p| p.uuid == uuid).cloned()
    }

    pub fn file_for_url_path(&self, path: &str) -> Option<PathBuf> {
        let path = path.trim_start_matches('/');
        let (plugin, rel) = path.split_once('/')?;
        let plugin = self.plugin(&url_unescape(plugin))?;
        let rel = url_unescape(rel.split(['?', '#']).next().unwrap_or(""));
        let full = plugin.dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        let canon = full.canonicalize().ok()?;
        let root = plugin.dir.canonicalize().ok()?;
        canon.starts_with(&root).then_some(canon)
    }

    fn bump(&self) -> u64 {
        self.version.fetch_add(1, Ordering::Relaxed) + 1
    }

    // ------------------------------------------------------------ sending

    fn send_plugin(&self, plugin_uuid: &str, msg: Value) {
        let text = msg.to_string();
        if let Some(c) = self.conns.lock().unwrap().get(plugin_uuid) {
            if c.tx.send(text.clone()).is_ok() {
                return;
            }
        }
        let mut p = self.pending.lock().unwrap();
        let q = p.entry(plugin_uuid.to_string()).or_default();
        if q.len() < 200 {
            q.push(text);
        }
    }

    fn send_pi(&self, context: &str, msg: Value) {
        if let Some(c) = self.pis.lock().unwrap().get(context) {
            let _ = c.tx.send(msg.to_string());
        }
    }

    fn payload(&self, inst: &Instance) -> Value {
        json!({
            "settings": inst.action.settings,
            "coordinates": {"column": inst.coords.0, "row": inst.coords.1},
            "state": inst.action.state,
            "isInMultiAction": false,
            "controller": inst.controller,
        })
    }

    fn event(&self, name: &str, inst: &Instance, extra: Option<Value>) -> Value {
        let mut payload = self.payload(inst);
        if let (Some(Value::Object(e)), Value::Object(p)) = (extra, &mut payload) {
            p.extend(e);
        }
        json!({"event": name, "action": inst.action.uuid, "context": inst.context, "device": DEVICE_ID, "payload": payload})
    }

    // ------------------------------------------------------------ lifecycle

    fn node_path(&self) -> Option<PathBuf> {
        let mut c = vec![self.runtime_dir.join("node.exe")];
        for base in [r"C:\Program Files (x86)\StreamDock\node", r"C:\Program Files\StreamDock\node"] {
            c.push(Path::new(base).join("node20.exe"));
            c.push(Path::new(base).join("node.exe"));
        }
        if let Some(p) = std::env::var_os("ProgramFiles") {
            c.push(PathBuf::from(p).join("nodejs").join("node.exe"));
        }
        if let Some(path) = c.into_iter().find(|p| p.is_file()) {
            return Some(path);
        }
        // node on PATH
        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths).map(|d| d.join(if cfg!(windows) { "node.exe" } else { "node" })).find(|p| p.is_file())
        })
    }

    pub fn has_node(&self) -> bool {
        self.node_path().is_some()
    }

    /// Start a plugin if it isn't running. Returns an error message for the editor.
    pub fn ensure_started(&self, plugin: &Arc<Plugin>) -> Result<(), String> {
        self.start(plugin).map(|_| ())
    }

    /// Start a plugin again after it stopped, and tell it which of its keys are showing.
    fn wake(&self, plugin: &Arc<Plugin>) {
        if self.start(plugin) != Ok(true) {
            return;
        }
        let showing: Vec<Instance> = self.visible.lock().unwrap().values().filter(|i| plugin.actions.iter().any(|a| a.uuid == i.action.uuid)).cloned().collect();
        for mut inst in showing {
            if let Some(pr) = self.app.settings_of(&inst.context) {
                inst.action = pr;
            }
            self.send_plugin(&plugin.uuid, self.event("willAppear", &inst, None));
        }
    }

    /// Ok(true) when this call started the plugin, Ok(false) when it was already running.
    fn start(&self, plugin: &Arc<Plugin>) -> Result<bool, String> {
        if matches!(plugin.kind, Kind::Hotkeys) {
            return Ok(false);
        }
        {
            let mut started = self.started.lock().unwrap();
            if started.contains(&plugin.uuid) {
                // still alive?
                let mut procs = self.procs.lock().unwrap();
                match procs.get_mut(&plugin.uuid).map(|c| c.try_wait()) {
                    Some(Ok(Some(_))) => {
                        procs.remove(&plugin.uuid);
                        started.remove(&plugin.uuid);
                    }
                    _ => return Ok(false),
                }
            }
            started.insert(plugin.uuid.clone());
        }
        let code = plugin.code.clone().unwrap_or_default();
        let args = [
            "-port".to_string(),
            self.port.to_string(),
            "-pluginUUID".to_string(),
            plugin.uuid.clone(),
            "-registerEvent".to_string(),
            "registerPlugin".to_string(),
            "-info".to_string(),
            info_json(plugin),
        ];
        let result: Result<Option<Child>, String> = match plugin.kind {
            Kind::Html => {
                let url = format!(
                    "{}?ldport={}&lduuid={}&ldevent=registerPlugin&ldinfo={}",
                    file_url(&plugin.uuid, &code),
                    self.port,
                    url_escape(&plugin.uuid),
                    url_escape(&info_json(plugin))
                );
                self.app.start_html(plugin, url);
                Ok(None)
            }
            Kind::Node => match self.node_path() {
                None => Err("This plugin needs Node.js. Click “Get Node.js” in the plugin's settings.".to_string()),
                Some(node) => spawn(Command::new(node).arg(plugin.dir.join(&code)).args(&args).current_dir(&plugin.dir)),
            },
            Kind::Exe => spawn(Command::new(plugin.dir.join(&code)).args(&args).current_dir(&plugin.dir)),
            Kind::Hotkeys => Ok(None),
        };
        match result {
            Ok(child) => {
                if let Some(mut child) = child {
                    if let Some(err) = child.stderr.take() {
                        self.stderr.lock().unwrap().insert(plugin.uuid.clone(), read_tail(err, &plugin.uuid));
                    }
                    self.procs.lock().unwrap().insert(plugin.uuid.clone(), child);
                }
                self.app.log(&format!("started plugin {}", plugin.uuid));
                Ok(true)
            }
            Err(e) => {
                self.started.lock().unwrap().remove(&plugin.uuid);
                self.app.log(&format!("plugin {} failed to start: {e}", plugin.uuid));
                crate::errlog::error("plugin", &format!("{} ({}) failed to start: {e}", plugin.name, plugin.uuid));
                Err(e)
            }
        }
    }

    /// A plugin's connection closed. If its process ended on its own (LiteDock didn't stop it),
    /// note that in errors.log with the end of what it printed to stderr.
    fn check_exit(&self, uuid: &str) {
        for _ in 0..10 {
            let status = {
                let mut procs = self.procs.lock().unwrap();
                match procs.get_mut(uuid).map(|c| c.try_wait()) {
                    None => return, // stopped by LiteDock (or never a process)
                    Some(Ok(Some(st))) => {
                        procs.remove(uuid);
                        Some(st)
                    }
                    Some(Ok(None)) => None,
                    Some(Err(_)) => return,
                }
            };
            if let Some(st) = status {
                let name = self.list().iter().find(|p| p.uuid == uuid).map(|p| p.name.clone()).unwrap_or_else(|| uuid.to_string());
                let code = match st.code() {
                    Some(c) if c < 0 || c > 0xFFFF => format!("exit code 0x{:08X}", c as u32),
                    Some(c) => format!("exit code {c}"),
                    None => "no exit code".into(),
                };
                let tail = self.stderr.lock().unwrap().remove(uuid).map(|t| t.lock().unwrap().iter().cloned().collect::<Vec<_>>().join("\n")).unwrap_or_default();
                let mut msg = format!("{name} ({uuid}) stopped unexpectedly ({code}). LiteDock starts it again when one of its keys is used.");
                if !tail.trim().is_empty() {
                    msg.push_str("\nLast error output:\n");
                    msg.push_str(&tail);
                }
                self.app.log(&msg);
                if st.success() {
                    crate::errlog::warn("plugin", &msg);
                } else {
                    crate::errlog::error("plugin", &msg);
                }
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }

    /// Stop every plugin and forget what they were showing, so the next [`Host::set_visible`] starts the
    /// ones on screen again.
    pub fn stop_all(&self) {
        for (_, mut c) in self.procs.lock().unwrap().drain() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let started: Vec<String> = self.started.lock().unwrap().drain().collect();
        for p in started {
            self.app.stop_html(&p);
        }
        self.conns.lock().unwrap().clear();
        self.pending.lock().unwrap().clear();
        self.stderr.lock().unwrap().clear();
        self.visible.lock().unwrap().clear();
        self.overlays.lock().unwrap().clear();
    }

    /// Stop plugins none of whose actions are used anywhere any more.
    pub fn stop_unused(&self, used_actions: &HashSet<String>) {
        let plugins = self.list();
        let started: Vec<String> = self.started.lock().unwrap().iter().cloned().collect();
        for uuid in started {
            let Some(p) = plugins.iter().find(|p| p.uuid == uuid) else { continue };
            if !p.actions.iter().any(|a| used_actions.contains(&a.uuid)) {
                if let Some(mut c) = self.procs.lock().unwrap().remove(&uuid) {
                    let _ = c.kill();
                }
                self.stderr.lock().unwrap().remove(&uuid);
                self.app.stop_html(&uuid);
                self.started.lock().unwrap().remove(&uuid);
                self.conns.lock().unwrap().remove(&uuid);
                self.pending.lock().unwrap().remove(&uuid);
            }
        }
    }

    /// Called with the plugin actions now showing on the keyboard.
    pub fn set_visible(&self, now: Vec<Instance>) {
        let mut vis = self.visible.lock().unwrap();
        let new: HashMap<String, Instance> = now.into_iter().map(|i| (i.context.clone(), i)).collect();
        let gone: Vec<Instance> = vis.iter().filter(|(k, v)| new.get(*k).map(|n| n.action.uuid != v.action.uuid).unwrap_or(true)).map(|(_, v)| v.clone()).collect();
        let appear: Vec<Instance> = new.iter().filter(|(k, v)| vis.get(*k).map(|o| o.action.uuid != v.action.uuid).unwrap_or(true)).map(|(_, v)| v.clone()).collect();
        *vis = new;
        drop(vis);
        for inst in gone {
            if let Some((p, _)) = self.find_action(&inst.action.uuid) {
                self.send_plugin(&p.uuid, self.event("willDisappear", &inst, None));
            }
            self.overlays.lock().unwrap().remove(&inst.context);
        }
        for inst in appear {
            let Some((p, a)) = self.find_action(&inst.action.uuid) else { continue };
            self.set_state_image(&inst.context, &a, inst.action.state);
            if self.ensure_started(&p).is_ok() {
                self.send_plugin(&p.uuid, self.event("willAppear", &inst, None));
            }
        }
    }

    fn set_state_image(&self, context: &str, a: &PluginAction, state: u32) {
        let img = a.states.get(state as usize).or(a.states.first()).and_then(|s| s.image.clone()).or_else(|| a.icon.clone());
        let mut ov = self.overlays.lock().unwrap();
        let e = ov.entry(context.to_string()).or_default();
        e.state_image = img;
        e.version = self.bump();
    }

    /// Key/dial input for a plugin action. Returns true if it was handled.
    pub fn input(&self, ev: &litedock_core::engine::PluginEvent) -> bool {
        use litedock_core::engine::PluginEventKind as K;
        let Some((p, a)) = self.find_action(&ev.action.uuid) else { return false };
        let inst = Instance { context: ev.context.clone(), action: ev.action.clone(), coords: ev.coords, controller: ev.controller };
        if matches!(p.kind, Kind::Hotkeys) {
            if ev.kind == K::KeyDown {
                let settings = if ev.action.settings.get("VKeyCode").is_some() { &ev.action.settings } else { &a.default_settings };
                if let Some(c) = hotkey_from_settings(settings) {
                    crate::os::run(&litedock_core::model::Action::Hotkey { combos: vec![c] });
                }
            }
            return true;
        }
        self.wake(&p);
        let msg = match ev.kind {
            K::KeyDown => self.event("keyDown", &inst, None),
            K::KeyUp => self.event("keyUp", &inst, None),
            K::DialRotate(t) => self.event("dialRotate", &inst, Some(json!({"ticks": t, "pressed": false}))),
            K::DialDown => self.event("dialDown", &inst, None),
            K::DialUp => self.event("dialUp", &inst, None),
        };
        self.send_plugin(&p.uuid, msg);
        // Elgato behaviour: two-state actions flip state on key up.
        if ev.kind == K::KeyUp && a.states.len() == 2 && !a.disable_automatic_states {
            let new_state = 1 - ev.action.state.min(1);
            self.app.update_action(&ev.context, &|pr| pr.state = new_state);
            self.set_state_image(&ev.context, &a, new_state);
            self.app.refresh();
        }
        true
    }

    // ------------------------------------------------------------ websocket

    fn serve(self: Arc<Self>, stream: TcpStream) {
        let _ = stream.set_nodelay(true);
        let Ok(write_stream) = stream.try_clone() else { return };
        let Ok(mut ws) = tungstenite::accept(stream) else { return };
        let mut writer = WebSocket::from_raw_socket(write_stream, Role::Server, None);
        let (tx, rx) = channel::<String>();
        let conn_id = CONN_IDS.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            while let Ok(m) = rx.recv() {
                if writer.send(Message::Text(m)).is_err() {
                    break;
                }
            }
        });
        // Who is this?
        let mut me: Option<(bool, String, String)> = None; // (is_pi, id, plugin uuid)
        loop {
            let msg = match ws.read() {
                Ok(Message::Text(t)) => t,
                Ok(Message::Binary(b)) => String::from_utf8_lossy(&b).into_owned(),
                Ok(Message::Close(_)) | Err(_) => break,
                Ok(_) => continue,
            };
            let Ok(v) = serde_json::from_str::<Value>(&msg) else { continue };
            let event = s(&v, "event");
            match event.as_str() {
                "registerPlugin" => {
                    let uuid = s(&v, "uuid");
                    self.conns.lock().unwrap().insert(uuid.clone(), Conn { tx: tx.clone(), plugin: uuid.clone(), id: conn_id });
                    me = Some((false, uuid.clone(), uuid.clone()));
                    let _ = tx.send(json!({"event": "deviceDidConnect", "device": DEVICE_ID, "deviceInfo": {"name": "K1 Pro", "type": 0, "size": {"columns": 3, "rows": 2}}}).to_string());
                    if let Some(q) = self.pending.lock().unwrap().remove(&uuid) {
                        for m in q {
                            let _ = tx.send(m);
                        }
                    }
                    self.announce_running_apps(&uuid);
                    self.app.log(&format!("plugin registered: {uuid}"));
                }
                "registerPropertyInspector" => {
                    let ctx = s(&v, "uuid");
                    let plugin = self
                        .app
                        .settings_of(&ctx)
                        .and_then(|pr| self.find_action(&pr.uuid))
                        .map(|(p, _)| p.uuid.clone())
                        .unwrap_or_default();
                    self.pis.lock().unwrap().insert(ctx.clone(), Conn { tx: tx.clone(), plugin: plugin.clone(), id: conn_id });
                    me = Some((true, ctx.clone(), plugin.clone()));
                    if let Some(pr) = self.app.settings_of(&ctx) {
                        self.send_plugin(&plugin, json!({"event": "propertyInspectorDidAppear", "action": pr.uuid, "context": ctx, "device": DEVICE_ID}));
                    }
                }
                _ => {
                    if let Some((is_pi, id, plugin)) = me.clone() {
                        self.handle(&v, &event, is_pi, &id, &plugin, &tx);
                    }
                }
            }
        }
        if let Some((is_pi, id, plugin)) = me {
            if is_pi {
                let mut pis = self.pis.lock().unwrap();
                if pis.get(&id).map(|c| c.id == conn_id).unwrap_or(false) {
                    pis.remove(&id);
                }
                drop(pis);
                if let Some(pr) = self.app.settings_of(&id) {
                    self.send_plugin(&plugin, json!({"event": "propertyInspectorDidDisappear", "action": pr.uuid, "context": id, "device": DEVICE_ID}));
                }
            } else {
                let mut conns = self.conns.lock().unwrap();
                // A connection LiteDock already stopped or replaced says nothing about the running one.
                let current = conns.get(&id).map(|c| c.id == conn_id).unwrap_or(false);
                if current {
                    conns.remove(&id);
                }
                drop(conns);
                if current {
                    self.started.lock().unwrap().remove(&id);
                    self.app.log(&format!("plugin disconnected: {id}"));
                    self.check_exit(&id);
                }
            }
        }
    }

    fn settings_msg(&self, context: &str) -> Option<Value> {
        let pr = self.app.settings_of(context)?;
        let inst = self.visible.lock().unwrap().get(context).cloned();
        let coords = inst.as_ref().map(|i| i.coords).unwrap_or((0, 0));
        Some(json!({
            "event": "didReceiveSettings", "action": pr.uuid, "context": context, "device": DEVICE_ID,
            "payload": {"settings": pr.settings, "coordinates": {"column": coords.0, "row": coords.1}, "state": pr.state, "isInMultiAction": false}
        }))
    }

    fn handle(self: &Arc<Self>, v: &Value, event: &str, from_pi: bool, me: &str, plugin: &str, tx: &Sender<String>) {
        let context = match s(v, "context") {
            c if c.is_empty() => me.to_string(),
            c => c,
        };
        let payload = v.get("payload").cloned().unwrap_or(Value::Null);
        match event {
            "setImage" => {
                let img = payload.get("image").and_then(|x| x.as_str()).filter(|x| !x.is_empty()).and_then(decode_image);
                let mut ov = self.overlays.lock().unwrap();
                let e = ov.entry(context.clone()).or_default();
                e.image = img.map(Arc::new);
                e.version = self.bump();
                drop(ov);
                self.app.refresh();
            }
            "setTitle" => {
                let t = payload.get("title").and_then(|x| x.as_str()).map(String::from).filter(|t| !t.is_empty());
                let mut ov = self.overlays.lock().unwrap();
                let e = ov.entry(context.clone()).or_default();
                if e.title != t {
                    e.title = t;
                    e.version = self.bump();
                    drop(ov);
                    self.app.refresh();
                }
            }
            "setState" => {
                let st = payload.get("state").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                self.app.update_action(&context, &|pr| pr.state = st);
                if let Some(pr) = self.app.settings_of(&context) {
                    if let Some((_, a)) = self.find_action(&pr.uuid) {
                        self.set_state_image(&context, &a, st);
                    }
                }
                self.app.refresh();
            }
            "setSettings" => {
                let new = if payload.is_object() { payload.clone() } else { json!({}) };
                self.app.update_action(&context, &|pr| pr.settings = new.clone());
                if let Some(m) = self.settings_msg(&context) {
                    if from_pi {
                        self.send_plugin(plugin, m);
                    } else {
                        self.send_pi(&context, m);
                    }
                }
            }
            "getSettings" => {
                if let Some(m) = self.settings_msg(&context) {
                    let _ = tx.send(m.to_string());
                }
            }
            "setGlobalSettings" => {
                {
                    let mut g = self.global.lock().unwrap();
                    g[plugin] = payload.clone();
                    if let Ok(b) = serde_json::to_vec_pretty(&*g) {
                        let _ = litedock_core::model::write_atomic(&self.global_path, &b);
                    }
                }
                let m = json!({"event": "didReceiveGlobalSettings", "payload": {"settings": payload}});
                if from_pi {
                    self.send_plugin(plugin, m);
                } else {
                    for c in self.pis.lock().unwrap().values().filter(|c| c.plugin == plugin) {
                        let _ = c.tx.send(m.to_string());
                    }
                }
            }
            "getGlobalSettings" => {
                let g = self.global.lock().unwrap().get(plugin).cloned().unwrap_or_else(|| json!({}));
                let _ = tx.send(json!({"event": "didReceiveGlobalSettings", "payload": {"settings": g}}).to_string());
            }
            "openUrl" => {
                if let Some(u) = payload.get("url").and_then(|x| x.as_str()) {
                    self.app.open_url(u);
                }
            }
            "logMessage" => {
                if let Some(m) = payload.get("message").and_then(|x| x.as_str()) {
                    self.app.log(&format!("[{plugin}] {m}"));
                }
            }
            "showAlert" | "showOk" => self.flash(&context, event == "showOk"),
            "sendToPropertyInspector" => {
                let action = s(v, "action");
                self.send_pi(&context, json!({"event": "sendToPropertyInspector", "action": action, "context": context, "payload": payload}));
            }
            "sendToPlugin" => {
                let action = s(v, "action");
                self.send_plugin(plugin, json!({"event": "sendToPlugin", "action": action, "context": context, "payload": payload}));
            }
            _ => {} // switchToProfile, setFeedback, ... not applicable to the K1 Pro
        }
    }

    fn flash(self: &Arc<Self>, context: &str, ok: bool) {
        let mut img = image::RgbaImage::from_pixel(72, 72, image::Rgba([0, 0, 0, 255]));
        let col = if ok { image::Rgba([61, 220, 151, 255]) } else { image::Rgba([255, 92, 122, 255]) };
        for y in 0..72u32 {
            for x in 0..72u32 {
                let (dx, dy) = (x as i32 - 36, y as i32 - 36);
                let d = dx * dx + dy * dy;
                if (26 * 26..=31 * 31).contains(&d) {
                    img.put_pixel(x, y, col);
                }
                let on = if ok {
                    (x as i32 - 22 - (y as i32 - 38)).abs() <= 2 && (24..=33).contains(&x) || ((x as i32 - 33) + (y as i32 - 47)).abs() <= 2 && (31..=52).contains(&x)
                } else {
                    ((dx - dy).abs() <= 2 || (dx + dy).abs() <= 2) && dx.abs() <= 13
                };
                if on {
                    img.put_pixel(x, y, col);
                }
            }
        }
        let prev = {
            let mut ov = self.overlays.lock().unwrap();
            let e = ov.entry(context.to_string()).or_default();
            let prev = e.image.clone();
            e.image = Some(Arc::new(img));
            e.version = self.bump();
            prev
        };
        self.app.refresh();
        let ctx = context.to_string();
        let ver = self.version.load(Ordering::Relaxed);
        let host = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1200));
            let mut ov = host.overlays.lock().unwrap();
            if let Some(e) = ov.get_mut(&ctx) {
                if e.version == ver {
                    e.image = prev;
                    e.version = host.bump();
                }
            }
            drop(ov);
            host.app.refresh();
        });
    }

    // ------------------------------------------------------------ apps to monitor

    fn announce_running_apps(&self, plugin_uuid: &str) {
        let Some(p) = self.plugin(plugin_uuid) else { return };
        let running = self.running_apps.lock().unwrap();
        for app in &p.monitor {
            if running.contains(&app.to_lowercase()) {
                self.send_plugin(plugin_uuid, json!({"event": "applicationDidLaunch", "payload": {"application": app}}));
            }
        }
    }

    /// Poll running processes (only while a started plugin asks for it).
    pub fn monitor_tick(&self) {
        let wanted: Vec<(String, Vec<String>)> = {
            let started = self.started.lock().unwrap();
            self.list().iter().filter(|p| started.contains(&p.uuid) && !p.monitor.is_empty()).map(|p| (p.uuid.clone(), p.monitor.clone())).collect()
        };
        if wanted.is_empty() {
            return;
        }
        let now = crate::os::running_processes();
        let mut prev = self.running_apps.lock().unwrap();
        for (plugin, apps) in &wanted {
            for app in apps {
                let key = app.to_lowercase();
                let was = prev.contains(&key);
                let is = now.contains(&key);
                if is && !was {
                    self.send_plugin(plugin, json!({"event": "applicationDidLaunch", "payload": {"application": app}}));
                } else if was && !is {
                    self.send_plugin(plugin, json!({"event": "applicationDidTerminate", "payload": {"application": app}}));
                }
            }
        }
        *prev = now;
    }

    /// Everything the editor needs to show a plugin action's settings page.
    pub fn inspector_url(&self, context: &str) -> Option<String> {
        let pr = self.app.settings_of(context)?;
        let (p, a) = self.find_action(&pr.uuid)?;
        let pi = a.property_inspector.clone()?;
        self.wake(&p);
        let coords = self.visible.lock().unwrap().get(context).map(|i| i.coords).unwrap_or((0, 0));
        let action_info = json!({
            "action": pr.uuid, "context": context, "device": DEVICE_ID,
            "payload": {"settings": pr.settings, "coordinates": {"column": coords.0, "row": coords.1}, "state": pr.state}
        });
        Some(format!(
            "{}?ldport={}&lduuid={}&ldevent=registerPropertyInspector&ldinfo={}&ldaction={}",
            file_url(&p.uuid, &pi),
            self.port,
            url_escape(context),
            url_escape(&info_json(&p)),
            url_escape(&action_info.to_string())
        ))
    }
}

use std::process::Command;

type Tail = Arc<Mutex<std::collections::VecDeque<String>>>;

/// Keep reading a plugin's stderr (so it never blocks on a full pipe), remembering the last lines.
fn read_tail(err: std::process::ChildStderr, uuid: &str) -> Tail {
    const LINES: usize = 40;
    let tail: Tail = Arc::new(Mutex::new(std::collections::VecDeque::with_capacity(LINES)));
    let t = tail.clone();
    let _ = std::thread::Builder::new().name(format!("stderr-{uuid}")).spawn(move || {
        use std::io::BufRead;
        let mut r = std::io::BufReader::new(err);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match r.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let line: String = String::from_utf8_lossy(&buf).trim_end().chars().take(400).collect();
                    if line.is_empty() {
                        continue;
                    }
                    let mut q = t.lock().unwrap();
                    if q.len() == LINES {
                        q.pop_front();
                    }
                    q.push_back(line);
                }
            }
        }
    });
    tail
}

fn spawn(cmd: &mut Command) -> Result<Option<Child>, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
    cmd.spawn().map(Some).map_err(|e| e.to_string())
}

/// Script injected into plugin HTML pages: calls the SDK entry point with our parameters.
pub const CONNECT_SCRIPT: &str = r#"<style>:root{color-scheme:dark}</style><script>(function(){var q=new URLSearchParams(location.search);if(!q.get('ldport'))return;var done=false;function go(){if(done)return;var f=window.connectElgatoStreamDeckSocket||window.connectSDSocket||window.connectSocket;if(!f)return;done=true;try{f(q.get('ldport'),q.get('lduuid'),q.get('ldevent'),q.get('ldinfo'),q.get('ldaction')||undefined);}catch(e){console.error(e);}}window.addEventListener('load',function(){go();setTimeout(go,300);setTimeout(go,1500);});})();</script>"#;

/// Serve a file from a plugin folder for the `plugin://` protocol, injecting [`CONNECT_SCRIPT`] into HTML.
pub fn serve_file(path: &Path) -> (Vec<u8>, &'static str) {
    let data = std::fs::read(path).unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mime = match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" | "cjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "wasm" => "application/wasm",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    };
    if mime.starts_with("text/html") {
        let html = String::from_utf8_lossy(strip_bom(&data)).into_owned();
        let out = if let Some(i) = html.to_ascii_lowercase().find("<head>") {
            format!("{}{CONNECT_SCRIPT}{}", &html[..i + 6], &html[i + 6..])
        } else {
            format!("{CONNECT_SCRIPT}{html}")
        };
        return (out.into_bytes(), mime);
    }
    (data, mime)
}

/// Install a `.streamDeckPlugin` / `.sdPlugin` zip, or copy an `*.sdPlugin` folder, into `dest`.
pub fn install(src: &Path, dest: &Path) -> Result<String, String> {
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    if src.is_dir() {
        let name = src.file_name().ok_or("bad folder")?.to_string_lossy().to_string();
        if !name.to_ascii_lowercase().ends_with(".sdplugin") || !src.join("manifest.json").is_file() {
            return Err("That folder is not a plugin (*.sdPlugin with manifest.json).".into());
        }
        copy_dir(src, &dest.join(&name)).map_err(|e| e.to_string())?;
        return Ok(name);
    }
    let f = std::fs::File::open(src).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|_| "That file is not a plugin package.".to_string())?;
    // Normal packages hold one `<uuid>.sdPlugin/` folder. Some store files instead keep
    // manifest.json at the top (or inside one plain folder): wrap those in a folder.
    let names: Vec<String> = z.file_names().map(|n| n.replace('\\', "/")).filter(|n| !n.starts_with("__MACOSX")).collect();
    let has_root = names.iter().any(|n| n.split('/').next().is_some_and(|f| f.to_ascii_lowercase().ends_with(".sdplugin") && n.contains('/')));
    let mut strip = String::new();
    let mut wrap: Option<String> = None;
    if !has_root {
        let manifest = names
            .iter()
            .filter(|n| n.ends_with("manifest.json") && n.matches('/').count() <= 1)
            .min_by_key(|n| n.len())
            .cloned()
            .ok_or("No plugin (manifest.json) inside that package.")?;
        strip = manifest.trim_end_matches("manifest.json").to_string();
        let mut text = String::new();
        std::io::Read::read_to_string(&mut z.by_name(&manifest).map_err(|e| e.to_string())?, &mut text).map_err(|e| e.to_string())?;
        let m: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "The plugin's manifest.json is broken.")?;
        let uuid = m["UUID"]
            .as_str()
            .map(str::to_string)
            .or_else(|| m["Actions"][0]["UUID"].as_str().map(|u| u.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or(u.to_string())))
            .ok_or("The plugin's manifest.json has no UUID.")?;
        let clean: String = uuid.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')).collect();
        if clean.is_empty() {
            return Err("The plugin's manifest.json has no UUID.".into());
        }
        wrap = Some(format!("{clean}.sdPlugin"));
    }
    let mut root: Option<String> = wrap.clone();
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = e.enclosed_name() else { continue };
        let mut rel_s = rel.to_string_lossy().replace('\\', "/");
        if rel_s.starts_with("__MACOSX") {
            continue;
        }
        if let Some(w) = &wrap {
            let Some(rest) = rel_s.strip_prefix(strip.as_str()) else { continue };
            if rest.is_empty() {
                continue;
            }
            rel_s = format!("{w}/{rest}");
        }
        let rel = PathBuf::from(&rel_s);
        let first = rel_s.split('/').next().unwrap_or("").to_string();
        if first.to_ascii_lowercase().ends_with(".sdplugin") && root.is_none() {
            root = Some(first);
        }
        let out = dest.join(&rel);
        if e.is_dir() {
            let _ = std::fs::create_dir_all(&out);
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut e, &mut buf).map_err(|e| e.to_string())?;
        let mut f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        f.write_all(&buf).map_err(|e| e.to_string())?;
    }
    root.ok_or_else(|| "No .sdPlugin folder inside that package.".to_string())
}

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)?.flatten() {
        let p = e.path();
        let t = dst.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &t)?;
        } else {
            std::fs::copy(&p, &t)?;
        }
    }
    Ok(())
}

/// Download Node.js (official zip, checksum-verified) and keep only node.exe.
pub fn download_node(runtime_dir: &Path) -> Result<PathBuf, String> {
    const VER: &str = "v20.18.1";
    let name = format!("node-{VER}-win-x64.zip");
    let base = format!("https://nodejs.org/dist/{VER}");
    use sha2::Digest as _;
    use std::io::Read as _;
    let agent = ureq::AgentBuilder::new().timeout_read(Duration::from_secs(120)).build();
    let get = |url: &str| -> Result<Vec<u8>, String> {
        let r = agent.get(url).call().map_err(|e| format!("Download failed: {e}"))?;
        let mut b = Vec::new();
        r.into_reader().take(200 * 1024 * 1024).read_to_end(&mut b).map_err(|e| e.to_string())?;
        Ok(b)
    };
    let sums = String::from_utf8_lossy(&get(&format!("{base}/SHASUMS256.txt"))?).to_string();
    let expected = sums.lines().find(|l| l.ends_with(&name)).and_then(|l| l.split_whitespace().next()).ok_or("Checksum not found")?.to_lowercase();
    let zip_bytes = get(&format!("{base}/{name}"))?;
    let actual: String = sha2::Sha256::digest(&zip_bytes).iter().map(|b| format!("{b:02x}")).collect();
    if actual != expected {
        return Err("Node.js download failed the checksum test.".into());
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        if f.name().ends_with("/node.exe") {
            let mut b = Vec::new();
            f.read_to_end(&mut b).map_err(|e| e.to_string())?;
            std::fs::create_dir_all(runtime_dir).map_err(|e| e.to_string())?;
            let out = runtime_dir.join("node.exe");
            std::fs::write(&out, b).map_err(|e| e.to_string())?;
            return Ok(out);
        }
    }
    Err("node.exe not found in the download".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_zip(path: &Path, files: &[(&str, &str)]) {
        let f = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        for (n, body) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(body.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn installs_packages_with_and_without_a_root_folder() {
        let tmp = std::env::temp_dir().join(format!("ld-inst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let dest = tmp.join("plugins");
        // Normal package.
        let a = tmp.join("a.streamDeckPlugin");
        make_zip(&a, &[("com.a.sdPlugin/manifest.json", r#"{"UUID":"com.a"}"#), ("com.a.sdPlugin/bin/x.js", "1")]);
        assert_eq!(install(&a, &dest).unwrap(), "com.a.sdPlugin");
        assert!(dest.join("com.a.sdPlugin/bin/x.js").is_file());
        // manifest.json at the top.
        let b = tmp.join("b.zip");
        make_zip(&b, &[("manifest.json", "\u{feff}{\"UUID\":\"com.b\"}"), ("img/i.png", "p")]);
        assert_eq!(install(&b, &dest).unwrap(), "com.b.sdPlugin");
        assert!(dest.join("com.b.sdPlugin/manifest.json").is_file() && dest.join("com.b.sdPlugin/img/i.png").is_file());
        // One plain folder, UUID only on the actions.
        let c = tmp.join("c.zip");
        make_zip(&c, &[("plugin/manifest.json", r#"{"Actions":[{"UUID":"com.c.act"}]}"#), ("plugin/app.html", "h")]);
        assert_eq!(install(&c, &dest).unwrap(), "com.c.sdPlugin");
        assert!(dest.join("com.c.sdPlugin/app.html").is_file());
        // Not a plugin.
        let d = tmp.join("d.zip");
        make_zip(&d, &[("readme.txt", "x")]);
        assert!(install(&d, &dest).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_streamdock_style_manifest() {
        let dir = std::env::temp_dir().join(format!("ld-plug-{}", litedock_core::model::new_id())).join("com.test.word.sdPlugin");
        std::fs::create_dir_all(dir.join("images")).unwrap();
        image::RgbaImage::new(4, 4).save(dir.join("images/save.png")).unwrap();
        std::fs::write(
            dir.join("manifest.json"),
            "\u{feff}{\"Name\":\"中文\",\"Category\":\"Word\",\"Version\":\"1\",\"Actions\":[{\"UUID\":\"com.test.save\",\"Name\":\"保存\",\"Icon\":\"images/save\",\"States\":[{\"Image\":\"images/save\"}],\"Settings\":{\"KeyCtrl\":true,\"VKeyCode\":83}},{\"UUID\":\"com.test.vol\",\"Name\":\"v\",\"Controllers\":[\"Knob\"]}]}",
        )
        .unwrap();
        std::fs::write(dir.join("en.json"), "{\"Name\":\"Word plugin\",\"com.test.save\":{\"Name\":\"Save\"}}").unwrap();
        let p = load_plugin(&dir, "streamdock").unwrap();
        assert_eq!(p.uuid, "com.test.word");
        assert_eq!(p.name, "Word plugin");
        assert!(matches!(p.kind, Kind::Hotkeys));
        assert_eq!(p.actions[0].name, "Save");
        assert!(p.actions[0].icon.as_ref().unwrap().ends_with("save.png"));
        assert_eq!(hotkey_from_settings(&p.actions[0].default_settings), Some(Combo { ctrl: true, vk: 83, ..Default::default() }));
        assert!(p.actions[1].is_dial() && !p.actions[1].is_key());
        assert!(file_url("com.test.word", "images/a b.png").ends_with("/com.test.word/images/a%20b.png"));
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn decodes_plugin_images() {
        let svg = "data:image/svg+xml;charset=utf8,%3Csvg xmlns='http://www.w3.org/2000/svg' width='72' height='72'%3E%3Crect width='72' height='72' fill='red'/%3E%3C/svg%3E";
        let img = decode_image(svg).unwrap();
        assert_eq!(img.get_pixel(10, 10).0, [255, 0, 0, 255]);
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 255, 0, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
        assert_eq!(decode_image(&url).unwrap().get_pixel(1, 1).0, [0, 255, 0, 255]);
    }

    struct Mock {
        settings: Mutex<HashMap<String, PluginRef>>,
        refreshes: AtomicU64,
        logs: Mutex<Vec<String>>,
    }
    impl HostApp for Mock {
        fn refresh(&self) {
            self.refreshes.fetch_add(1, Ordering::Relaxed);
        }
        fn update_action(&self, c: &str, f: &dyn Fn(&mut PluginRef)) {
            if let Some(p) = self.settings.lock().unwrap().get_mut(c) {
                f(p)
            }
        }
        fn settings_of(&self, c: &str) -> Option<PluginRef> {
            self.settings.lock().unwrap().get(c).cloned()
        }
        fn open_url(&self, _: &str) {}
        fn start_html(&self, _: &Plugin, _: String) {}
        fn stop_html(&self, _: &str) {}
        fn log(&self, m: &str) {
            eprintln!("{m}");
            self.logs.lock().unwrap().push(m.to_string());
        }
    }

    /// Runs a real Node.js plugin over the WebSocket protocol (skipped if node isn't installed).
    #[test]
    fn node_plugin_round_trip() {
        if std::process::Command::new("node").arg("--version").output().is_err() {
            return;
        }
        let root = std::env::temp_dir().join(format!("ld-node-{}", litedock_core::model::new_id()));
        let dir = root.join("t.echo.sdPlugin");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("manifest.json"), r#"{"Name":"Echo","CodePath":"plugin.js","Actions":[{"UUID":"t.echo.act","Name":"Act","States":[{},{}]}]}"#).unwrap();
        std::fs::write(
            dir.join("plugin.js"),
            r#"const a=process.argv,g=k=>a[a.indexOf(k)+1];
const ws=new WebSocket('ws://127.0.0.1:'+g('-port'));
ws.onopen=()=>ws.send(JSON.stringify({event:g('-registerEvent'),uuid:g('-pluginUUID')}));
ws.onmessage=m=>{const d=JSON.parse(m.data);
 if(d.event==='willAppear')ws.send(JSON.stringify({event:'setTitle',context:d.context,payload:{title:'hi '+d.payload.coordinates.column}}));
 if(d.event==='keyDown'){ws.send(JSON.stringify({event:'setSettings',context:d.context,payload:{n:(d.payload.settings.n||0)+1}}));
  ws.send(JSON.stringify({event:'setImage',context:d.context,payload:{image:"data:image/svg+xml;charset=utf8,<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'><rect width='10' height='10' fill='blue'/></svg>"}}));}
 if(d.event==='dialRotate')ws.send(JSON.stringify({event:'setTitle',context:d.context,payload:{title:'t'+d.payload.ticks}}));
};"#,
        )
        .unwrap();
        let pr = PluginRef { uuid: "t.echo.act".into(), settings: json!({}), ..Default::default() };
        let mock = Arc::new(Mock { settings: Mutex::new(HashMap::from([("p:k1".to_string(), pr.clone())])), refreshes: AtomicU64::new(0), logs: Mutex::new(vec![]) });
        let host = Host::new(mock.clone(), vec![(root.clone(), "litedock")], &root);
        assert_eq!(host.list().len(), 1);
        host.set_visible(vec![Instance { context: "p:k1".into(), action: pr.clone(), coords: (1, 0), controller: "Keypad" }]);
        // up to 20 s: a fresh Windows runner can take several seconds to start Node the first time
        let wait = |f: &dyn Fn() -> bool| {
            for _ in 0..400 {
                if f() {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            false
        };
        assert!(wait(&|| host.overlays.lock().unwrap().get("p:k1").and_then(|o| o.title.clone()) == Some("hi 1".into())), "willAppear -> setTitle");
        let ev = litedock_core::engine::PluginEvent {
            context: "p:k1".into(),
            action: pr.clone(),
            coords: (1, 0),
            controller: "Keypad",
            kind: litedock_core::engine::PluginEventKind::KeyDown,
        };
        assert!(host.input(&ev));
        assert!(wait(&|| mock.settings_of("p:k1").map(|p| p.settings["n"] == 1).unwrap_or(false)), "keyDown -> setSettings");
        assert!(wait(&|| host.overlays.lock().unwrap().get("p:k1").and_then(|o| o.image.clone()).map(|i| i.get_pixel(50, 50).0 == [0, 0, 255, 255]).unwrap_or(false)), "setImage (svg)");
        // key up flips a two-state action
        host.input(&litedock_core::engine::PluginEvent { kind: litedock_core::engine::PluginEventKind::KeyUp, ..ev.clone() });
        assert_eq!(mock.settings_of("p:k1").unwrap().state, 1);
        host.input(&litedock_core::engine::PluginEvent { kind: litedock_core::engine::PluginEventKind::DialRotate(-2), ..ev });
        assert!(wait(&|| host.overlays.lock().unwrap().get("p:k1").and_then(|o| o.title.clone()) == Some("t-2".into())), "dialRotate ticks");
        assert!(mock.refreshes.load(Ordering::Relaxed) > 0);
        host.stop_all();
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A plugin that dies on its own is reported with its exit code and last stderr lines.
    #[test]
    fn reports_plugin_that_stops() {
        if std::process::Command::new("node").arg("--version").output().is_err() {
            return;
        }
        let root = std::env::temp_dir().join(format!("ld-crash-{}", litedock_core::model::new_id()));
        let dir = root.join("t.crash.sdPlugin");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("manifest.json"), r#"{"Name":"Crashy","CodePath":"plugin.js","Actions":[{"UUID":"t.crash.act","Name":"Act","States":[{}]}]}"#).unwrap();
        std::fs::write(
            dir.join("plugin.js"),
            r#"const a=process.argv,g=k=>a[a.indexOf(k)+1];
const ws=new WebSocket('ws://127.0.0.1:'+g('-port'));
ws.onopen=()=>ws.send(JSON.stringify({event:g('-registerEvent'),uuid:g('-pluginUUID')}));
ws.onmessage=m=>{if(JSON.parse(m.data).event==='willAppear'){console.error('TypeError: token is undefined');process.exit(3);}};"#,
        )
        .unwrap();
        let pr = PluginRef { uuid: "t.crash.act".into(), settings: json!({}), ..Default::default() };
        let mock = Arc::new(Mock { settings: Mutex::new(HashMap::from([("p:k1".to_string(), pr.clone())])), refreshes: AtomicU64::new(0), logs: Mutex::new(vec![]) });
        let host = Host::new(mock.clone(), vec![(root.clone(), "litedock")], &root);
        host.set_visible(vec![Instance { context: "p:k1".into(), action: pr, coords: (0, 0), controller: "Keypad" }]);
        let mut found = None;
        for _ in 0..400 {
            found = mock.logs.lock().unwrap().iter().find(|l| l.contains("stopped unexpectedly")).cloned();
            if found.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let msg = found.expect("crash reported");
        assert!(msg.starts_with("Crashy (t.crash) stopped unexpectedly (exit code 3)"), "{msg}");
        assert!(msg.contains("TypeError: token is undefined"), "{msg}");
        host.stop_all();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn injects_connect_script() {
        let dir = std::env::temp_dir().join(format!("ld-html-{}", litedock_core::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pi.html"), "<html><head><title>x</title></head><body></body></html>").unwrap();
        let (b, mime) = serve_file(&dir.join("pi.html"));
        let s = String::from_utf8(b).unwrap();
        assert!(mime.starts_with("text/html"));
        assert!(s.starts_with("<html><head><style>") && s.contains("connectElgatoStreamDeckSocket"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
