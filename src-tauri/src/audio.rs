//! Volume of one app, one output device or the microphone (Windows Core Audio).
//!
//! All audio work happens on one worker thread: COM is set up once there, and quick knob turns
//! are applied in order (no lost steps from threads racing on read-modify-write).

use litedock_core::model::{AudioTarget, MediaKey};
use serde::Serialize;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioApp {
    /// Program file name, lower case (`spotify.exe`).
    pub exe: String,
    /// Friendly name (`Spotify`).
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioList {
    pub devices: Vec<AudioDevice>,
    pub apps: Vec<AudioApp>,
}

/// How loud a target is now.
#[derive(Debug, Clone)]
pub struct Level {
    pub name: String,
    pub percent: u8,
    pub muted: bool,
}

enum Job {
    Key(AudioTarget, MediaKey, u8),
    Level(AudioTarget, Sender<Option<Level>>),
    List(Sender<AudioList>),
}

fn worker() -> &'static Mutex<Sender<Job>> {
    static TX: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        let _ = std::thread::Builder::new().name("audio".into()).spawn(move || {
            imp::init();
            for job in rx {
                match job {
                    Job::Key(target, key, step) => {
                        if let Err(e) = imp::apply(&target, key, step) {
                            crate::errlog::warn("audio", &format!("couldn't change the volume of {target:?}: {e}"));
                        }
                    }
                    Job::Level(target, reply) => {
                        let _ = reply.send(imp::level(&target));
                    }
                    Job::List(reply) => {
                        let _ = reply.send(imp::list());
                    }
                }
            }
        });
        Mutex::new(tx)
    })
}

/// Volume up / down / mute for a target (other than the whole PC, which uses the media keys).
pub fn run(target: &AudioTarget, key: MediaKey, step: u8) {
    let _ = worker().lock().unwrap().send(Job::Key(target.clone(), key, step));
}

/// The target's volume, after the changes already queued. `None` if it can't be read (the app is silent, ...).
pub fn level(target: &AudioTarget) -> Option<Level> {
    let (tx, rx) = channel();
    worker().lock().unwrap().send(Job::Level(target.clone(), tx)).ok()?;
    rx.recv_timeout(std::time::Duration::from_secs(2)).ok().flatten()
}

/// Output devices and apps that currently have sound.
pub fn list() -> AudioList {
    let (tx, rx) = channel();
    if worker().lock().unwrap().send(Job::List(tx)).is_err() {
        return AudioList::default();
    }
    rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or_default()
}

/// `spotify.exe` → `Spotify`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn friendly(exe: &str) -> String {
    let stem = exe.strip_suffix(".exe").unwrap_or(exe);
    let known = [
        ("msedge", "Microsoft Edge"),
        ("chrome", "Google Chrome"),
        ("firefox", "Firefox"),
        ("opera", "Opera"),
        ("brave", "Brave"),
        ("vlc", "VLC"),
        ("mpv", "mpv"),
        ("obs64", "OBS Studio"),
        ("steamwebhelper", "Steam"),
        ("applemusic", "Apple Music"),
        ("teams", "Microsoft Teams"),
        ("ms-teams", "Microsoft Teams"),
    ];
    if let Some((_, n)) = known.iter().find(|(k, _)| *k == stem) {
        return n.to_string();
    }
    let mut c = stem.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => exe.to_string(),
    }
}

/// New level after one step; turning up also unmutes (like the volume keys).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn stepped(level: f32, key: MediaKey, step: u8) -> f32 {
    let step = if step == 0 { 2.0 } else { step as f32 } / 100.0;
    let v = match key {
        MediaKey::VolumeUp => level + step,
        MediaKey::VolumeDown => level - step,
        _ => level,
    };
    // Snap to whole percents so steps stay even (Windows shows whole numbers).
    ((v.clamp(0.0, 1.0) * 100.0).round() / 100.0).clamp(0.0, 1.0)
}

#[cfg(windows)]
mod imp {
    use super::{friendly, stepped, AudioApp, AudioDevice, AudioList, Level};
    use litedock_core::model::{AudioTarget, MediaKey};
    use windows::core::{Interface, Result, PCWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, eMultimedia, eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
        IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};

    pub fn init() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    fn enumerator() -> Result<IMMDeviceEnumerator> {
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
    }

