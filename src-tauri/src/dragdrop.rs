//! Things dragged onto the editor from outside LiteDock: files, apps and shortcuts from
//! Explorer / the desktop, and links dragged out of a web browser.
//!
//! Tauri's own drop handler (wry) only accepts file paths, so a link dragged from a browser
//! (which carries a URL, not a file) was refused. On Windows LiteDock registers its own OLE
//! drop target on the editor's WebView2 windows instead (the same way wry does) and reads
//! both file paths and URLs. The editor gets them as `ld-drop` events:
//! `{ kind: "enter" | "over" | "leave" | "drop", paths, urls, x, y }` (x/y in physical
//! pixels inside the webview).

use serde::Serialize;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct DropEvent {
    pub kind: &'static str,
    pub paths: Vec<String>,
    pub urls: Vec<String>,
    pub x: i32,
    pub y: i32,
}

/// Links in a dragged text: `text/uri-list`-style lines (comments start with `#`) or a
/// plain URL. Only web links are kept.
pub fn urls_in(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let low = line.to_ascii_lowercase();
        if (low.starts_with("http://") || low.starts_with("https://")) && !line.contains(char::is_whitespace) && !out.iter().any(|u| u == line) {
            out.push(line.to_string());
        }
    }
    out
}

#[cfg(windows)]
pub use imp::{attach, detach};

#[cfg(not(windows))]
pub fn attach(_: &tauri::WebviewWindow) -> bool {
    false
}
#[cfg(not(windows))]
pub fn detach() {}

