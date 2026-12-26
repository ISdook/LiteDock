//! Turns device input into actions and handles scene/page navigation.

use crate::model::{Action, AppState, Config, KbdOp, Page, PluginRef};
use crate::protocol::Input;

/// Stream Deck SDK coordinates for each slot (knobs use Stream Dock's positions).
pub fn key_coords(index: usize) -> (u32, u32) {
    ((index % 3) as u32, (index / 3) as u32)
}
pub fn knob_coords(index: usize) -> (u32, u32) {
    [(3, 0), (3, 1), (4, 1)][index.min(2)]
}

/// Stable id of a key/knob on a page, used as the SDK "context".
pub fn context_id(page_id: &str, knob: bool, index: usize) -> String {
    format!("{page_id}:{}{index}", if knob { 'n' } else { 'k' })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginEventKind {
    KeyDown,
    KeyUp,
    DialRotate(i32),
    DialDown,
    DialUp,
}

/// Something a plugin should hear about.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginEvent {
    pub context: String,
    pub action: PluginRef,
    pub coords: (u32, u32),
    /// "Keypad" or "Knob".
    pub controller: &'static str,
    pub kind: PluginEventKind,
}

/// A plugin action that is currently visible on the keyboard.
#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    pub context: String,
    pub action: PluginRef,
    pub coords: (u32, u32),
    pub controller: &'static str,
}

pub struct Engine {
    pub cfg: Config,
    pub state: AppState,
}

/// What the app has to do after an input or navigation.
#[derive(Debug, Default)]
pub struct Outcome {
    /// Scene/page changed: redraw the device and save state.
    pub moved: bool,
    /// OS-level action to run (hotkey, launch, ...).
    pub run: Option<Action>,
    /// Brightness change requested.
    pub brightness: Option<u8>,
    /// Keyboard lighting / layout change requested.
    pub kbd: Option<KbdOp>,
    /// Events for plugins.
    pub plugin: Vec<PluginEvent>,
}

impl Engine {
    pub fn new(mut cfg: Config, mut state: AppState) -> Engine {
        cfg.normalize();
        state.fix(&cfg);
        Engine { cfg, state }
    }

    pub fn scene_index(&self) -> usize {
        self.cfg.scene_index(&self.state.scene_id).unwrap_or(0)
    }

    pub fn page(&self) -> &Page {
        let s = &self.cfg.scenes[self.scene_index()];
        &s.pages[self.state.page.min(s.pages.len() - 1)]
    }

    pub fn set_config(&mut self, mut cfg: Config) {
        cfg.normalize();
        self.cfg = cfg;
        self.state.fix(&self.cfg);
    }

    /// Jump to a scene/page. Returns true if the location changed.
    pub fn go(&mut self, scene_id: &str, page: usize) -> bool {
        let before = self.state.clone();
        if let Some(i) = self.cfg.scene_index(scene_id) {
            if self.state.scene_id != scene_id {
                self.state.last_scene_id = self.state.scene_id.clone();
            }
            self.state.scene_id = self.cfg.scenes[i].id.clone();
            self.state.page = page;
        }
        self.state.fix(&self.cfg);
        before.scene_id != self.state.scene_id || before.page != self.state.page
    }

    fn step_scene(&mut self, dir: i32) -> bool {
        let n = self.cfg.scenes.len() as i32;
        let i = (self.scene_index() as i32 + dir).rem_euclid(n) as usize;
        let id = self.cfg.scenes[i].id.clone();
        self.go(&id, 0)
    }

    fn step_page(&mut self, dir: i32) -> bool {
        let n = self.cfg.scenes[self.scene_index()].pages.len() as i32;
        let p = (self.state.page as i32 + dir).rem_euclid(n) as usize;
        let id = self.state.scene_id.clone();
        self.go(&id, p)
    }

    /// Navigation actions are handled here; everything else is returned for the OS layer.
    pub fn perform(&mut self, action: &Action) -> Outcome {
        let mut out = Outcome::default();
        match action {
            Action::None | Action::Unsupported { .. } | Action::Plugin(_) => {}
            Action::NextPage => out.moved = self.step_page(1),
            Action::PrevPage => out.moved = self.step_page(-1),
            Action::NextScene => out.moved = self.step_scene(1),
            Action::PrevScene => out.moved = self.step_scene(-1),
            Action::GoToScene { scene_id } => out.moved = self.go(&scene_id.clone(), 0),
            Action::GoToPage { page } => {
                let id = self.state.scene_id.clone();
                out.moved = self.go(&id, *page)
            }
            Action::Brightness { delta } => {
                let b = (self.cfg.settings.brightness as i32 + delta).clamp(0, 100) as u8;
                self.cfg.settings.brightness = b;
                out.brightness = Some(b);
            }
            Action::Keyboard { op } => out.kbd = Some(*op),
            // Everything else (including Multi, which main.rs runs step by step) goes to the OS layer.
            other => out.run = Some(other.clone()),
        }
        out
    }