    fn device_id(d: &IMMDevice) -> String {
        unsafe {
            match d.GetId() {
                Ok(p) => {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as _));
                    s
                }
                Err(_) => String::new(),
            }
        }
    }

    fn device_name(d: &IMMDevice) -> String {
        unsafe {
            d.OpenPropertyStore(STGM_READ)
                .and_then(|s| s.GetValue(&PKEY_Device_FriendlyName))
                .map(|v| v.to_string())
                .unwrap_or_default()
        }
    }

    fn render_devices(en: &IMMDeviceEnumerator) -> Vec<IMMDevice> {
        let mut out = Vec::new();
        unsafe {
            if let Ok(col) = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                for i in 0..col.GetCount().unwrap_or(0) {
                    if let Ok(d) = col.Item(i) {
                        out.push(d);
                    }
                }
            }
        }
        out
    }

    fn endpoint(d: &IMMDevice) -> Result<IAudioEndpointVolume> {
        unsafe { d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }
    }

    fn change_endpoint(vol: &IAudioEndpointVolume, key: MediaKey, step: u8) -> Result<()> {
        unsafe {
            if key == MediaKey::Mute {
                let muted = vol.GetMute()?.as_bool();
                return vol.SetMute(!muted, std::ptr::null());
            }
            let level = vol.GetMasterVolumeLevelScalar()?;
            vol.SetMasterVolumeLevelScalar(stepped(level, key, step), std::ptr::null())?;
            if key == MediaKey::VolumeUp && vol.GetMute()?.as_bool() {
                vol.SetMute(false, std::ptr::null())?;
            }
            Ok(())
        }
    }

    /// Program file name (lower case) of a process.
    fn exe_of(pid: u32) -> Option<String> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
            CloseHandle(h);
            if !ok {
                return None;
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            Some(path.rsplit(['\\', '/']).next().unwrap_or(&path).to_lowercase())
        }
    }

    fn focused_exe() -> Option<String> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        unsafe {
            let w = GetForegroundWindow();
            if w.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(w, &mut pid);
            if pid == 0 {
                None
            } else {
                exe_of(pid)
            }
        }
    }

    /// Every live audio session on every output device: (program file name, volume control).
    fn sessions(en: &IMMDeviceEnumerator) -> Vec<(String, ISimpleAudioVolume)> {
        let mut out = Vec::new();
        for d in render_devices(en) {
            unsafe {
                let Ok(mgr) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(list) = mgr.GetSessionEnumerator() else { continue };
                for i in 0..list.GetCount().unwrap_or(0) {
                    let Ok(ctl) = list.GetSession(i) else { continue };
                    if ctl.GetState().map(|s| s == AudioSessionStateExpired).unwrap_or(true) {
                        continue;
                    }
                    let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
                    let pid = ctl2.GetProcessId().unwrap_or(0);
                    if pid == 0 {
                        continue; // system sounds
                    }
                    let (Some(exe), Ok(vol)) = (exe_of(pid), ctl.cast::<ISimpleAudioVolume>()) else { continue };
                    out.push((exe, vol));
                }
            }
        }
        out
    }

    fn change_app(en: &IMMDeviceEnumerator, exe: &str, key: MediaKey, step: u8) -> std::result::Result<(), String> {
        let found: Vec<ISimpleAudioVolume> = sessions(en).into_iter().filter(|(e, _)| e == exe).map(|(_, v)| v).collect();
        let Some(first) = found.first() else {
            return Ok(()); // the app isn't playing anything right now
        };
        unsafe {
            let muted = first.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let level = first.GetMasterVolume().unwrap_or(1.0);
            for v in &found {
                let r = match key {
                    MediaKey::Mute => v.SetMute(!muted, std::ptr::null()),
                    _ => v.SetMasterVolume(stepped(level, key, step), std::ptr::null()).and_then(|_| {
                        if key == MediaKey::VolumeUp && muted {
                            v.SetMute(false, std::ptr::null())
                        } else {
                            Ok(())
                        }
                    }),
                };
                r.map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    pub fn apply(target: &AudioTarget, key: MediaKey, step: u8) -> std::result::Result<(), String> {
        let en = enumerator().map_err(|e| e.to_string())?;
        let e = |r: Result<()>| r.map_err(|e| e.to_string());
        unsafe {
            match target {
                AudioTarget::Default => e(en.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| change_endpoint(&endpoint(&d)?, key, step))),
                AudioTarget::Mic => e(en.GetDefaultAudioEndpoint(eCapture, eConsole).and_then(|d| change_endpoint(&endpoint(&d)?, key, step))),
                AudioTarget::Device { id, name } => {
                    let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
                    match en.GetDevice(PCWSTR(wide.as_ptr())) {
                        Ok(d) => e(endpoint(&d).and_then(|v| change_endpoint(&v, key, step))),
                        Err(_) => Err(format!("the output device \"{name}\" isn't connected")),
                    }
                }
                AudioTarget::App { exe, .. } => change_app(&en, &exe.to_lowercase(), key, step),
                AudioTarget::Focused => match focused_exe() {
                    Some(exe) => change_app(&en, &exe, key, step),
                    None => Ok(()),
                },
            }
        }
    }

    pub fn level(target: &AudioTarget) -> Option<Level> {
        let en = enumerator().ok()?;
        let percent = |v: f32| (v.clamp(0.0, 1.0) * 100.0).round() as u8;
        let endpoint_level = |d: Result<IMMDevice>, name: &str| -> Option<Level> {
            let v = endpoint(&d.ok()?).ok()?;
            unsafe { Some(Level { name: name.to_string(), percent: percent(v.GetMasterVolumeLevelScalar().ok()?), muted: v.GetMute().ok()?.as_bool() }) }
        };
        let app_level = |exe: &str, name: String| -> Option<Level> {
            let (_, v) = sessions(&en).into_iter().find(|(e, _)| e == exe)?;
            unsafe { Some(Level { name, percent: percent(v.GetMasterVolume().ok()?), muted: v.GetMute().ok()?.as_bool() }) }
        };
        unsafe {
            match target {
                AudioTarget::Default => endpoint_level(en.GetDefaultAudioEndpoint(eRender, eMultimedia), "Volume"),
                AudioTarget::Mic => endpoint_level(en.GetDefaultAudioEndpoint(eCapture, eConsole), "Microphone"),
                AudioTarget::Device { id, name } => {
                    let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
                    endpoint_level(en.GetDevice(PCWSTR(wide.as_ptr())), name)
                }
                AudioTarget::App { exe, .. } => {
                    let exe = exe.to_lowercase();
                    app_level(&exe, friendly(&exe))
                }
                AudioTarget::Focused => {
                    let exe = focused_exe()?;
                    app_level(&exe, friendly(&exe))
                }
            }
        }
    }

    pub fn list() -> AudioList {
        let mut out = AudioList::default();
        let Ok(en) = enumerator() else { return out };
        let default_id = unsafe { en.GetDefaultAudioEndpoint(eRender, eMultimedia).map(|d| device_id(&d)).unwrap_or_default() };
        for d in render_devices(&en) {
            let id = device_id(&d);
            out.devices.push(AudioDevice { is_default: id == default_id, name: device_name(&d), id });
        }
        let me = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
            .unwrap_or_default();
        for (exe, _) in sessions(&en) {
            if exe != me && !out.apps.iter().any(|a| a.exe == exe) {
                out.apps.push(AudioApp { name: friendly(&exe), exe });
            }
        }
        out.apps.sort_by_key(|a| a.name.to_lowercase());
        out
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{AudioList, Level};
    use litedock_core::model::{AudioTarget, MediaKey};
    pub fn init() {}
    pub fn apply(_: &AudioTarget, _: MediaKey, _: u8) -> Result<(), String> {
        Ok(())
    }
    pub fn level(_: &AudioTarget) -> Option<Level> {
        None
    }
    pub fn list() -> AudioList {
        AudioList::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_and_names() {
        assert_eq!(stepped(0.5, MediaKey::VolumeUp, 0), 0.52);
        assert_eq!(stepped(0.5, MediaKey::VolumeDown, 10), 0.4);
        assert_eq!(stepped(0.99, MediaKey::VolumeUp, 5), 1.0);
        assert_eq!(stepped(0.01, MediaKey::VolumeDown, 5), 0.0);
        assert_eq!(friendly("spotify.exe"), "Spotify");
        assert_eq!(friendly("chrome.exe"), "Google Chrome");
    }
}
