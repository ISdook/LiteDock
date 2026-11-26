//! K1 Pro connection thread.
//!
//! Designed to sit at ~0% CPU: the reader blocks on HID input, the writer sleeps on
//! a channel until there is something to draw, a GIF frame is due or a heartbeat
//! is needed. Images arrive pre-encoded, so nothing is re-rendered here.

use litedock_core::protocol::Input;
use litedock_core::render::Rendered;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

pub type Keys = Vec<Option<Arc<Rendered>>>;

#[cfg_attr(not(windows), allow(dead_code))]
pub enum DevCmd {
    Show(Keys),
    Brightness(u8),
    Animations(bool),
    /// Internal: reader of session N lost the device.
    Lost(u64),
    Quit,
}

pub type InputFn = Arc<dyn Fn(Input) + Send + Sync>;
/// Some(name) = connected, None = disconnected.
pub type StatusFn = Arc<dyn Fn(Option<String>) + Send + Sync>;

pub fn spawn(tx: Sender<DevCmd>, rx: Receiver<DevCmd>, on_input: InputFn, on_status: StatusFn) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("k1pro".into())
        .spawn(move || imp::run(tx, rx, on_input, on_status))
        .expect("spawn device thread")
}

#[cfg(windows)]
mod imp {
    use super::*;
    use hidapi::{HidApi, HidDevice};
    use litedock_core::protocol::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::{Duration, Instant};

    const RETRY: Duration = Duration::from_secs(4);
    const KEEP_ALIVE: Duration = Duration::from_secs(10);

    struct Ctx {
        keys: Keys,
        brightness: u8,
        animations: bool,
        session: u64,
    }

    fn open(api: &mut Option<HidApi>) -> Option<(HidDevice, HidDevice, String)> {
        match api {
            Some(a) => {
                a.refresh_devices().ok()?;
            }
            None => *api = Some(HidApi::new().ok()?),
        }
        let api = api.as_ref()?;
        let info = api
            .device_list()
            .find(|d| DEVICE_IDS.contains(&(d.vendor_id(), d.product_id())) && d.usage_page() == USAGE_PAGE)?;
        let writer = info.open_device(api).ok()?;
        let reader = info.open_device(api).ok()?;
        let name = info.product_string().unwrap_or("K1 Pro").to_string();
        Some((writer, reader, name))
    }

