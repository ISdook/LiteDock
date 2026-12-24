//! Import from the Mirabox Stream Dock app (live folder or exported archive) and
//! LiteDock's own backup format.

use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::model::*;
use crate::render::import_image;

#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub scenes: usize,
    pub pages: usize,
    pub buttons: usize,
    /// Plugin actions found (they work when that plugin is installed).
    pub plugin_actions: Vec<String>,
    pub warnings: Vec<String>,
}

/// `%APPDATA%\HotSpot\StreamDock`
pub fn default_streamdock_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("HotSpot").join("StreamDock"))
}

fn read_json(p: &Path) -> Option<Value> {
    let bytes = std::fs::read(p).ok()?;
    // Stream Dock sometimes writes a UTF-8 BOM.
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&bytes);
    serde_json::from_slice(bytes).ok()
}

fn stem(name: &str) -> String {
    name.trim_end_matches(".sdProfile").to_string()
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}

fn combo_of(h: &Value) -> Option<Combo> {
    let b = |k: &str| h.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
    let vk = h.get("VKeyCode").and_then(|x| x.as_i64()).unwrap_or(-1);
    let c = Combo {
        ctrl: b("KeyCtrl") || b("RKeyCtrl"),
        shift: b("KeyShift") || b("RKeyShift"),
        alt: b("KeyOption") || b("RKeyOption"),
        win: b("KeyCmd") || b("RKeyCmd"),
        vk: if (1..=0xFE).contains(&vk) { vk as u16 } else { 0 },
    };
    (!c.is_empty()).then_some(c)
}

enum Conv {
    Key(Action),
    Knob(Action, Action, Action),
    Dial(PluginRef),
}

/// The actions inside a Stream Dock "Multi Action", in order.
fn multi_steps(whole: &Value, report: &mut ImportReport) -> Action {
    fn walk<'a>(v: &'a Value, top: bool, out: &mut Vec<&'a Value>) {
        match v {
            Value::Object(o) => {
                if !top && o.get("UUID").and_then(|u| u.as_str()).is_some() {
                    out.push(v);
                    return;
                }
                let mut keys: Vec<&String> = o.keys().filter(|k| !(top && (*k == "UUID" || *k == "States"))).collect();
                // Steps kept as {"0": …, "1": …, "10": …}: numeric order, not text order.
                keys.sort_by_key(|k| (k.parse::<u64>().unwrap_or(u64::MAX), (*k).clone()));
                for k in keys {
                    walk(&o[k.as_str()], false, out);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, false, out)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    walk(whole, true, &mut found);
    let settings = whole.get("Settings").cloned().unwrap_or(Value::Null);
    let delay_ms = ["delay", "Delay", "interval", "Interval"]
        .iter()
        .find_map(|k| settings.get(*k).and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))))
        .unwrap_or(100)
        .min(60_000) as u32;
    let mut steps = Vec::new();
    for a in found {
        let sub = a.get("Settings").cloned().unwrap_or(Value::Null);
        let hint = state_hint(a);
        match convert(s(a, "UUID"), s(a, "Name"), &sub, false, false, 0, report, &hint, a) {
            Conv::Key(Action::Plugin(p)) => {
                report.warnings.push(format!("A Multi Action step uses the plugin action “{}”; LiteDock skips plugin steps inside Multi Actions.", if p.name.is_empty() { &p.uuid } else { &p.name }));
            }
            Conv::Key(Action::None) => {}
            Conv::Key(x) => steps.push(x),
            Conv::Knob(_, _, x) if x != Action::None => steps.push(x),
            _ => {}
        }
    }
    if steps.is_empty() {
        report.warnings.push("A Multi Action had no steps LiteDock could read — open that key and add its steps.".into());
    }
    Action::Multi { steps, delay_ms }
}

/// Text that may tell what a Stream Dock key does: its title and picture name.
fn state_hint(a: &Value) -> String {
    let states = a.get("States").and_then(|x| x.as_array());
    let mut t = String::new();
    for st in states.into_iter().flatten() {
        for k in ["Title", "Image"] {
            let v = s(st, k);
            let v = v.rsplit(['/', '\\']).next().unwrap_or(v);
            t.push_str(v);
            t.push(' ');
        }
    }
    t
}

