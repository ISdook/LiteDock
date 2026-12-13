//! K1 Pro connection thread.
//!
//! Designed to sit at ~0% CPU: the reader blocks on HID input (no timeout), the writer sleeps on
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
    /// Keyboard setting commands (bodies after `CRT\0\0`, see `litedock_core::kbd`).
    Kbd(Vec<Vec<u8>>),
    /// Internal: reader of session N lost the device.
    Lost(u64),
    Quit,
}

pub type InputFn = Arc<dyn Fn(Input) + Send + Sync>;
/// Keyboard settings answers (DEVC, LYDMP, LYGET).
pub type KbdFn = Arc<dyn Fn(litedock_core::kbd::KbReply) + Send + Sync>;

/// Where device diagnostics are written.
pub static LOG_PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
/// Some(name) = connected, None = disconnected.
pub type StatusFn = Arc<dyn Fn(Option<String>) + Send + Sync>;

pub fn spawn(tx: Sender<DevCmd>, rx: Receiver<DevCmd>, on_input: InputFn, on_status: StatusFn, on_kbd: KbdFn) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("k1pro".into())
        .spawn(move || imp::run(tx, rx, on_input, on_status, on_kbd))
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

    /// Small diagnostics file next to config.json (overwritten each start).
    pub fn log(msg: &str) {
        use std::io::Write;
        if let Some(p) = LOG_PATH.get() {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let _ = writeln!(f, "{msg}");
            }
        }
    }
    const KEEP_ALIVE: Duration = Duration::from_secs(10);

    struct Ctx {
        keys: Keys,
        brightness: u8,
        animations: bool,
        session: u64,
    }

    /// Bytes per output report including the report id, straight from Windows (HidP_GetCaps).
    fn output_report_len(path: &std::ffi::CStr) -> Option<usize> {
        use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::*;
        let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let h = CreateFileW(wide.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
            if h == INVALID_HANDLE_VALUE || h.is_null() {
                return None;
            }
            let mut pp: PHIDP_PREPARSED_DATA = 0;
            let mut len = None;
            if HidD_GetPreparsedData(h, &mut pp) != 0 {
                let mut caps: HIDP_CAPS = std::mem::zeroed();
                if HidP_GetCaps(pp, &mut caps) == HIDP_STATUS_SUCCESS && caps.OutputReportByteLength > 1 {
                    len = Some(caps.OutputReportByteLength as usize);
                }
                HidD_FreePreparsedData(pp);
            }
            CloseHandle(h);
            len
        }
    }

    fn open(api: &mut Option<HidApi>) -> Option<(HidDevice, HidDevice, String, Option<usize>)> {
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
        let report_len = output_report_len(info.path());
        Some((writer, reader, name, report_len))
    }

    pub fn run(tx: Sender<DevCmd>, rx: Receiver<DevCmd>, on_input: InputFn, on_status: StatusFn, on_kbd: KbdFn) {
        let mut ctx = Ctx { keys: vec![None; KEY_COUNT], brightness: 80, animations: true, session: 0 };
        let mut api: Option<HidApi> = None;
        loop {
            match open(&mut api) {
                Some((w, r, name, report_len)) => {
                    ctx.session += 1;
                    if session(&tx, &rx, w, r, name, report_len, &mut ctx, &on_input, &on_status, &on_kbd) {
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
            DevCmd::Kbd(_) | DevCmd::Lost(_) => {}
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
        report_len: Option<usize>,
        ctx: &mut Ctx,
        on_input: &InputFn,
        on_status: &StatusFn,
        on_kbd: &KbdFn,
    ) -> bool {
        // Packet size from the device itself; the report id the firmware accepts by trying.
        let len = report_len.unwrap_or(REPORT_LEN);
        let Some(f) = REPORT_IDS.iter().map(|id| Framing::new(*id, len)).find(|f| w.write(&f.wake()).is_ok()) else {
            log(&format!("{name}: no report id accepted (output report length {report_len:?})"));
            crate::errlog::warn("device", &format!("{name} found but it doesn't accept LiteDock's data (output report length {report_len:?}); retrying"));
            std::thread::sleep(RETRY);
            return false;
        };
        log(&format!(
            "{name} connected: output report length {report_len:?}, report id {}, {} image bytes per packet",
            f.report_id,
            f.chunk()
        ));

        let alive = Arc::new(AtomicBool::new(true));
        {
            let alive = alive.clone();
            let tx = tx.clone();
            let on_input = on_input.clone();
            let on_kbd = on_kbd.clone();
            let id = ctx.session;
            std::thread::Builder::new()
                .name("k1pro-read".into())
                .spawn(move || {
                    let mut buf = [0u8; INPUT_LEN];
                    // Blocks (no timeout, no polling) until the keyboard sends something or
                    // is unplugged. A reader left over from an ended session wakes at the next
                    // report, sees `alive` is false and quits without passing it on.
                    while alive.load(Ordering::Relaxed) {
                        match r.read_timeout(&mut buf, -1) {
                            Ok(0) => {}
                            Ok(_) if !alive.load(Ordering::Relaxed) => break,
                            Ok(n) => {
                                if let Some(input) = parse_input(&buf[..n]) {
                                    on_input(input);
                                } else if let Some(reply) = litedock_core::kbd::parse_reply(&buf[..n]) {
                                    on_kbd(reply);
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
                Some(fr) => f.image(slot, &fr.jpeg).iter().all(|p| send(p)),
                None => send(&f.clear(slot)),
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

        let mut ok = send(&f.brightness(ctx.brightness))
            && send(&f.clear(0xFF))
            && send(&f.commit())
            && ctx.keys.iter().enumerate().all(|(i, k)| send_key(i, k, 0))
            && send(&f.commit());
        if ok {
            // Keyboard: read its settings and set its clock.
            let (y, mo, d, h, mi, sec) = crate::os::local_time();
            let _ = send(&f.command(&litedock_core::kbd::clock(y, mo, d, h, mi, sec)));
            let _ = send(&f.command(&litedock_core::kbd::info()));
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
                ok &= send(&f.commit());
            }
            if now >= next_keep_alive {
                ok &= send(&f.keep_alive());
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
                    ok &= send(&f.commit());
                    ctx.keys = keys;
                    anims = reset_anims(&ctx.keys, ctx.animations);
                }
                Ok(DevCmd::Brightness(b)) => {
                    ctx.brightness = b;
                    ok &= send(&f.brightness(b));
                }
                Ok(DevCmd::Animations(a)) => {
                    ctx.animations = a;
                    // back to first frames
                    ok &= ctx.keys.iter().enumerate().all(|(i, k)| send_key(i, k, 0)) && send(&f.commit());
                    anims = reset_anims(&ctx.keys, a);
                }
                Ok(DevCmd::Kbd(bodies)) => {
                    for b in &bodies {
                        ok &= send(&f.command(b));
                        // The keyboard controller needs a moment between settings packets.
                        std::thread::sleep(Duration::from_millis(15));
                    }
                }
                Ok(DevCmd::Lost(id)) if id == ctx.session => ok = false,
                Ok(DevCmd::Lost(_)) => {}
                Ok(DevCmd::Quit) | Err(RecvTimeoutError::Disconnected) => {
                    let _ = send(&f.clear(0xFF));
                    let _ = send(&f.commit());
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
    pub fn run(_tx: Sender<DevCmd>, rx: Receiver<DevCmd>, _on_input: InputFn, _on_status: StatusFn, _on_kbd: KbdFn) {
        while let Ok(cmd) = rx.recv() {
            if let DevCmd::Quit = cmd {
                return;
            }
        }
    }
}
