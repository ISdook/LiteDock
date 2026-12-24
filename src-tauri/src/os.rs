//! Running actions on Windows (hotkeys, launching, media keys) and autostart.

use litedock_core::model::{Action, Combo, MediaKey};

pub fn run(action: &Action) {
    if let Action::Open { path, .. } = action {
        if path.trim().is_empty() {
            return;
        }
    }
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
        // Volume of an app / device / the mic, or in other steps than Windows' 2 %: Core Audio.
        Action::Media { key, target, step } if key.is_volume() && (!target.is_default() || *step != 0) => crate::audio::run(target, *key, *step),
        Action::Media { key, .. } => imp::media(*key),
        Action::Command { command } => imp::command(command),
        Action::Scroll { delta, horizontal } => imp::scroll(*delta, *horizontal),
        _ => {}
    }
}

/// Local date and time: (year, month, day, hour, minute, second).
pub fn local_time() -> (u16, u8, u8, u8, u8, u8) {
    #[cfg(windows)]
    unsafe {
        let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        (t.wYear, t.wMonth as u8, t.wDay as u8, t.wHour as u8, t.wMinute as u8, t.wSecond as u8)
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let (h, m, s) = ((secs / 3600 % 24) as u8, (secs / 60 % 60) as u8, (secs % 60) as u8);
        (2026, 1, 1, h, m, s)
    }
}

pub fn open_url(url: &str) {
    imp::shell_open(url, "")
}

pub fn set_autostart(enabled: bool) {
    imp::set_autostart(enabled)
}

/// The startup entry `value` (`"C:\…\LiteDock.exe" --hidden`) starts the program `exe`.
/// A portable copy must not remove the entry of the installed LiteDock.
#[cfg_attr(not(windows), allow(dead_code))]
fn autostart_is_for(value: &str, exe: &str) -> bool {
    let program = match value.trim().strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(""),
        None => value.trim(),
    };
    program.to_lowercase() == exe.to_lowercase()
}

/// LiteDock runs as administrator.
pub fn is_elevated() -> bool {
    imp::is_elevated()
}

/// The program in front runs as administrator and LiteDock doesn't, so Windows blocks
/// the keys LiteDock would send it. Returns the program's file name.
pub fn foreground_blocks_input() -> Option<String> {
    imp::foreground_blocks_input()
}

/// Start LiteDock again as administrator (Windows asks the user). False if that didn't happen.
pub fn restart_elevated() -> bool {
    imp::restart_elevated()
}

/// `--wait <pid>`: a copy started by a running LiteDock (an update, "Restart as administrator") first lets that
/// one quit, because only one LiteDock runs at a time.
pub const WAIT_ARG: &str = "--wait";
pub fn wait_for_previous() {
    let mut args = std::env::args().skip_while(|a| a != WAIT_ARG).skip(1);
    if let Some(pid) = args.next().and_then(|a| a.parse().ok()) {
        imp::wait_for_exit(pid, 15_000);
    }
}

/// Lower-case names of running executables (e.g. "discord.exe").
pub fn running_processes() -> std::collections::HashSet<String> {
    imp::running_processes()
}

/// What dropping a file/app on a key should do.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DropEntry {
    pub title: String,
    pub action: Action,
    /// Icon (PNG) to import, if one could be extracted.
    #[serde(skip)]
    pub icon: Option<image::RgbaImage>,
}