#[allow(clippy::too_many_arguments)]
fn convert(uuid: &str, name: &str, settings: &Value, on_knob: bool, dial: bool, state: u32, report: &mut ImportReport, hint: &str, whole: &Value) -> Conv {
    let short = uuid.strip_prefix("com.hotspot.streamdock.").unwrap_or(uuid);
    let key_or_press = |a: Action| if on_knob { Conv::Knob(Action::None, Action::None, a) } else { Conv::Key(a) };
    if let Some(n) = crate::builtin::native(uuid, settings, hint) {
        if n.guess {
            report.warnings.push(format!(
                "A “{}” key was set to {} — Stream Dock doesn't say which media key it was, so check it in the editor.",
                if name.is_empty() { "Multimedia" } else { name },
                match &n.key {
                    Action::Media { key, .. } => format!("{key:?}"),
                    _ => "a media key".into(),
                }
            ));
        }
        return if on_knob { Conv::Knob(n.knob.0, n.knob.1, n.knob.2) } else { Conv::Key(n.key) };
    }
    if crate::builtin::is_multi_action(uuid) {
        return key_or_press(multi_steps(whole, report));
    }
    match short {
        "system.hotkey" | "system.super.hotkey" => {
            let list: Vec<Option<Combo>> = settings
                .get("Hotkeys")
                .and_then(|x| x.as_array())
                .map(|a| a.iter().map(combo_of).collect())
                .unwrap_or_default();
            if on_knob {
                let at = |i: usize| match list.get(i).copied().flatten() {
                    Some(c) => Action::Hotkey { combos: vec![c] },
                    None => Action::None,
                };
                Conv::Knob(at(0), at(1), at(2))
            } else {
                let combos: Vec<Combo> = list.into_iter().flatten().collect();
                Conv::Key(if combos.is_empty() { Action::None } else { Action::Hotkey { combos } })
            }
        }
        "system.open" => key_or_press(Action::Open { path: s(settings, "path").to_string(), args: String::new() }),
        "system.website" => key_or_press(Action::Website { url: s(settings, "path").to_string() }),
        "system.volume" => {
            if on_knob {
                Conv::Knob(
                    Action::media(MediaKey::VolumeDown),
                    Action::media(MediaKey::VolumeUp),
                    Action::media(MediaKey::Mute),
                )
            } else {
                Conv::Key(Action::media(MediaKey::Mute))
            }
        }
        "profile.rotate" => {
            if on_knob {
                Conv::Knob(Action::PrevScene, Action::NextScene, Action::None)
            } else {
                let target = s(settings, "ProfileUUID");
                Conv::Key(match target {
                    "" => Action::NextScene,
                    "PreviousScene" => Action::PrevScene,
                    "NextScene" => Action::NextScene,
                    id => Action::GoToScene { scene_id: stem(id) },
                })
            }
        }
        "page.change" => {
            if on_knob {
                Conv::Knob(Action::PrevPage, Action::NextPage, Action::None)
            } else {
                Conv::Key(Action::NextPage)
            }
        }
        _ => {
            let text = ["text", "Text", "content"].iter().find_map(|k| settings.get(*k).and_then(|v| v.as_str()));
            if short.contains("text") {
                if let Some(t) = text {
                    return key_or_press(Action::Text { text: t.to_string() });
                }
            }
            let label = if name.is_empty() { uuid.to_string() } else { format!("{name} ({uuid})") };
            if crate::builtin::is_unsupported_device_key(uuid) {
                // A Stream Dock built-in K1 Pro key LiteDock doesn't know: no plugin or store has it.
                let w = format!("⚠ “{}” is a Stream Dock built-in K1 Pro key LiteDock doesn't support; it's kept on its key, marked ⚠, and does nothing.", if name.is_empty() { short } else { name });
                if !report.warnings.contains(&w) {
                    report.warnings.push(w);
                }
            } else if !report.plugin_actions.contains(&label) {
                report.plugin_actions.push(label);
            }
            let settings = if settings.is_object() { settings.clone() } else { Value::Object(Default::default()) };
            let p = PluginRef { uuid: uuid.to_string(), name: name.to_string(), settings, state };
            if on_knob && dial {
                Conv::Dial(p)
            } else {
                key_or_press(Action::Plugin(p))
            }
        }
    }
}

