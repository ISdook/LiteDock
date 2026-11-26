//! Running actions on Windows (hotkeys, launching, media keys) and autostart.

use litedock_core::model::{Action, Combo, MediaKey};

pub fn run(action: &Action) {
    match action {
        Action::Hotkey { combos } => {
            for c in combos {
                imp::send_combo(c);
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
        }
        Action::Open { path, args } => imp::shell_open(path, args),
        Action::Website { url } => {
            let url = if url.contains("://") { url.clone() } else { format!("https://{url}") };
            imp::shell_open(&url, "")
        }
        Action::Text { text } => imp::type_text(text),
        Action::Media { key } => imp::media(*key),
        Action::Command { command } => imp::command(command),
        _ => {}
    }
}

pub fn open_url(url: &str) {
    imp::shell_open(url, "")
}

pub fn set_autostart(enabled: bool) {
    imp::set_autostart(enabled)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn is_extended(vk: u16) -> bool {
        matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0x6F | 0x90 | 0xA3 | 0xA5 | 0xAD..=0xB7)
    }

    fn key(vk: u16, up: bool) -> INPUT {
        let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
        if is_extended(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn unicode(ch: u16, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: ch,
                    dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send(inputs: &[INPUT]) {
        if inputs.is_empty() {
            return;
        }
        unsafe {
            SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
        }
    }

    pub fn send_combo(c: &Combo) {
        let mut mods = Vec::new();
        if c.ctrl {
            mods.push(VK_CONTROL);
        }
        if c.shift {
            mods.push(VK_SHIFT);
        }
        if c.alt {
            mods.push(VK_MENU);
        }
        if c.win {
            mods.push(VK_LWIN);
        }
        let mut v: Vec<INPUT> = mods.iter().map(|m| key(*m, false)).collect();
        if c.vk != 0 {
            v.push(key(c.vk, false));
            v.push(key(c.vk, true));
        }
        v.extend(mods.iter().rev().map(|m| key(*m, true)));
        send(&v);
    }

    pub fn media(k: MediaKey) {
        let vk = match k {
            MediaKey::PlayPause => VK_MEDIA_PLAY_PAUSE,
            MediaKey::Next => VK_MEDIA_NEXT_TRACK,
            MediaKey::Prev => VK_MEDIA_PREV_TRACK,
            MediaKey::Stop => VK_MEDIA_STOP,
            MediaKey::VolumeUp => VK_VOLUME_UP,
            MediaKey::VolumeDown => VK_VOLUME_DOWN,
            MediaKey::Mute => VK_VOLUME_MUTE,
        };
        send(&[key(vk, false), key(vk, true)]);
    }

    pub fn type_text(text: &str) {
        let mut v = Vec::new();
        for ch in text.encode_utf16() {
            if ch == '\n' as u16 {
                v.push(key(VK_RETURN, false));
                v.push(key(VK_RETURN, true));
            } else {
                v.push(unicode(ch, false));
                v.push(unicode(ch, true));
            }
        }
        send(&v);
    }

    pub fn shell_open(target: &str, args: &str) {
        let target = target.trim().trim_matches('"');
        if target.is_empty() {
            return;
        }
        let file = wide(target);
        let params = wide(args);
        let verb = wide("open");
        // Start in the program's own folder (games often need that).
        let dir = std::path::Path::new(target)
            .parent()
            .filter(|p| p.is_dir())
            .map(|p| wide(&p.to_string_lossy()));
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                if args.is_empty() { std::ptr::null() } else { params.as_ptr() },
                dir.as_ref().map(|d| d.as_ptr()).unwrap_or(std::ptr::null()),
                SW_SHOWNORMAL,
            );
        }
    }

    pub fn command(cmd: &str) {
        let _ = std::process::Command::new("cmd").args(["/C", cmd]).creation_flags(CREATE_NO_WINDOW).spawn();
    }

    pub fn set_autostart(enabled: bool) {
        use winreg::enums::HKEY_CURRENT_USER;
        let Ok((run, _)) = winreg::RegKey::predef(HKEY_CURRENT_USER).create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run") else {
            return;
        };
        if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let _ = run.set_value("LiteDock", &format!("\"{}\" --hidden", exe.display()));
            }
        } else {
            let _ = run.delete_value("LiteDock");
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn send_combo(_: &Combo) {}
    pub fn media(_: MediaKey) {}
    pub fn type_text(_: &str) {}
    pub fn shell_open(t: &str, _: &str) {
        let _ = std::process::Command::new("xdg-open").arg(t).spawn();
    }
    pub fn command(c: &str) {
        let _ = std::process::Command::new("sh").args(["-c", c]).spawn();
    }
    pub fn set_autostart(_: bool) {}
}