/// Turn a dropped path (.exe, .lnk, .url, folder, document) into an action + icon.
pub fn drop_entry(path: &str) -> DropEntry {
    let p = std::path::Path::new(path);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "url" {
        let url = std::fs::read_to_string(p)
            .ok()
            .and_then(|t| t.lines().find_map(|l| l.strip_prefix("URL=").map(|u| u.trim().to_string())))
            .unwrap_or_default();
        return DropEntry { title: stem, action: Action::Website { url }, icon: None };
    }
    let (target, args, icon_src) = if ext == "lnk" { imp::resolve_shortcut(path).unwrap_or((path.to_string(), String::new(), None)) } else { (path.to_string(), String::new(), None) };
    let icon = icon_src.and_then(|(f, i)| imp::extract_icon(&f, i)).or_else(|| imp::extract_icon(&target, 0)).or_else(|| imp::associated_icon(path));
    // Keep the shortcut itself as the thing to open: it carries arguments and working folder.
    let _ = args;
    DropEntry { title: stem, action: Action::Open { path: path.to_string(), args: String::new() }, icon }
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

    /// The hardware scan code of a key (and whether it has the E0 "extended" prefix), as a
    /// real keyboard sends it. Games and emulators that read DirectInput / raw input only
    /// look at scan codes, so keys sent as just a virtual-key code don't reach them.
    /// None = this key has no plain scan code (media keys, Pause, Print Screen…).
    fn scan_of(vk: u16) -> Option<(u16, bool)> {
        if matches!(vk, 0x00..=0x07 | 0x13 | 0x2C | 0xA6..=0xB7 | 0xFF) {
            return None;
        }
        let ex = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX) };
        let scan = (ex & 0xFF) as u16;
        if scan == 0 || ex >> 8 == 0xE1 {
            return None;
        }
        let extended = ex >> 8 == 0xE0 || is_extended(vk);
        // Only use it if it maps back to the same key on the current keyboard layout.
        let code = if extended { 0xE000 | scan as u32 } else { scan as u32 };
        let back = unsafe { MapVirtualKeyW(code, MAPVK_VSC_TO_VK_EX) } as u16;
        let same = back == vk
            || match vk {
                0x10 => matches!(back, 0xA0 | 0xA1), // Shift → left / right Shift
                0x11 => matches!(back, 0xA2 | 0xA3), // Ctrl
                0x12 => matches!(back, 0xA4 | 0xA5), // Alt
                _ => false,
            };
        same.then_some((scan, extended))
    }

    fn key(vk: u16, up: bool) -> INPUT {
        let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
        let scan = match scan_of(vk) {
            Some((scan, extended)) => {
                flags |= KEYEVENTF_SCANCODE;
                if extended {
                    // Insert / Delete / Home / End / Page Up / Page Down / arrows: without this
                    // flag games see the number-pad keys (Num0, Num., Num7…) instead.
                    flags |= KEYEVENTF_EXTENDEDKEY;
                }
                scan
            }
            None => {
                if is_extended(vk) {
                    flags |= KEYEVENTF_EXTENDEDKEY;
                }
                unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16 }
            }
        };
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 },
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

    /// One shortcut at a time, so fast knob turns can't mix up each other's key presses.
    static SENDING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    /// How long a key stays down. Games read the keyboard once per frame, so a press that
    /// goes down and up in the same instant is often missed; a real key press is ~30–100 ms.
    const HOLD: std::time::Duration = std::time::Duration::from_millis(30);
    /// Pause between the modifiers (Ctrl, Shift…) and the key, for games that check them separately.
    const GAP: std::time::Duration = std::time::Duration::from_millis(12);

    pub fn send_combo(c: &Combo) {
        let _one_at_a_time = SENDING.lock().unwrap_or_else(|e| e.into_inner());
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
        if !mods.is_empty() {
            send(&mods.iter().map(|m| key(*m, false)).collect::<Vec<_>>());
            std::thread::sleep(GAP);
        }
        if c.vk != 0 {
            send(&[key(c.vk, false)]);
            std::thread::sleep(HOLD);
            send(&[key(c.vk, true)]);
        } else {
            std::thread::sleep(HOLD); // modifiers only, e.g. the Windows key on its own
        }
        if !mods.is_empty() {
            std::thread::sleep(GAP);
            send(&mods.iter().rev().map(|m| key(*m, true)).collect::<Vec<_>>());
        }
    }

    fn elevated(process: windows_sys::Win32::Foundation::HANDLE) -> Option<bool> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
        use windows_sys::Win32::System::Threading::OpenProcessToken;
        unsafe {
            let mut token = std::ptr::null_mut();
            if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
                return None;
            }
            let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut len = 0u32;
            let ok = GetTokenInformation(token, TokenElevation, &mut e as *mut _ as *mut _, std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut len);
            CloseHandle(token);
            (ok != 0).then_some(e.TokenIsElevated != 0)
        }
    }

    /// LiteDock itself runs as administrator.
    pub fn is_elevated() -> bool {
        elevated(unsafe { windows_sys::Win32::System::Threading::GetCurrentProcess() }).unwrap_or(false)
    }

    /// The window in front belongs to a program running as administrator (many games and
    /// their anti-cheat do) while LiteDock doesn't: Windows then silently throws away the
    /// keys LiteDock sends. Returns that program's file name.
    pub fn foreground_blocks_input() -> Option<String> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        if is_elevated() {
            return None;
        }
        unsafe {
            let w = GetForegroundWindow();
            if w.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(w, &mut pid);
            if pid == 0 || pid == GetCurrentProcessId() {
                return None;
            }
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if p.is_null() {
                return None;
            }
            // A normal program can't read an administrator program's token, so "can't" counts as elevated.
            let up = elevated(p).unwrap_or(true);
            let mut buf = [0u16; 520];
            let mut n = buf.len() as u32;
            let name = if QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut n) != 0 {
                let full = String::from_utf16_lossy(&buf[..n as usize]);
                full.rsplit(['\\', '/']).next().unwrap_or(&full).to_string()
            } else {
                format!("process {pid}")
            };
            CloseHandle(p);
            up.then_some(name)
        }
    }

    /// Start LiteDock again as administrator (Windows asks first). False if the user said no.
    pub fn restart_elevated() -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        // The new copy waits for this one to quit (--wait), then opens its window.
        let args = format!("--show {WAIT_ARG} {}", std::process::id());
        let r = unsafe {
            ShellExecuteW(std::ptr::null_mut(), wide("runas").as_ptr(), wide(&exe.to_string_lossy()).as_ptr(), wide(&args).as_ptr(), std::ptr::null(), SW_SHOWNORMAL)
        };
        r as isize > 32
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

    /// Turn the mouse wheel by `notches` (positive = down, or right when `horizontal`).
    pub fn scroll(notches: i32, horizontal: bool) {
        const WHEEL_DELTA: i32 = 120;
        let n = notches.clamp(-50, 50);
        if n == 0 {
            return;
        }
        // Windows: a positive vertical wheel value scrolls up, a positive horizontal one scrolls right.
        let data = if horizontal { n * WHEEL_DELTA } else { -n * WHEEL_DELTA };
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: data as u32,
                    dwFlags: if horizontal { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        send(&[input]);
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

    pub fn running_processes() -> std::collections::HashSet<String> {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
        let mut out = std::collections::HashSet::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut e) != 0;
            while ok {
                let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                out.insert(String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase());
                ok = Process32NextW(snap, &mut e) != 0;
            }
            CloseHandle(snap);
        }
        out
    }

    /// 256 px icon from an .exe/.dll/.ico.
    pub fn extract_icon(file: &str, index: i32) -> Option<image::RgbaImage> {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let w = wide(file);
        for size in [256, 128, 64, 48, 32] {
            let mut hicon: HICON = std::ptr::null_mut();
            let mut id = 0u32;
            let n = unsafe { PrivateExtractIconsW(w.as_ptr(), index, size, size, &mut hicon, &mut id, 1, 0) };
            if n == 0 || n == u32::MAX || hicon.is_null() {
                continue;
            }
            let img = unsafe { icon_image(hicon) };
            if img.is_some() {
                return img;
            }
        }
        None
    }

    /// The picture of an icon handle; the icon is freed.
    unsafe fn icon_image(hicon: windows_sys::Win32::UI::WindowsAndMessaging::HICON) -> Option<image::RgbaImage> {
        use windows_sys::Win32::Graphics::Gdi::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let mut info: ICONINFO = std::mem::zeroed();
        let mut img = None;
        if GetIconInfo(hicon, &mut info) != 0 && !info.hbmColor.is_null() {
            let mut bm: BITMAP = std::mem::zeroed();
            GetObjectW(info.hbmColor, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _);
            let (bw, bh) = (bm.bmWidth.max(1) as u32, bm.bmHeight.max(1) as u32);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = bw as i32;
            bi.bmiHeader.biHeight = -(bh as i32);
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;
            let mut buf = vec![0u8; (bw * bh * 4) as usize];
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let lines = GetDIBits(dc, info.hbmColor, 0, bh, buf.as_mut_ptr() as *mut _, &mut bi, DIB_RGB_COLORS);
            DeleteDC(dc);
            if lines > 0 {
                for px in buf.chunks_mut(4) {
                    px.swap(0, 2);
                }
                if buf.chunks(4).all(|p| p[3] == 0) {
                    for px in buf.chunks_mut(4) {
                        px[3] = 255;
                    }
                }
                img = image::RgbaImage::from_raw(bw, bh, buf);
            }
        }
        if !info.hbmColor.is_null() {
            DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_null() {
            DeleteObject(info.hbmMask);
        }
        DestroyIcon(hicon);
        img
    }

    /// Waits until a process has quit, at most `ms` milliseconds.
    pub fn wait_for_exit(pid: u32, ms: u32) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        unsafe {
            let p = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !p.is_null() {
                WaitForSingleObject(p, ms);
                CloseHandle(p);
            }
        }
    }

    /// COM for the current thread while the value lives.
    struct Com(bool);
    impl Com {
        fn start() -> Com {
            use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
            // Fails when the thread already uses COM the other way, which is fine too.
            Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
        }
    }
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                unsafe { windows::Win32::System::Com::CoUninitialize() }
            }
        }
    }

    /// (target, arguments, icon file + index) of a .lnk shortcut.
    pub fn resolve_shortcut(lnk: &str) -> Option<(String, String, Option<(String, i32)>)> {
        use windows::core::{Interface, HSTRING};
        use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).trim().to_string();
        let _com = Com::start();
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(lnk), STGM_READ).ok()?;
            let (mut target, mut args, mut icon, mut index) = ([0u16; 1024], [0u16; 1024], [0u16; 1024], 0i32);
            let _ = link.GetPath(&mut target, std::ptr::null_mut(), 0);
            let _ = link.GetArguments(&mut args);
            let _ = link.GetIconLocation(&mut icon, &mut index);
            let (target, icon) = (text(&target), text(&icon));
            let icon = std::env::var("SystemRoot").map(|r| icon.replace("%SystemRoot%", &r)).unwrap_or(icon);
            Some((if target.is_empty() { lnk.to_string() } else { target }, text(&args), (!icon.is_empty()).then_some((icon, index))))
        }
    }

    /// Small (32 px) icon Windows associates with any file type.
    pub fn associated_icon(path: &str) -> Option<image::RgbaImage> {
        use windows_sys::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
        let _com = Com::start();
        unsafe {
            let mut info: SHFILEINFOW = std::mem::zeroed();
            let ok = SHGetFileInfoW(wide(path).as_ptr(), 0, &mut info, std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
            if ok == 0 || info.hIcon.is_null() {
                return None;
            }
            icon_image(info.hIcon)
        }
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
        } else if let (Ok(value), Ok(exe)) = (run.get_value::<String, _>("LiteDock"), std::env::current_exe()) {
            if super::autostart_is_for(&value, &exe.to_string_lossy()) {
                let _ = run.delete_value("LiteDock");
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn send_combo(_: &Combo) {}
    pub fn media(_: MediaKey) {}
    pub fn type_text(_: &str) {}
    pub fn scroll(_: i32, _: bool) {}
    pub fn shell_open(t: &str, _: &str) {
        let _ = std::process::Command::new("xdg-open").arg(t).spawn();
    }
    pub fn command(c: &str) {
        let _ = std::process::Command::new("sh").args(["-c", c]).spawn();
    }
    pub fn set_autostart(_: bool) {}
    pub fn is_elevated() -> bool {
        false
    }
    pub fn foreground_blocks_input() -> Option<String> {
        None
    }
    pub fn restart_elevated() -> bool {
        false
    }
    pub fn wait_for_exit(_: u32, _: u32) {}
    pub fn running_processes() -> std::collections::HashSet<String> {
        Default::default()
    }
    pub fn resolve_shortcut(_: &str) -> Option<(String, String, Option<(String, i32)>)> {
        None
    }
    pub fn extract_icon(_: &str, _: i32) -> Option<image::RgbaImage> {
        None
    }
    pub fn associated_icon(_: &str) -> Option<image::RgbaImage> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::autostart_is_for;

    #[test]
    fn autostart_entry_belongs_to_one_copy() {
        let installed = r"C:\Users\me\AppData\Local\LiteDock\LiteDock.exe";
        let entry = format!("\"{installed}\" --hidden");
        assert!(autostart_is_for(&entry, installed));
        assert!(autostart_is_for(&entry, &installed.to_uppercase()));
        assert!(!autostart_is_for(&entry, r"C:\Users\me\Desktop\LiteDock test\LiteDock.exe"));
        assert!(!autostart_is_for("", installed));
    }

    #[cfg(windows)]
    #[test]
    fn reads_shortcuts_and_file_icons() {
        use windows::core::{Interface, HSTRING};
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        let dir = std::env::temp_dir().join(format!("litedock-lnk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (lnk, txt) = (dir.join("Käyttö.lnk"), dir.join("note.txt"));
        std::fs::write(&txt, "x").unwrap();
        let root = std::env::var("SystemRoot").unwrap();
        let exe = format!(r"{root}\System32\notepad.exe");
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&HSTRING::from(&exe)).unwrap();
            link.SetArguments(&HSTRING::from("/p a.txt")).unwrap();
            link.SetIconLocation(&HSTRING::from(r"%SystemRoot%\System32\shell32.dll"), 3).unwrap();
            link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(lnk.as_os_str()), true).unwrap();
        }
        let (target, args, icon) = super::imp::resolve_shortcut(&lnk.to_string_lossy()).unwrap();
        assert!(target.eq_ignore_ascii_case(&exe), "{target}");
        assert_eq!(args, "/p a.txt");
        let (file, index) = icon.unwrap();
        assert!(file.eq_ignore_ascii_case(&format!(r"{root}\System32\shell32.dll")), "{file}");
        assert_eq!(index, 3);
        assert!(super::imp::extract_icon(&file, index).is_some());
        assert!(super::imp::associated_icon(&txt.to_string_lossy()).is_some());
        assert!(super::imp::resolve_shortcut(&dir.join("missing.lnk").to_string_lossy()).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
