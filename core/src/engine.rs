//! Turns device input into actions and handles scene/page navigation.

use crate::model::{Action, AppState, Config, Page};
use crate::protocol::Input;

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
            Action::None | Action::Unsupported { .. } => {}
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
            other => out.run = Some(other.clone()),
        }
        out
    }

    pub fn handle_input(&mut self, input: Input) -> Outcome {
        let page = self.page();
        let action = match input {
            Input::Key { index, pressed: true } => {
                page.keys.get(index).and_then(|k| k.as_ref()).map(|b| b.action.clone())
            }
            Input::KnobPress { knob, pressed: true } => {
                page.knobs.get(knob).and_then(|k| k.as_ref()).map(|k| k.press.clone())
            }
            Input::KnobTurn { knob, dir } => page
                .knobs
                .get(knob)
                .and_then(|k| k.as_ref())
                .map(|k| if dir < 0 { k.left.clone() } else { k.right.clone() }),
            _ => None,
        };
        match action {
            Some(a) => self.perform(&a),
            None => Outcome::default(),
        }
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
        // volume knob produces an OS action
        let o = e.handle_input(Input::KnobTurn { knob: 1, dir: 1 });
        assert_eq!(o.run, Some(Action::Media { key: MediaKey::VolumeUp }));
        // state survives a restart
        let saved = serde_json::to_string(&e.state).unwrap();
        let e2 = Engine::new(e.cfg.clone(), serde_json::from_str(&saved).unwrap());
        assert_eq!(e2.state.scene_id, "b");
        assert_eq!(e2.state.page, 1);
    }
}