    /// The action a knob turn or press is about to run (not a plugin's dial), with the knob's number.
    pub fn knob_action(&self, input: &Input) -> Option<(usize, Action)> {
        let (knob, turn) = match *input {
            Input::KnobTurn { knob, dir } => (knob, Some(dir)),
            Input::KnobPress { knob, pressed: true } => (knob, None),
            _ => return None,
        };
        let k = self.page().knobs.get(knob)?.as_ref().filter(|k| k.plugin.is_none())?;
        let action = match turn {
            Some(dir) if dir < 0 => &k.left,
            Some(_) => &k.right,
            None => &k.press,
        };
        Some((knob, action.clone()))
    }

    /// Plugin actions on the page that is showing.
    pub fn instances(&self) -> Vec<Instance> {
        let page = self.page();
        let mut out = Vec::new();
        for (i, k) in page.keys.iter().enumerate() {
            if let Some(Action::Plugin(p)) = k.as_ref().map(|b| &b.action) {
                out.push(Instance { context: context_id(&page.id, false, i), action: p.clone(), coords: key_coords(i), controller: "Keypad" });
            }
        }
        for (i, k) in page.knobs.iter().enumerate() {
            let Some(k) = k else { continue };
            if let Some(p) = &k.plugin {
                out.push(Instance { context: context_id(&page.id, true, i), action: p.clone(), coords: knob_coords(i), controller: "Knob" });
            } else if let Action::Plugin(p) = &k.press {
                out.push(Instance { context: context_id(&page.id, true, i), action: p.clone(), coords: knob_coords(i), controller: "Keypad" });
            }
        }
        out
    }

    /// Find a plugin action anywhere in the config by context id.
    pub fn plugin_at_mut(&mut self, context: &str) -> Option<&mut PluginRef> {
        let (page_id, slot) = context.rsplit_once(':')?;
        let knob = slot.starts_with('n');
        let idx: usize = slot.get(1..)?.parse().ok()?;
        let page = self.cfg.scenes.iter_mut().flat_map(|s| s.pages.iter_mut()).find(|p| p.id == page_id)?;
        if knob {
            let k = page.knobs.get_mut(idx)?.as_mut()?;
            if k.plugin.is_some() {
                return k.plugin.as_mut();
            }
            match &mut k.press {
                Action::Plugin(p) => Some(p),
                _ => None,
            }
        } else {
            match &mut page.keys.get_mut(idx)?.as_mut()?.action {
                Action::Plugin(p) => Some(p),
                _ => None,
            }
        }
    }

