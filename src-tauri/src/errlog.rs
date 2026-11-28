//! `errors.log` in the data folder: errors and crashes, so problems can be found after the fact.
//!
//! - Rust panics (any thread). Release builds use `panic = "abort"`, so a panic is a crash.
//! - Windows crashes outside Rust (access violations in a DLL etc.) via an unhandled-exception filter.
//! - Errors reported by the editor / tray pages (`log_error` command), plugins that stop
//!   unexpectedly (with the end of their error output), failed updates, plugin installs, ...
//!
//! A crash also leaves `crashed.txt`, so the editor can say "LiteDock closed unexpectedly"
//! next time; it stays until the user dismisses that notice.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

pub const FILE: &str = "errors.log";
const OLD: &str = "errors.old.log";
const CRASH_MARK: &str = "crashed.txt";
/// The log is moved to `errors.old.log` when it grows past this.
const MAX_BYTES: u64 = 1024 * 1024;
const MAX_MSG: usize = 8000;

static DIR: OnceLock<PathBuf> = OnceLock::new();
static LOCK: Mutex<Last> = Mutex::new(Last { key: String::new(), at: None, repeats: 0 });
static HEADER: AtomicBool = AtomicBool::new(false);
static STARTED: OnceLock<String> = OnceLock::new();

/// The last message written, to fold quick repeats (an error in a loop) into one line.
struct Last {
    key: String,
    at: Option<Instant>,
    repeats: u32,
}

/// Call once at startup, before anything else can fail.
pub fn init(data: &Path) {
    let _ = std::fs::create_dir_all(data);
    let _ = DIR.set(data.to_path_buf());
    let _ = STARTED.set(stamp());
    install_panic_hook();
    #[cfg(windows)]
    native::install();
}

pub fn error(source: &str, msg: &str) {
    write("ERROR", source, msg);
}

pub fn warn(source: &str, msg: &str) {
    write("WARN", source, msg);
}

pub fn write(level: &str, source: &str, msg: &str) {
    // Never block on the lock forever: a crash while writing must still get logged.
    let mut guard = match LOCK.try_lock() {
        Ok(g) => Some(g),
        Err(std::sync::TryLockError::Poisoned(p)) => Some(p.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => {
            if level == "CRASH" {
                None
            } else {
                Some(LOCK.lock().unwrap_or_else(|p| p.into_inner()))
            }
        }
    };
    let Some(dir) = DIR.get() else {
        eprintln!("[{level}] {source}: {msg}");
        return;
    };
    let msg = clip(msg.trim_end(), MAX_MSG);
    let key = format!("{level}|{source}|{msg}");
    if let Some(last) = guard.as_deref_mut() {
        let recent = last.at.map(|t| t.elapsed().as_secs() < 30).unwrap_or(false);
        if recent && last.key == key && level != "CRASH" {
            last.repeats += 1;
            last.at = Some(Instant::now());
            return;
        }
    }
    let file = dir.join(FILE);
    rotate(dir, &file);
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) else { return };
    if !HEADER.swap(true, Ordering::AcqRel) {
        let kind = if crate::updater::portable_dir().is_some() { "portable" } else { "installed" };
        let started = STARTED.get().cloned().unwrap_or_default();
        let _ = writeln!(f, "\n=== LiteDock {} ({kind}) — started {started} ===", crate::updater::CURRENT);
    }
    if let Some(last) = guard.as_deref_mut() {
        if last.repeats > 0 {
            let _ = writeln!(f, "{} (previous message repeated {} more time(s))", stamp(), last.repeats);
        }
        last.key = key;
        last.at = Some(Instant::now());
        last.repeats = 0;
    }
    // Continuation lines are indented so every entry starts with a time stamp.
    let _ = writeln!(f, "{} [{level}] {source}: {}", stamp(), msg.replace("\r\n", "\n").replace('\n', "\n    "));
}

fn rotate(dir: &Path, file: &Path) {
    if std::fs::metadata(file).map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
        let old = dir.join(OLD);
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(file, &old);
    }
}

fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}… ({} more bytes)", &s[..end], s.len() - end)
}

fn stamp() -> String {
    let (y, mo, d, h, mi, s) = crate::os::local_time();
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
}

// ---------------------------------------------------------------- crashes

fn crashed(summary: &str) {
    write("CRASH", "crash", summary);
    if let Some(dir) = DIR.get() {
        let _ = std::fs::write(dir.join(CRASH_MARK), format!("{}\n{}", stamp(), clip(summary, 2000)));
    }
}

fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed").to_string();
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(no message)".into());
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_else(|| "unknown place".into());
        #[allow(unused_mut)]
        let mut msg = format!("LiteDock {} stopped: panic in thread '{name}' at {at}: {what}", crate::updater::CURRENT);
        // Release builds are stripped, so a backtrace would only be "<unknown>" lines.
        #[cfg(debug_assertions)]
        {
            msg.push('\n');
            msg.push_str(&std::backtrace::Backtrace::force_capture().to_string());
        }
        crashed(&msg);
        prev(info);
    }));
}

/// The last crash, until the user dismisses the notice: (when, what).
pub fn last_crash() -> Option<(String, String)> {
    let text = std::fs::read_to_string(DIR.get()?.join(CRASH_MARK)).ok()?;
    let (when, what) = text.split_once('\n').unwrap_or((text.as_str(), ""));
    Some((when.trim().to_string(), what.trim().to_string()))
}

pub fn crash_seen() {
    if let Some(dir) = DIR.get() {
        let _ = std::fs::remove_file(dir.join(CRASH_MARK));
    }
}

/// Delete the error log (and the older one).
pub fn clear() {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(dir) = DIR.get() {
        let _ = std::fs::remove_file(dir.join(FILE));
        let _ = std::fs::remove_file(dir.join(OLD));
        let _ = std::fs::remove_file(dir.join(CRASH_MARK));
    }
    HEADER.store(false, Ordering::Release);
}

#[cfg(windows)]
mod native {
    use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, EXCEPTION_STACK_OVERFLOW};
    use windows_sys::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS};
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    };

    pub fn install() {
        unsafe {
            SetUnhandledExceptionFilter(Some(filter));
        }
    }

    /// Which exe/DLL an address belongs to, with the offset inside it.
    unsafe fn module_of(addr: usize) -> String {
        let mut module = std::ptr::null_mut();
        let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        if GetModuleHandleExW(flags, addr as *const u16, &mut module) == 0 || module.is_null() {
            return format!("0x{addr:x}");
        }
        let mut buf = [0u16; 520];
        let n = GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) as usize;
        let path = String::from_utf16_lossy(&buf[..n]);
        let name = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
        format!("{name}+0x{:x}", addr - module as usize)
    }

    unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
        let mut code = 0u32;
        let mut place = String::from("unknown address");
        let mut detail = String::new();
        if !info.is_null() && !(*info).ExceptionRecord.is_null() {
            let rec = &*(*info).ExceptionRecord;
            code = rec.ExceptionCode as u32;
            place = module_of(rec.ExceptionAddress as usize);
            if rec.ExceptionCode == EXCEPTION_ACCESS_VIOLATION && rec.NumberParameters >= 2 {
                let op = match rec.ExceptionInformation[0] {
                    0 => "reading",
                    1 => "writing",
                    _ => "running",
                };
                detail = format!(" (access violation {op} 0x{:x})", rec.ExceptionInformation[1]);
            } else if rec.ExceptionCode == EXCEPTION_STACK_OVERFLOW {
                detail = " (stack overflow)".into();
            }
        }
        super::crashed(&format!("LiteDock {} stopped: Windows exception 0x{code:08x}{detail} in {place}", crate::updater::CURRENT));
        0 // EXCEPTION_CONTINUE_SEARCH: let Windows finish (Windows Error Reporting etc.).
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn clip_keeps_char_boundaries() {
        let s = "ééééé";
        let c = super::clip(s, 3);
        assert!(c.starts_with('é'));
        assert!(c.contains("more bytes"));
        assert_eq!(super::clip("short", 10), "short");
    }

    #[test]
    fn logs_errors_repeats_and_panics() {
        let dir = std::env::temp_dir().join(format!("litedock-errlog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        super::init(&dir);
        super::error("test", "first line\nsecond line");
        super::error("test", "same");
        super::error("test", "same");
        super::error("test", "same");
        super::warn("test", "other");
        let _ = std::thread::Builder::new().name("boom".into()).spawn(|| panic!("kaboom")).unwrap().join();
        let log = std::fs::read_to_string(dir.join(super::FILE)).unwrap();
        assert!(log.contains("=== LiteDock "), "{log}");
        assert!(log.contains("[ERROR] test: first line\n    second line"), "{log}");
        assert_eq!(log.matches("[ERROR] test: same").count(), 1, "{log}");
        assert!(log.contains("repeated 2 more time(s)"), "{log}");
        assert!(log.contains("[CRASH] crash: LiteDock") && log.contains("thread 'boom'") && log.contains("kaboom"), "{log}");
        let (_, what) = super::last_crash().expect("crash marker");
        assert!(what.contains("kaboom"));
        super::crash_seen();
        assert!(super::last_crash().is_none());
        super::clear();
        assert!(!dir.join(super::FILE).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