    pub fn run(tx: Sender<DevCmd>, rx: Receiver<DevCmd>, on_input: InputFn, on_status: StatusFn) {
        let mut ctx = Ctx { keys: vec![None; KEY_COUNT], brightness: 80, animations: true, session: 0 };
        let mut api: Option<HidApi> = None;
        loop {
            match open(&mut api) {
                Some((w, r, name)) => {
                    ctx.session += 1;
                    if session(&tx, &rx, w, r, name, &mut ctx, &on_input, &on_status) {
                        return;
                    }
                }
                None => match rx.recv_timeout(RETRY) {
                    Ok(cmd) => {
                        if apply_offline(cmd, &mut ctx) {
                            return;
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                },
            }
        }
    }

    /// Returns true on Quit.
    fn apply_offline(cmd: DevCmd, ctx: &mut Ctx) -> bool {
        match cmd {
            DevCmd::Show(k) => ctx.keys = k,
            DevCmd::Brightness(b) => ctx.brightness = b,
            DevCmd::Animations(a) => ctx.animations = a,
            DevCmd::Lost(_) => {}
            DevCmd::Quit => return true,
        }
        false
    }

    struct Anim {
        frame: usize,
        due: Instant,
    }

    /// One connected session. Returns true when the app is quitting.
    #[allow(clippy::too_many_arguments)]
    fn session(
        tx: &Sender<DevCmd>,
        rx: &Receiver<DevCmd>,
        w: HidDevice,
        r: HidDevice,
        name: String,
        ctx: &mut Ctx,
        on_input: &InputFn,
        on_status: &StatusFn,
    ) -> bool {
        // Find the report id the firmware accepts.
        let Some(rid) = REPORT_IDS.iter().copied().find(|id| w.write(&cmd_wake(*id)).is_ok()) else {
            std::thread::sleep(RETRY);
            return false;
        };

        let alive = Arc::new(AtomicBool::new(true));
        {
            let alive = alive.clone();
            let tx = tx.clone();
            let on_input = on_input.clone();
            let id = ctx.session;
            std::thread::Builder::new()
                .name("k1pro-read".into())
                .spawn(move || {
                    let mut buf = [0u8; INPUT_LEN];
                    while alive.load(Ordering::Relaxed) {
                        match r.read_timeout(&mut buf, 1000) {
                            Ok(0) => {}
                            Ok(n) => {
                                if let Some(input) = parse_input(&buf[..n]) {
                                    on_input(input);
                                }
                            }
                            Err(_) => {
                                let _ = tx.send(DevCmd::Lost(id));
                                break;
                            }
                        }
                    }
                })
                .ok();
        }

        let send = |p: &[u8]| w.write(p).is_ok();
        let send_key = |i: usize, k: &Option<Arc<Rendered>>, frame: usize| -> bool {
            let slot = slot_for_key(i);
            match k.as_ref().and_then(|r| r.frames.get(frame)) {
                Some(f) => image_packets(rid, slot, &f.jpeg).iter().all(|p| send(p)),
                None => send(&cmd_clear(rid, slot)),
            }
        };

        let mut anims: Vec<Option<Anim>> = Vec::new();
        let reset_anims = |keys: &Keys, enabled: bool| -> Vec<Option<Anim>> {
            let now = Instant::now();
            keys.iter()
                .map(|k| match k {
                    Some(r) if enabled && r.is_animated() => {
                        Some(Anim { frame: 0, due: now + Duration::from_millis(r.frames[0].delay_ms as u64) })
                    }
                    _ => None,
                })
                .collect()
        };

        let mut ok = send(&cmd_brightness(rid, ctx.brightness))
            && send(&cmd_clear(rid, 0xFF))
            && send(&cmd_commit(rid))
            && ctx.keys.iter().enumerate().all(|(i, k)| send_key(i, k, 0))
            && send(&cmd_commit(rid));
        if ok {
            on_status(Some(name));
            anims = reset_anims(&ctx.keys, ctx.animations);
        }
        let mut next_keep_alive = Instant::now() + KEEP_ALIVE;
        let mut quit = false;

        while ok {
            let now = Instant::now();
            // GIF frames that are due.
            let mut dirty = false;
            for (i, a) in anims.iter_mut().enumerate() {
                let (Some(a), Some(Some(r))) = (a.as_mut(), ctx.keys.get(i)) else { continue };
                if a.due <= now {
                    a.frame = (a.frame + 1) % r.frames.len();
                    let d = Duration::from_millis(r.frames[a.frame].delay_ms.max(40) as u64);
                    // Don't try to catch up after a stall (sleep etc.).
                    a.due = if now.duration_since(a.due) > d { now + d } else { a.due + d };
                    ok &= send_key(i, &ctx.keys[i], a.frame);
                    dirty = true;
                }
            }
            if dirty {
                ok &= send(&cmd_commit(rid));
            }
            if now >= next_keep_alive {
                ok &= send(&cmd_keep_alive(rid));
                next_keep_alive = now + KEEP_ALIVE;
            }
            if !ok {
                break;
            }
            let next = anims.iter().flatten().map(|a| a.due).fold(next_keep_alive, |m, d| m.min(d));
            match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(DevCmd::Show(keys)) => {
                    for (i, k) in keys.iter().enumerate() {
                        let same = match (k, ctx.keys.get(i).and_then(|x| x.as_ref())) {
                            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                            (None, None) => true,
                            _ => false,
                        };
                        if !same {
                            ok &= send_key(i, k, 0);
                        }
                    }
                    ok &= send(&cmd_commit(rid));
                    ctx.keys = keys;
                    anims = reset_anims(&ctx.keys, ctx.animations);
                }
                Ok(DevCmd::Brightness(b)) => {
                    ctx.brightness = b;
                    ok &= send(&cmd_brightness(rid, b));
                }
                Ok(DevCmd::Animations(a)) => {
                    ctx.animations = a;
                    // back to first frames
                    ok &= ctx.keys.iter().enumerate().all(|(i, k)| send_key(i, k, 0)) && send(&cmd_commit(rid));
                    anims = reset_anims(&ctx.keys, a);
                }
                Ok(DevCmd::Lost(id)) if id == ctx.session => ok = false,
                Ok(DevCmd::Lost(_)) => {}
                Ok(DevCmd::Quit) | Err(RecvTimeoutError::Disconnected) => {
                    let _ = send(&cmd_clear(rid, 0xFF));
                    let _ = send(&cmd_commit(rid));
                    quit = true;
                    break;
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        alive.store(false, Ordering::Relaxed);
        on_status(None);
        if !quit {
            std::thread::sleep(Duration::from_millis(500));
        }
        quit
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    /// Non-Windows builds only exist for development; no device access.
    pub fn run(_tx: Sender<DevCmd>, rx: Receiver<DevCmd>, _on_input: InputFn, _on_status: StatusFn) {
        while let Ok(cmd) = rx.recv() {
            if let DevCmd::Quit = cmd {
                return;
            }
        }
    }
}