    pub fn handle_input(&mut self, input: Input) -> Outcome {
        let page = self.page();
        let page_id = page.id.clone();
        let ev = |knob: bool, i: usize, p: &PluginRef, controller: &'static str, kind| PluginEvent {
            context: context_id(&page_id, knob, i),
            action: p.clone(),
            coords: if knob { knob_coords(i) } else { key_coords(i) },
            controller,
            kind,
        };
        let mut out = Outcome::default();
        match input {
            Input::Key { index, pressed } => match page.keys.get(index).and_then(|k| k.as_ref()).map(|b| &b.action) {
                Some(Action::Plugin(p)) => {
                    let kind = if pressed { PluginEventKind::KeyDown } else { PluginEventKind::KeyUp };
                    out.plugin.push(ev(false, index, p, "Keypad", kind));
                }
                Some(a) if pressed => {
                    let a = a.clone();
                    return self.perform(&a);
                }
                _ => {}
            },
            Input::KnobPress { knob, pressed } => {
                let Some(k) = page.knobs.get(knob).and_then(|k| k.as_ref()) else { return out };
                if let Some(p) = &k.plugin {
                    let kind = if pressed { PluginEventKind::DialDown } else { PluginEventKind::DialUp };
                    out.plugin.push(ev(true, knob, p, "Knob", kind));
                } else if let Action::Plugin(p) = &k.press {
                    let kind = if pressed { PluginEventKind::KeyDown } else { PluginEventKind::KeyUp };
                    out.plugin.push(ev(true, knob, p, "Keypad", kind));
                } else if pressed {
                    let a = k.press.clone();
                    return self.perform(&a);
                }
            }
            Input::KnobTurn { knob, dir } => {
                let Some(k) = page.knobs.get(knob).and_then(|k| k.as_ref()) else { return out };
                if let Some(p) = &k.plugin {
                    out.plugin.push(ev(true, knob, p, "Knob", PluginEventKind::DialRotate(dir as i32)));
                } else {
                    let a = if dir < 0 { k.left.clone() } else { k.right.clone() };
                    if let Action::Plugin(p) = &a {
                        // A keypad plugin action on a knob turn: a quick press.
                        out.plugin.push(ev(true, knob, p, "Keypad", PluginEventKind::KeyDown));
                        out.plugin.push(ev(true, knob, p, "Keypad", PluginEventKind::KeyUp));
                    } else {
                        return self.perform(&a);
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    #[test]
    fn navigation_wraps_and_remembers() {
        let mut cfg = Config::default();
        let mut s2 = cfg.scenes[0].clone();
        s2.id = "b".into();
        s2.name = "B".into();
        s2.pages.push(Page { knobs: default_knobs(), ..Page::default() });
        cfg.scenes.push(s2);
        let mut e = Engine::new(cfg, AppState::default());
        assert_eq!(e.scene_index(), 0);
        // knob 0 turns scenes
        let o = e.handle_input(Input::KnobTurn { knob: 0, dir: 1 });
        assert!(o.moved);
        assert_eq!(e.state.scene_id, "b");
        // knob 2 turns pages, wraps
        e.handle_input(Input::KnobTurn { knob: 2, dir: 1 });
        assert_eq!(e.state.page, 1);
        e.handle_input(Input::KnobTurn { knob: 2, dir: 1 });
        assert_eq!(e.state.page, 0);
        e.handle_input(Input::KnobTurn { knob: 2, dir: -1 });
        assert_eq!(e.state.page, 1);
        assert_eq!(e.knob_action(&Input::KnobTurn { knob: 1, dir: -1 }), Some((1, Action::media(MediaKey::VolumeDown))));
        assert_eq!(e.knob_action(&Input::KnobPress { knob: 1, pressed: false }), None);
        // volume knob produces an OS action
        let o = e.handle_input(Input::KnobTurn { knob: 1, dir: 1 });
        assert_eq!(o.run, Some(Action::media(MediaKey::VolumeUp)));
        // plugin key: down + up reach the plugin, nothing runs locally
        let pr = PluginRef { uuid: "x.y.mute".into(), ..Default::default() };
        let pid = e.page().id.clone();
        let si = e.scene_index();
        let pg = e.state.page;
        e.cfg.scenes[si].pages[pg].keys[2] = Some(Button { action: Action::Plugin(pr.clone()), ..Default::default() });
        let o = e.handle_input(Input::Key { index: 2, pressed: true });
        assert!(o.run.is_none());
        assert_eq!(o.plugin[0].kind, PluginEventKind::KeyDown);
        assert_eq!(o.plugin[0].context, format!("{pid}:k2"));
        assert_eq!(o.plugin[0].coords, (2, 0));
        let o = e.handle_input(Input::Key { index: 2, pressed: false });
        assert_eq!(o.plugin[0].kind, PluginEventKind::KeyUp);
        assert_eq!(e.instances().len(), 1);
        e.plugin_at_mut(&format!("{pid}:k2")).unwrap().state = 1;
        assert!(matches!(&e.page().keys[2].as_ref().unwrap().action, Action::Plugin(p) if p.state == 1));
        // dial plugin on knob 1
        e.cfg.scenes[si].pages[pg].knobs[1].as_mut().unwrap().plugin = Some(pr);
        let o = e.handle_input(Input::KnobTurn { knob: 1, dir: -1 });
        assert_eq!(o.plugin[0].kind, PluginEventKind::DialRotate(-1));
        assert_eq!(o.plugin[0].coords, (3, 1));
        assert!(o.run.is_none());
        e.cfg.scenes[si].pages[pg].knobs[1].as_mut().unwrap().plugin = None;
        // state survives a restart
        let saved = serde_json::to_string(&e.state).unwrap();
        let e2 = Engine::new(e.cfg.clone(), serde_json::from_str(&saved).unwrap());
        assert_eq!(e2.state.scene_id, "b");
        assert_eq!(e2.state.page, 1);
    }
}