#[cfg(windows)]
mod imp {
    use super::{urls_in, DropEvent};
    use std::cell::{Cell, RefCell};
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt;
    use tauri::{Emitter, WebviewWindow};
    use windows::core::{implement, w, BOOL};
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, POINTL};
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::System::Com::{CoTaskMemFree, IDataObject, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL};
    use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::System::Ole::{
        IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop, CF_HDROP, CF_UNICODETEXT,
        DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE,
    };
    use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
    use windows::Win32::UI::Shell::{DragQueryFileW, IShellItemArray, SHCreateShellItemArrayFromDataObject, HDROP, SIGDN_FILESYSPATH};
    use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, IsChild};

    thread_local! {
        /// Top-level editor window and the child windows we registered on (main thread only).
        static REGISTERED: RefCell<Option<(HWND, Vec<HWND>)>> = const { RefCell::new(None) };
    }

    /// Replace the drop targets of the editor's WebView2 windows with LiteDock's.
    /// Must run on the main (UI) thread. Returns true when at least one was registered.
    pub fn attach(window: &WebviewWindow) -> bool {
        detach();
        let Ok(top) = window.hwnd() else { return false };
        let top = HWND(top.0);
        unsafe {
            // Already done by the UI thread normally; harmless when it was.
            let _ = OleInitialize(None);
        }
        let mut children: Vec<HWND> = Vec::new();
        unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let v = &mut *(lparam.0 as *mut Vec<HWND>);
            v.push(hwnd);
            BOOL(1)
        }
        unsafe {
            let _ = EnumChildWindows(Some(top), Some(collect), LPARAM(&mut children as *mut Vec<HWND> as isize));
        }
        let mut done = Vec::new();
        for hwnd in children {
            let target: IDropTarget = Target { app: window.clone(), hwnd, valid: Cell::new(false), effect: Cell::new(DROPEFFECT_NONE) }.into();
            unsafe {
                let _ = RevokeDragDrop(hwnd);
                if RegisterDragDrop(hwnd, &target).is_ok() {
                    done.push(hwnd);
                }
            }
        }
        let ok = !done.is_empty();
        REGISTERED.with(|r| *r.borrow_mut() = Some((top, done)));
        ok
    }

    /// Revoke the drop targets (before the editor window's children are destroyed).
    pub fn detach() {
        REGISTERED.with(|r| {
            if let Some((top, hwnds)) = r.borrow_mut().take() {
                for h in hwnds {
                    // A window WebView2 already destroyed can't be revoked (and its handle may be reused).
                    if unsafe { IsChild(top, h) }.as_bool() {
                        let _ = unsafe { RevokeDragDrop(h) };
                    }
                }
            }
        });
    }

    #[implement(IDropTarget)]
    struct Target {
        app: WebviewWindow,
        hwnd: HWND,
        /// The current drag carries files or links.
        valid: Cell<bool>,
        effect: Cell<DROPEFFECT>,
    }

    fn fmt(cf: u16) -> FORMATETC {
        FORMATETC { cfFormat: cf, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
    }

    /// The HGLOBAL of one clipboard format, passed to `f`, then released.
    unsafe fn with_global<T>(data: &IDataObject, cf: u16, f: impl FnOnce(*const c_void, usize) -> T) -> Option<T> {
        let mut medium: STGMEDIUM = data.GetData(&fmt(cf)).ok()?;
        let h = medium.u.hGlobal;
        let p = GlobalLock(h);
        let out = if p.is_null() {
            None
        } else {
            let r = f(p as *const c_void, GlobalSize(h));
            let _ = GlobalUnlock(h);
            Some(r)
        };
        ReleaseStgMedium(&mut medium);
        out
    }

    unsafe fn wide_text(data: &IDataObject, cf: u16) -> Option<String> {
        with_global(data, cf, |p, size| {
            let s = std::slice::from_raw_parts(p as *const u16, size / 2);
            let end = s.iter().position(|c| *c == 0).unwrap_or(s.len());
            String::from_utf16_lossy(&s[..end])
        })
    }

    unsafe fn ansi_text(data: &IDataObject, cf: u16) -> Option<String> {
        with_global(data, cf, |p, size| {
            let s = std::slice::from_raw_parts(p as *const u8, size);
            let end = s.iter().position(|c| *c == 0).unwrap_or(s.len());
            String::from_utf8_lossy(&s[..end]).into_owned()
        })
    }

    unsafe fn paths(data: &IDataObject) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(mut medium) = data.GetData(&fmt(CF_HDROP.0)) {
            // The HDROP is the medium's global handle itself (DragQueryFileW locks it).
            let hdrop = HDROP(medium.u.hGlobal.0);
            let n = DragQueryFileW(hdrop, u32::MAX, None);
            for i in 0..n {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                out.push(OsString::from_wide(&buf[..len]).to_string_lossy().into_owned());
            }
            ReleaseStgMedium(&mut medium);
        }
        if out.is_empty() {
            // Explorer can't build CF_HDROP for paths of 260+ characters; the shell item list has no such limit.
            if let Ok(items) = SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(data) {
                for i in 0..items.GetCount().unwrap_or(0) {
                    let Ok(item) = items.GetItemAt(i) else { continue };
                    // Fails for virtual items (e.g. a browser's link "file"), which is what we want.
                    let Ok(name) = item.GetDisplayName(SIGDN_FILESYSPATH) else { continue };
                    out.push(OsString::from_wide(name.as_wide()).to_string_lossy().into_owned());
                    CoTaskMemFree(Some(name.0 as _));
                }
            }
        }
        out
    }

    /// Links in the drag: browsers put the dragged link in "UniformResourceLocatorW"
    /// (and the ANSI "UniformResourceLocator"); plain text is used when it is just a URL.
    unsafe fn urls(data: &IDataObject) -> Vec<String> {
        let url_w = RegisterClipboardFormatW(w!("UniformResourceLocatorW")) as u16;
        let url_a = RegisterClipboardFormatW(w!("UniformResourceLocator")) as u16;
        let text = wide_text(data, url_w)
            .or_else(|| ansi_text(data, url_a))
            .or_else(|| wide_text(data, CF_UNICODETEXT.0))
            .unwrap_or_default();
        urls_in(&text)
    }

    impl Target_Impl {
        fn client(&self, pt: &POINTL) -> (i32, i32) {
            let mut p = POINT { x: pt.x, y: pt.y };
            let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
            (p.x, p.y)
        }

        fn emit(&self, kind: &'static str, paths: Vec<String>, urls: Vec<String>, pt: Option<&POINTL>) {
            let (x, y) = pt.map(|p| self.client(p)).unwrap_or((0, 0));
            let _ = self.app.emit("ld-drop", DropEvent { kind, paths, urls, x, y });
        }
    }

    #[allow(non_snake_case)]
    impl IDropTarget_Impl for Target_Impl {
        fn DragEnter(&self, pDataObj: windows::core::Ref<'_, IDataObject>, _key: MODIFIERKEYS_FLAGS, pt: &POINTL, pdwEffect: *mut DROPEFFECT) -> windows::core::Result<()> {
            self.valid.set(false);
            self.effect.set(DROPEFFECT_NONE);
            if let Some(data) = pDataObj.as_ref() {
                let (paths, urls) = unsafe { (paths(data), urls(data)) };
                if !paths.is_empty() || !urls.is_empty() {
                    self.valid.set(true);
                    // Browsers offer links as Link (and often Copy); files are copied.
                    self.effect.set(if paths.is_empty() { DROPEFFECT_LINK } else { DROPEFFECT_COPY });
                    self.emit("enter", paths, urls, Some(pt));
                }
            }
            if !pdwEffect.is_null() {
                // Use what the source allows: a browser link drag may allow only Copy, or only Link.
                let allowed = unsafe { *pdwEffect };
                let want = self.effect.get();
                let e = if want == DROPEFFECT_NONE || (allowed.0 & want.0) != 0 {
                    want
                } else if (allowed.0 & DROPEFFECT_COPY.0) != 0 {
                    DROPEFFECT_COPY
                } else if (allowed.0 & DROPEFFECT_LINK.0) != 0 {
                    DROPEFFECT_LINK
                } else {
                    allowed
                };
                self.effect.set(if self.valid.get() { e } else { DROPEFFECT_NONE });
                unsafe { *pdwEffect = self.effect.get() };
            }
            Ok(())
        }

        fn DragOver(&self, _key: MODIFIERKEYS_FLAGS, pt: &POINTL, pdwEffect: *mut DROPEFFECT) -> windows::core::Result<()> {
            if self.valid.get() {
                self.emit("over", vec![], vec![], Some(pt));
            }
            if !pdwEffect.is_null() {
                unsafe { *pdwEffect = self.effect.get() };
            }
            Ok(())
        }

        fn DragLeave(&self) -> windows::core::Result<()> {
            if self.valid.replace(false) {
                self.emit("leave", vec![], vec![], None);
            }
            Ok(())
        }

        fn Drop(&self, pDataObj: windows::core::Ref<'_, IDataObject>, _key: MODIFIERKEYS_FLAGS, pt: &POINTL, pdwEffect: *mut DROPEFFECT) -> windows::core::Result<()> {
            if self.valid.replace(false) {
                if let Some(data) = pDataObj.as_ref() {
                    let (paths, urls) = unsafe { (paths(data), urls(data)) };
                    self.emit("drop", paths, urls, Some(pt));
                }
            }
            if !pdwEffect.is_null() {
                unsafe { *pdwEffect = self.effect.get() };
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::urls_in;

    #[test]
    fn finds_links_in_dragged_text() {
        assert_eq!(urls_in("https://example.com/a?b=1"), vec!["https://example.com/a?b=1"]);
        assert_eq!(urls_in("# comment\r\nhttps://a.b/\r\nhttp://c.d\r\nhttps://a.b/\r\n"), vec!["https://a.b/", "http://c.d"]);
        assert!(urls_in("just some words https://x.y").is_empty());
        assert!(urls_in("file:///C:/x.txt").is_empty());
        assert!(urls_in("").is_empty());
    }
}