/// Key index for a Stream Dock "col,row" position, or knob index.
fn slot_of(pos: &str) -> Option<(bool, usize)> {
    let (c, r) = pos.split_once(',')?;
    let (c, r): (usize, usize) = (c.trim().parse().ok()?, r.trim().parse().ok()?);
    match (c, r) {
        (0..=2, 0..=1) => Some((false, r * 3 + c)),
        (3, 0) => Some((true, 0)),
        (3, 1) => Some((true, 1)),
        (4, 1) => Some((true, 2)),
        _ => None,
    }
}

fn resolve_image(img: &str, page_dir: &Path, scene_dir: &Path) -> Option<PathBuf> {
    if img.is_empty() {
        return None;
    }
    let p = Path::new(img);
    if p.is_absolute() || img.contains(":/") || img.contains(":\\") {
        return Some(p.to_path_buf());
    }
    for base in [page_dir.join("Images"), scene_dir.join("Images"), page_dir.to_path_buf()] {
        let c = base.join(img);
        if c.is_file() {
            return Some(c);
        }
    }
    None // built-in Stream Dock resource like "Images/btn_switchProfile"
}

fn convert_page(manifest: &Value, page_id: &str, page_dir: &Path, scene_dir: &Path, images_dir: &Path, report: &mut ImportReport) -> Page {
    let mut page = Page { id: page_id.to_string(), ..Page::default() };
    let Some(actions) = manifest.get("Actions").and_then(|a| a.as_object()) else {
        return page;
    };
    for (pos, a) in actions {
        let Some((is_knob, idx)) = slot_of(pos) else {
            report.warnings.push(format!("Skipped control at position {pos} (not on the K1 Pro)"));
            continue;
        };
        let uuid = s(a, "UUID");
        let name = s(a, "Name");
        let settings = a.get("Settings").cloned().unwrap_or(Value::Null);
        let states = a.get("States").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        let st_i = a.get("State").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        let state = states.get(st_i).or(states.first()).cloned().unwrap_or(Value::Null);
        let dial = s(a, "Controller").eq_ignore_ascii_case("knob") || s(a, "Controller").eq_ignore_ascii_case("encoder");
        let hint = state_hint(a);
        let conv = convert(uuid, name, &settings, is_knob, dial, st_i as u32, report, &hint, a);
        if is_knob {
            let knob = match conv {
                Conv::Knob(left, right, press) => Knob { title: name.to_string(), left, right, press, plugin: None },
                Conv::Key(press) => Knob { title: name.to_string(), press, ..Default::default() },
                Conv::Dial(p) => Knob { title: name.to_string(), plugin: Some(p), ..Default::default() },
            };
            page.knobs[idx] = Some(knob);
        } else {
            let action = match conv {
                Conv::Key(a) => a,
                Conv::Knob(_, _, p) => p,
                Conv::Dial(p) => Action::Plugin(p),
            };
            let mut image = None;
            if let Some(src) = resolve_image(s(&state, "Image"), page_dir, scene_dir) {
                match import_image(&src, images_dir) {
                    Ok(n) => image = Some(n),
                    Err(e) => report.warnings.push(format!("Image not imported: {e}")),
                }
            }
            let show_title = state.get("ShowTitle").and_then(|x| x.as_bool()).unwrap_or(true);
            let title = if show_title { s(&state, "Title").to_string() } else { String::new() };
            let title_color = match s(&state, "TitleColor") {
                "" => "#ffffff".to_string(),
                c => c.to_string(),
            };
            let title_pos = match s(&state, "TitleAlignment") {
                "top" => TitlePos::Top,
                "middle" => TitlePos::Middle,
                _ => TitlePos::Bottom,
            };
            page.keys[idx] = Some(Button { title, title_color, title_pos, image, bg_color: "#000000".into(), action, ..Default::default() });
            report.buttons += 1;
        }
    }
    page
}

/// Scene order as shown in Stream Dock (from config/DataCache.db), if available.
fn scene_order(root: &Path) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    let db = root.join("config").join("DataCache.db");
    if !db.is_file() {
        return out;
    }
    // Copy first: Stream Dock may hold the file open.
    let tmp = std::env::temp_dir().join(format!("litedock-dc-{}.db", new_id()));
    if std::fs::copy(&db, &tmp).is_err() {
        return out;
    }
    if let Ok(conn) = rusqlite::Connection::open_with_flags(&tmp, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) {
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table'")
            .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(0))?.collect())
            .unwrap_or_default();
        for t in tables {
            let q = format!("SELECT Profile FROM \"{}\"", t.replace('"', ""));
            if let Ok(mut st) = conn.prepare(&q) {
                if let Ok(rows) = st.query_map([], |r| r.get::<_, String>(0)) {
                    for (i, p) in rows.flatten().enumerate() {
                        out.entry(stem(&p)).or_insert(i);
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    out
}

fn is_k1(device: &str) -> bool {
    device.to_ascii_lowercase().replace([' ', '_'], "").contains("k1pro")
}

/// Import scenes from a set of top-level `*.sdProfile` folders.
fn import_scene_dirs(dirs: Vec<PathBuf>, order: &HashMap<String, usize>, images_dir: &Path, only_k1: bool) -> Result<(Vec<Scene>, ImportReport), String> {
    let mut report = ImportReport::default();
    let mut found: Vec<(PathBuf, Value)> = dirs
        .into_iter()
        .filter_map(|d| read_json(&d.join("manifest.json")).map(|m| (d, m)))
        .collect();
    if only_k1 {
        let k1: Vec<_> = found.iter().filter(|(_, m)| is_k1(s(m, "DeviceUUID"))).cloned().collect();
        if k1.is_empty() {
            return Err("No K1 Pro scenes were found in that Stream Dock data.".into());
        }
        found = k1;
    }
    found.sort_by_key(|(d, m)| {
        let id = stem(&d.file_name().unwrap_or_default().to_string_lossy());
        (order.get(&id).copied().unwrap_or(usize::MAX), s(m, "Name").to_lowercase())
    });
    let mut scenes = Vec::new();
    for (dir, m) in found {
        let folder = dir.file_name().unwrap_or_default().to_string_lossy().to_string();
        let scene_id = stem(&folder);
        let page_names: Vec<String> = m
            .get("Pages")
            .and_then(|p| p.get("Pages"))
            .and_then(|p| p.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
            .filter(|v: &Vec<String>| !v.is_empty())
            .unwrap_or_else(|| vec![folder.clone()]);
        let mut pages = Vec::new();
        for pn in page_names {
            let (pdir, pm) = if pn == folder {
                (dir.clone(), m.clone())
            } else {
                let pdir = dir.join("profiles").join(if pn.ends_with(".sdProfile") { pn.clone() } else { format!("{pn}.sdProfile") });
                match read_json(&pdir.join("manifest.json")) {
                    Some(pm) => (pdir, pm),
                    None => {
                        report.warnings.push(format!("Page {pn} of scene \"{}\" is missing", s(&m, "Name")));
                        continue;
                    }
                }
            };
            pages.push(convert_page(&pm, &stem(&pn), &pdir, &dir, images_dir, &mut report));
        }
        if pages.is_empty() {
            pages.push(Page::default());
        }
        report.pages += pages.len();
        let name = match s(&m, "Name") {
            "" => format!("Scene {}", scenes.len() + 1),
            n => n.to_string(),
        };
        scenes.push(Scene { id: scene_id, name, pages });
    }
    report.scenes = scenes.len();
    Ok((scenes, report))
}

fn top_level_profiles(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && p.to_string_lossy().ends_with(".sdProfile") && p.join("manifest.json").is_file())
                .collect()
        })
        .unwrap_or_default()
}

/// Import from a Stream Dock data folder (`%APPDATA%\HotSpot\StreamDock`) or its `profiles` folder.
pub fn import_streamdock_dir(root: &Path, images_dir: &Path, only_k1: bool) -> Result<(Vec<Scene>, ImportReport), String> {
    let (data_root, profiles) = if root.join("profiles").is_dir() {
        (root.to_path_buf(), root.join("profiles"))
    } else {
        (root.parent().unwrap_or(root).to_path_buf(), root.to_path_buf())
    };
    let dirs = top_level_profiles(&profiles);
    if dirs.is_empty() {
        return Err(format!("No Stream Dock scenes found in {}", root.display()));
    }
    import_scene_dirs(dirs, &scene_order(&data_root), images_dir, only_k1)
}

fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| format!("Not a zip archive: {e}"))?;
    for i in 0..z.len() {
        let mut entry = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else { continue };
        let out = dest.join(rel);
        if entry.is_dir() {
            let _ = std::fs::create_dir_all(&out);
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        std::fs::write(&out, buf).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Every `*.sdProfile` folder that is not a page inside another scene.
fn find_scene_dirs(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        if p.to_string_lossy().ends_with(".sdProfile") && p.join("manifest.json").is_file() {
            out.push(p); // don't descend: its sub-profiles are pages
        } else {
            find_scene_dirs(&p, out, depth + 1);
        }
    }
}

/// Import a Stream Dock export / backup archive (zip-based `.streamDockProfile`, `.sdProfile` zip, or a zip of the data folder).
pub fn import_streamdock_archive(zip_path: &Path, images_dir: &Path, only_k1: bool) -> Result<(Vec<Scene>, ImportReport), String> {
    let tmp = std::env::temp_dir().join(format!("litedock-import-{}", new_id()));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let result = (|| {
        extract_zip(zip_path, &tmp)?;
        let mut dirs = Vec::new();
        find_scene_dirs(&tmp, &mut dirs, 0);
        if dirs.is_empty() && tmp.join("manifest.json").is_file() {
            // archive *is* one profile: give it a proper folder name
            let fake = tmp.join("imported.sdProfile");
            let _ = std::fs::create_dir_all(&fake);
            for e in std::fs::read_dir(&tmp).map_err(|e| e.to_string())?.flatten() {
                if e.path() != fake {
                    let _ = std::fs::rename(e.path(), fake.join(e.file_name()));
                }
            }
            dirs.push(fake);
        }
        if dirs.is_empty() {
            return Err("No Stream Dock scenes found in that archive.".to_string());
        }
        let order = dirs.iter().find_map(|d| {
            let data_root = d.parent()?.parent()?;
            data_root.join("config").join("DataCache.db").is_file().then(|| scene_order(data_root))
        });
        // If the archive holds no K1 Pro scenes, import everything rather than nothing.
        match import_scene_dirs(dirs.clone(), order.as_ref().unwrap_or(&HashMap::new()), images_dir, only_k1) {
            Err(_) if only_k1 => import_scene_dirs(dirs, &HashMap::new(), images_dir, false),
            r => r,
        }
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

/// LiteDock backup: zip with config.json + images/.
pub fn export_backup(cfg: &Config, images_dir: &Path, out: &Path) -> Result<(), String> {
    // Written next to the target and moved over it at the end, so a failure keeps the older backup.
    let tmp = out.with_extension("zip.part");
    let written = write_backup(cfg, images_dir, &tmp).and_then(|_| std::fs::rename(&tmp, out).map_err(|e| e.to_string()));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

fn write_backup(cfg: &Config, images_dir: &Path, out: &Path) -> Result<(), String> {
    let f = std::fs::File::create(out).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    z.start_file("config.json", opts).map_err(|e| e.to_string())?;
    z.write_all(&serde_json::to_vec_pretty(cfg).unwrap()).map_err(|e| e.to_string())?;
    let used: BTreeSet<String> = cfg
        .scenes
        .iter()
        .flat_map(|s| s.pages.iter())
        .flat_map(|p| p.keys.iter().flatten())
        .filter_map(|b| b.image.clone())
        .collect();
    for name in used {
        if let Ok(bytes) = std::fs::read(images_dir.join(&name)) {
            z.start_file(format!("images/{name}"), opts).map_err(|e| e.to_string())?;
            z.write_all(&bytes).map_err(|e| e.to_string())?;
        }
    }
    z.finish().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn import_backup(zip_path: &Path, images_dir: &Path) -> Result<Config, String> {
    let tmp = std::env::temp_dir().join(format!("litedock-restore-{}", new_id()));
    let result = (|| {
        extract_zip(zip_path, &tmp)?;
        let mut cfg: Config = read_json(&tmp.join("config.json"))
            // Every setting has a default, so any JSON object would load: a backup always lists scenes.
            .filter(|v| v["scenes"].is_array())
            .and_then(|v| serde_json::from_value(v).ok())
            .ok_or("This file is not a LiteDock backup (config.json missing).")?;
        std::fs::create_dir_all(images_dir).map_err(|e| e.to_string())?;
        if let Ok(rd) = std::fs::read_dir(tmp.join("images")) {
            for e in rd.flatten() {
                let _ = std::fs::copy(e.path(), images_dir.join(e.file_name()));
            }
        }
        cfg.normalize();
        Ok(cfg)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, v: &Value) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, serde_json::to_vec(v).unwrap()).unwrap();
    }

    fn hotkey(ctrl: bool, vk: i64) -> Value {
        serde_json::json!({"KeyCmd":false,"KeyCtrl":ctrl,"KeyModifiers":65536,"KeyOption":false,"KeyShift":false,"VKeyCode":vk,"RKeyCtrl":false,"RKeyShift":false,"RKeyOption":false,"RKeyCmd":false})
    }

    /// Mirrors the structure of real Stream Dock 3.10 data (K1 Pro "anime" scene with 2 pages).
    fn fake_streamdock(root: &Path) {
        let scene = root.join("profiles/CCGH.sdProfile");
        std::fs::create_dir_all(scene.join("Images")).unwrap();
        image::RgbaImage::from_pixel(300, 300, image::Rgba([0, 0, 255, 255])).save(scene.join("Images/a.png")).unwrap();
        write(&scene.join("manifest.json"), &serde_json::json!({
            "DeviceUUID": "K1ProUS", "Name": "anime",
            "Pages": {"Current": "CCGH.sdProfile", "Pages": ["CCGH.sdProfile", "P2.sdProfile"]},
            "Actions": {
                "0,0": {"UUID": "com.hotspot.streamdock.system.website", "Name": "Website", "Settings": {"path": "https://anilist.co/"}, "State": 0, "States": [{"Image": "a.png", "Title": "AL", "TitleColor": "#ff0000"}]},
                "1,1": {"UUID": "com.hotspot.streamdock.system.hotkey", "Name": "Hotkey", "Settings": {"Hotkeys": [hotkey(true, 66), hotkey(false, -1), hotkey(false, -1)]}, "State": 0, "States": [{"Image": ""}]},
                "2,0": {"UUID": "com.mirabox.streamdock.weather", "Name": "Weather", "Settings": {}, "States": [{"Image": "Images/actions/x"}]},
                "3,0": {"UUID": "com.hotspot.streamdock.profile.rotate", "Name": "Scene Shift", "Controller": "Knob", "Settings": {"ProfileUUID": ""}, "States": [{"Image": ""}]},
                "3,1": {"UUID": "com.hotspot.streamdock.system.volume", "Name": "SystemVolume", "Controller": "Knob", "Settings": {"actionIdx": 0}, "States": [{"Image": "x.gif"}]},
                "4,1": {"UUID": "com.hotspot.streamdock.page.change", "Name": "change page", "Settings": {}, "States": [{"Image": ""}]}
            }
        }));
        write(&scene.join("profiles/P2.sdProfile/manifest.json"), &serde_json::json!({
            "DeviceUUID": "K1ProUS", "Name": "",
            "Actions": {"1,1": {"UUID": "com.hotspot.streamdock.system.open", "Name": "Open", "Settings": {"path": "C:/Games/x.exe"}, "States": [{"Image": ""}]}}
        }));
        write(&root.join("profiles/OTHER.sdProfile/manifest.json"), &serde_json::json!({
            "DeviceUUID": "StreamDock[293S]", "Name": "Scenes 1", "Actions": {}
        }));
        // N3E-style knob hotkeys: left/right/press slots
        write(&root.join("profiles/KB.sdProfile/manifest.json"), &serde_json::json!({
            "DeviceUUID": "K1ProUS", "Name": "Word",
            "Actions": {"3,1": {"UUID": "com.hotspot.streamdock.system.hotkey", "Name": "Hotkey", "Controller": "Knob",
                "Settings": {"Hotkeys": [hotkey(true, 76), hotkey(true, 82), hotkey(true, 69)]}, "States": [{"Image": ""}]}}
        }));
        std::fs::create_dir_all(root.join("config")).unwrap();
        let conn = rusqlite::Connection::open(root.join("config/DataCache.db")).unwrap();
        conn.execute("CREATE TABLE \"K1ProUS\"(Profile TEXT)", []).unwrap();
        conn.execute("INSERT INTO \"K1ProUS\" VALUES ('KB.sdProfile'),('CCGH.sdProfile')", []).unwrap();
    }

    #[test]
    fn imports_streamdock_folder() {
        let root = std::env::temp_dir().join(format!("ld-sd-{}", new_id()));
        fake_streamdock(&root);
        let images = root.join("out_images");
        let (scenes, rep) = import_streamdock_dir(&root, &images, true).unwrap();
        assert_eq!(scenes.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["Word", "anime"]);
        let anime = &scenes[1];
        assert_eq!(anime.pages.len(), 2);
        let k0 = anime.pages[0].keys[0].as_ref().unwrap();
        assert_eq!(k0.action, Action::Website { url: "https://anilist.co/".into() });
        assert_eq!(k0.title, "AL");
        assert!(images.join(k0.image.as_ref().unwrap()).is_file());
        // "1,1" = column 1, row 1 = index 4
        let k4 = anime.pages[0].keys[4].as_ref().unwrap();
        assert_eq!(k4.action, Action::Hotkey { combos: vec![Combo { ctrl: true, vk: 66, ..Default::default() }] });
        assert!(matches!(&anime.pages[0].keys[2].as_ref().unwrap().action, Action::Plugin(p) if p.uuid == "com.mirabox.streamdock.weather"));
        assert_eq!(anime.pages[0].knobs[0].as_ref().unwrap().right, Action::NextScene);
        assert_eq!(anime.pages[0].knobs[1].as_ref().unwrap().press, Action::media(MediaKey::Mute));
        assert_eq!(anime.pages[0].knobs[2].as_ref().unwrap().left, Action::PrevPage);
        assert_eq!(anime.pages[1].keys[4].as_ref().unwrap().action, Action::Open { path: "C:/Games/x.exe".into(), args: String::new() });
        let word = &scenes[0].pages[0].knobs[1].as_ref().unwrap();
        assert_eq!(word.left, Action::Hotkey { combos: vec![Combo { ctrl: true, vk: 76, ..Default::default() }] });
        assert_eq!(word.press, Action::Hotkey { combos: vec![Combo { ctrl: true, vk: 69, ..Default::default() }] });
        assert_eq!(rep.plugin_actions.len(), 1);

        // Backup round trip
        let cfg = Config { scenes: scenes.clone(), ..Config::default() };
        let zip_path = root.join("backup.zip");
        export_backup(&cfg, &images, &zip_path).unwrap();
        let restored = import_backup(&zip_path, &root.join("restored_images")).unwrap();
        assert_eq!(restored.scenes, cfg.scenes);
        assert!(root.join("restored_images").join(k0.image.as_ref().unwrap()).is_file());

        // Some other zip with a config.json is refused instead of replacing the setup with an empty one.
        let other = root.join("other.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&other).unwrap());
            z.start_file("config.json", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(br#"{"name":"something else"}"#).unwrap();
            z.finish().unwrap();
        }
        assert!(import_backup(&other, &root.join("x")).is_err());

        // Zip of a Stream Dock folder
        let sd_zip = root.join("sd.zip");
        {
            let f = std::fs::File::create(&sd_zip).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let o = zip::write::SimpleFileOptions::default();
            for (name, path) in [
                ("StreamDock/profiles/CCGH.sdProfile/manifest.json", root.join("profiles/CCGH.sdProfile/manifest.json")),
                ("StreamDock/profiles/CCGH.sdProfile/profiles/P2.sdProfile/manifest.json", root.join("profiles/CCGH.sdProfile/profiles/P2.sdProfile/manifest.json")),
            ] {
                z.start_file(name, o).unwrap();
                z.write_all(&std::fs::read(path).unwrap()).unwrap();
            }
            z.finish().unwrap();
        }
        let (sc, _) = import_streamdock_archive(&sd_zip, &images, true).unwrap();
        assert_eq!(sc.len(), 1);
        assert_eq!(sc[0].pages.len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn imports_stream_dock_builtins_and_multi_actions() {
        use serde_json::json;
        let p = |a: Value| {
            let mut rep = ImportReport::default();
            let page = convert_page(&json!({"Actions": a}), "p", Path::new("/nope"), Path::new("/nope"), Path::new("/nope"), &mut rep);
            (page, rep)
        };
        let dev = |u: &str| json!({"UUID": format!("com.hotspot.streamdock.device.{u}"), "Name": u, "Settings": {}, "States": [{"Image": ""}]});
        let (page, rep) = p(json!({
            "0,0": dev("k1proLED+"), "1,0": dev("k1proLEDSPEED-"), "2,0": dev("k1proLEDMODECHANGE"), "0,1": dev("k1proWinqMac"),
            "1,1": {"UUID": "com.hotspot.streamdock.system.multimedia", "Name": "Multimedia", "Settings": {"actionIdx": 2}, "States": [{"Image": "", "Title": "Next"}]},
            "2,1": {"UUID": "com.hotspot.streamdock.multiactions.routine", "Name": "Multi Action", "Settings": {},
                    "Actions": [{"Actions": {
                        "0": {"UUID": "com.hotspot.streamdock.system.website", "Settings": {"path": "https://a.b"}},
                        "1": {"UUID": "com.hotspot.streamdock.device.k1proLED-", "Settings": {}},
                        "2": {"UUID": "com.someone.plugin.thing", "Name": "Thing", "Settings": {}}}}],
                    "States": [{"Image": ""}]},
            "3,0": dev("k1proLED+")
        }));
        let key = |i: usize| page.keys[i].as_ref().unwrap().action.clone();
        assert_eq!(key(0), Action::Keyboard { op: KbdOp::BrightnessUp });
        assert_eq!(key(1), Action::Keyboard { op: KbdOp::SpeedDown });
        assert_eq!(key(2), Action::Keyboard { op: KbdOp::NextEffect });
        assert_eq!(key(3), Action::Keyboard { op: KbdOp::ToggleOs });
        assert_eq!(key(4), Action::media(MediaKey::Next));
        assert_eq!(key(5), Action::Multi { steps: vec![Action::Website { url: "https://a.b".into() }, Action::Keyboard { op: KbdOp::BrightnessDown }], delay_ms: 100 });
        let k = page.knobs[0].as_ref().unwrap();
        assert_eq!((k.left.clone(), k.right.clone()), (Action::Keyboard { op: KbdOp::BrightnessDown }, Action::Keyboard { op: KbdOp::BrightnessUp }));
        // Only the real plugin inside the Multi Action is reported; the built-ins aren't "missing plugins".
        assert_eq!(rep.plugin_actions, vec!["Thing (com.someone.plugin.thing)".to_string()]);

        // A built-in K1 Pro key LiteDock doesn't know: kept on its key, flagged ⚠, not a "plugin to get".
        let (page, rep) = p(json!({ "0,0": dev("k1proRGBCUSTOM") }));
        assert!(matches!(&page.keys[0].as_ref().unwrap().action, Action::Plugin(r) if r.uuid.ends_with("device.k1proRGBCUSTOM")));
        assert!(rep.plugin_actions.is_empty());
        assert!(rep.warnings.iter().any(|w| w.starts_with('⚠') && w.contains("k1proRGBCUSTOM")));
    }

    #[test]
    fn old_imports_get_builtins_fixed_on_load() {
        use serde_json::json;
        let pr = |u: &str| Action::Plugin(PluginRef { uuid: u.into(), name: String::new(), settings: json!({}), state: 0 });
        let mut cfg = Config::default();
        cfg.scenes[0].pages[0].keys[0] = Some(Button { action: pr("com.hotspot.streamdock.device.k1proLED-"), ..Default::default() });
        cfg.scenes[0].pages[0].keys[1] = Some(Button { action: pr("com.someone.plugin.thing"), ..Default::default() });
        cfg.normalize();
        assert_eq!(cfg.scenes[0].pages[0].keys[0].as_ref().unwrap().action, Action::Keyboard { op: KbdOp::BrightnessDown });
        assert!(matches!(cfg.scenes[0].pages[0].keys[1].as_ref().unwrap().action, Action::Plugin(_)));
    }
}
