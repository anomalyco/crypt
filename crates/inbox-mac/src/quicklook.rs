//! Quick Look: the system's preview panel over a message's files (the reader's picture
//! previews and Space on a file row). The panel is AppKit's shared `QLPreviewPanel`; this
//! module is its controller, data source and delegate. The app's own NSApplication answers
//! `acceptsPreviewPanelControl:` (added to its class here, once), so the panel finds its
//! controller at the end of the window's responder chain whichever view has the keys, and the
//! keys go back to the window when the panel closes. Main thread only.

use std::path::{Path, PathBuf};

/// What `quick_look` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickLook {
    /// The panel shows the files (those it may show).
    Shown,
    /// The pressed file is a kind the panel would render with a web view (or isn't one it draws
    /// without loading anything): nothing is shown, and the caller must not open it either way
    /// the system would (an internet shortcut follows its address).
    Refused,
    /// No panel here (not a Mac, not the main thread, no files): the caller decides.
    Unavailable,
}

/// The kinds Quick Look's system viewers draw without loading anything: documents, plain
/// pictures, plain text, sound and video. The reader's rule (apps/desktop/src/mail/files.rs,
/// `LOOKABLE`), kept here too so no caller can hand the panel anything else.
const LOOKABLE: [&str; 24] = ["pdf", "png", "jpg", "jpeg", "gif", "webp", "heic", "heif", "tif", "tiff", "bmp", "txt", "text", "log", "md", "csv", "mp3", "m4a", "aac", "wav", "mp4", "mov", "m4v", "aiff"];

/// Whether the panel may be handed `path`: its actual name's extension is one it draws safely,
/// and its first bytes aren't web content (a web page, SVG or XML named .txt or .png).
pub fn quick_look_safe(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let ext = name.rsplit_once('.').map(|(_, e)| e.trim().to_owned()).unwrap_or_default();
    if !LOOKABLE.contains(&ext.as_str()) {
        return false;
    }
    let mut head = [0u8; 1024];
    let n = match std::fs::File::open(path).and_then(|mut f| std::io::Read::read(&mut f, &mut head)) {
        Ok(n) => n,
        Err(_) => return false,
    };
    let text = String::from_utf8_lossy(&head[..n]).trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n']).to_ascii_lowercase();
    let web = ["<!doctype html", "<html", "<svg", "<?xml", "<head", "<body", "<!--", "<script", "<iframe", "<meta", "<link", "<img", "<style"].iter().any(|w| text.starts_with(w)) || text.contains("<html") || text.contains("<svg");
    !web
}

/// Shows Quick Look over `files` (local paths, in the message's order), starting at `at`,
/// zooming from `from`: the pressed row's or preview's rectangle in the app's window, in points
/// from its content's top left (`[x, y, w, h]`); None means no zoom. The panel's own keys step
/// between the files (the arrows) and close it (Space, Escape). Called again while it's up, it
/// shows the new list at the new index; called again for the same file while it's up, it closes
/// (Space on the row toggles it, as in the Finder). False where there's no panel (not a Mac, not
/// the main thread, no files): the caller opens the file instead.
///
/// The panel is never handed a file `quick_look_safe` refuses: those are left out of the list,
/// and when the pressed one is among them nothing is shown (`QuickLook::Refused`).
pub fn quick_look(files: &[PathBuf], at: usize, from: Option<[f32; 4]>) -> QuickLook {
    let Some(pressed) = files.get(at) else { return QuickLook::Unavailable };
    if !quick_look_safe(pressed) {
        if std::env::var_os("INBOX_METRICS").is_some() {
            eprintln!("inbox: quick look refused {}: not a kind it draws without loading anything", pressed.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        }
        return QuickLook::Refused;
    }
    let safe: Vec<PathBuf> = files.iter().filter(|f| quick_look_safe(f)).cloned().collect();
    let at = safe.iter().position(|f| f == pressed).unwrap_or(0);
    let files = safe.as_slice();
    #[cfg(target_os = "macos")]
    {
        let shown = mac::show(files, at, from);
        if std::env::var_os("INBOX_METRICS").is_some() {
            eprintln!("inbox: quick look over {} files at {} from {from:?}: {}", files.len(), at + 1, if shown { mac::report() } else { "no panel".to_owned() });
        }
        if shown { QuickLook::Shown } else { QuickLook::Unavailable }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (files, at, from);
        QuickLook::Unavailable
    }
}

/// Whether the Quick Look panel is on screen.
pub fn quick_look_shown() -> bool {
    #[cfg(target_os = "macos")]
    return mac::shown();
    #[cfg(not(target_os = "macos"))]
    false
}

/// Closes the Quick Look panel if it's up.
pub fn quick_look_close() {
    #[cfg(target_os = "macos")]
    mac::close();
}

/// For tests: the panel as AppKit has it, in one line (shown or not, its controller, whether its
/// data source and delegate are this module's, the item count and current item the data source
/// gives, the zoom rectangle on screen, and the app's visible windows).
pub fn quick_look_report() -> String {
    #[cfg(target_os = "macos")]
    return mac::report();
    #[cfg(not(target_os = "macos"))]
    String::from("no panel here")
}

/// For tests: hands the panel a key press, as if typed while it has the keys: "right", "left",
/// "space" or "escape".
pub fn quick_look_key_for_test(key: &str) {
    #[cfg(target_os = "macos")]
    mac::key(key);
    #[cfg(not(target_os = "macos"))]
    let _ = key;
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac {
    use std::ffi::{CStr, CString, c_char};
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use objc2::runtime::{AnyClass, AnyObject, Bool, Sel};
    use objc2::{class, msg_send, sel};

    type Id = *mut AnyObject;

    // QLPreviewPanel lives in Quartz's QuickLookUI.
    #[link(name = "Quartz", kind = "framework")]
    unsafe extern "C" {}

    /// NSRect, as AppKit takes and returns it.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    struct Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }
    // SAFETY: the layout of CGRect: a CGPoint and a CGSize of two doubles each.
    unsafe impl objc2::Encode for Rect {
        const ENCODING: objc2::Encoding = objc2::Encoding::Struct(
            "CGRect",
            &[objc2::Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]), objc2::Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING])],
        );
    }

    /// NSPoint.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: f64,
        y: f64,
    }
    // SAFETY: the layout of CGPoint: two doubles.
    unsafe impl objc2::Encode for Point {
        const ENCODING: objc2::Encoding = objc2::Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
    }

    /// What the panel shows: the files, the one first shown, and the zoom rectangle.
    struct Shown {
        files: Vec<PathBuf>,
        at: usize,
        from: Option<[f32; 4]>,
    }
    static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
    /// The data source and delegate object (kept for the life of the process: AppKit doesn't
    /// retain either).
    static CONTROLLER: Mutex<usize> = Mutex::new(0);
    static INSTALLED: AtomicBool = AtomicBool::new(false);

    fn main_thread() -> bool {
        // SAFETY: a class method readable from any thread.
        unsafe { msg_send![class!(NSThread), isMainThread] }
    }

    fn app() -> Id {
        // SAFETY: NSApplication's shared instance.
        unsafe { msg_send![class!(NSApplication), sharedApplication] }
    }

    fn nil() -> Id {
        std::ptr::null_mut()
    }

    /// An autoreleased NSString, or nil for a string with a NUL in it.
    fn ns(s: &str) -> Id {
        let Ok(c) = CString::new(s) else { return nil() };
        // SAFETY: a valid NUL-terminated UTF-8 C string, copied by NSString.
        unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] }
    }

    fn text(s: Id) -> String {
        if s.is_null() {
            return String::new();
        }
        // SAFETY: a live NSString; its UTF-8 bytes are copied before the string can go.
        unsafe {
            let utf8: *const c_char = msg_send![s, UTF8String];
            if utf8.is_null() { String::new() } else { CStr::from_ptr(utf8).to_string_lossy().into_owned() }
        }
    }

    /// An autoreleased file URL.
    fn file_url(p: &Path) -> Id {
        let s = ns(&p.to_string_lossy());
        if s.is_null() {
            return s;
        }
        // SAFETY: a live NSString path.
        unsafe { msg_send![class!(NSURL), fileURLWithPath: s] }
    }

    fn panel_class() -> Option<&'static AnyClass> {
        AnyClass::get("QLPreviewPanel")
    }

    /// The shared panel if it has been made (asking for it makes it).
    fn existing_panel() -> Option<Id> {
        let class = panel_class()?;
        // SAFETY: QLPreviewPanel's class methods; the shared panel lives for the process.
        unsafe {
            let exists: bool = msg_send![class, sharedPreviewPanelExists];
            if !exists {
                return None;
            }
            let panel: Id = msg_send![class, sharedPreviewPanel];
            (!panel.is_null()).then_some(panel)
        }
    }

    // The data source (QLPreviewPanelDataSource) and delegate (QLPreviewPanelDelegate).

    extern "C" fn count(_this: Id, _cmd: Sel, _panel: Id) -> isize {
        SHOWN.lock().ok().and_then(|s| s.as_ref().map(|s| isize::try_from(s.files.len()).unwrap_or(0))).unwrap_or(0)
    }

    extern "C" fn item(_this: Id, _cmd: Sel, _panel: Id, index: isize) -> Id {
        let path = SHOWN.lock().ok().and_then(|s| s.as_ref().and_then(|s| usize::try_from(index).ok().and_then(|i| s.files.get(i).cloned())));
        // NSURL is a QLPreviewItem; autoreleased, and the panel keeps what it shows.
        path.map_or(nil(), |p| file_url(&p))
    }

    extern "C" fn source_frame(_this: Id, _cmd: Sel, panel: Id, _item: Id) -> Rect {
        // The pressed file zooms from (and back to) its row; the others fade.
        // SAFETY: the panel AppKit passes, alive for the call.
        let current: isize = if panel.is_null() { -1 } else { unsafe { msg_send![panel, currentPreviewItemIndex] } };
        let from = SHOWN.lock().ok().and_then(|s| s.as_ref().filter(|s| isize::try_from(s.at).ok() == Some(current)).and_then(|s| s.from));
        from.and_then(on_screen).unwrap_or_default()
    }

    extern "C" fn handle_event(_this: Id, _cmd: Sel, _panel: Id, _event: Id) -> Bool {
        // The panel's own keys: the arrows step between the files, Space and Escape close it.
        Bool::NO
    }

    // The controller methods, on the app's NSApplication (the end of every responder chain).

    extern "C" fn accepts(_this: Id, _cmd: Sel, _panel: Id) -> Bool {
        Bool::new(SHOWN.lock().is_ok_and(|s| s.is_some()))
    }

    extern "C" fn begin(_this: Id, _cmd: Sel, panel: Id) {
        attach(panel);
    }

    extern "C" fn end(_this: Id, _cmd: Sel, panel: Id) {
        if panel.is_null() {
            return;
        }
        // SAFETY: the panel AppKit passes; the setters take nil.
        unsafe {
            let _: () = msg_send![panel, setDataSource: nil()];
            let _: () = msg_send![panel, setDelegate: nil()];
        }
    }

    fn attach(panel: Id) {
        let Some(c) = controller() else { return };
        if panel.is_null() {
            return;
        }
        // SAFETY: the shared panel and this module's object, which lives for the process.
        unsafe {
            let _: () = msg_send![panel, setDataSource: c];
            let _: () = msg_send![panel, setDelegate: c];
        }
    }

    /// The data source and delegate object, made once.
    fn controller() -> Option<Id> {
        let mut slot = CONTROLLER.lock().ok()?;
        if *slot != 0 {
            return Some(*slot as Id);
        }
        let class: &AnyClass = match AnyClass::get("InboxQuickLook") {
            Some(c) => c,
            None => {
                let mut builder = objc2::declare::ClassBuilder::new("InboxQuickLook", class!(NSObject))?;
                // SAFETY: each signature is the one QuickLookUI documents for the selector:
                // numberOfPreviewItemsInPreviewPanel: (QLPreviewPanel *) -> NSInteger;
                // previewPanel:previewItemAtIndex: (QLPreviewPanel *, NSInteger) -> id;
                // previewPanel:sourceFrameOnScreenForPreviewItem: (QLPreviewPanel *, id) -> NSRect;
                // previewPanel:handleEvent: (QLPreviewPanel *, NSEvent *) -> BOOL.
                unsafe {
                    builder.add_method(sel!(numberOfPreviewItemsInPreviewPanel:), count as extern "C" fn(Id, Sel, Id) -> isize);
                    builder.add_method(sel!(previewPanel:previewItemAtIndex:), item as extern "C" fn(Id, Sel, Id, isize) -> Id);
                    builder.add_method(sel!(previewPanel:sourceFrameOnScreenForPreviewItem:), source_frame as extern "C" fn(Id, Sel, Id, Id) -> Rect);
                    builder.add_method(sel!(previewPanel:handleEvent:), handle_event as extern "C" fn(Id, Sel, Id, Id) -> Bool);
                }
                builder.register()
            }
        };
        // SAFETY: a plain NSObject subclass, made once and kept.
        let object: Id = unsafe { msg_send![class, new] };
        if object.is_null() {
            return None;
        }
        *slot = object as usize;
        Some(object)
    }

    /// Adds the three controller methods to the app's NSApplication class, once.
    fn install() {
        if INSTALLED.swap(true, Ordering::Relaxed) {
            return;
        }
        let app = app();
        if app.is_null() {
            return;
        }
        // SAFETY: the app object's own class (NSApplication or the windowing library's subclass
        // of it). class_addMethod adds a method the class doesn't have and leaves one it has;
        // each function's signature matches its type string (BOOL is a C bool here).
        unsafe {
            let class = objc2::ffi::object_getClass(app.cast::<objc2::ffi::objc_object>()) as *mut objc2::ffi::objc_class;
            if class.is_null() {
                return;
            }
            let add = |name: Sel, imp: unsafe extern "C" fn(), types: &CStr| {
                objc2::ffi::class_addMethod(class, name.as_ptr(), Some(imp), types.as_ptr());
            };
            add(sel!(acceptsPreviewPanelControl:), std::mem::transmute::<extern "C" fn(Id, Sel, Id) -> Bool, unsafe extern "C" fn()>(accepts), c"B@:@");
            add(sel!(beginPreviewPanelControl:), std::mem::transmute::<extern "C" fn(Id, Sel, Id), unsafe extern "C" fn()>(begin), c"v@:@");
            add(sel!(endPreviewPanelControl:), std::mem::transmute::<extern "C" fn(Id, Sel, Id), unsafe extern "C" fn()>(end), c"v@:@");
        }
    }

    /// `from` (the app window's content points, from its top left) on the screen.
    fn on_screen(from: [f32; 4]) -> Option<Rect> {
        let [x, y, w, h] = from.map(f64::from);
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        // SAFETY: the app's main window (the panel can't be main) and its content view, read on
        // the main thread; the conversions are NSView's and NSWindow's.
        unsafe {
            let window = app_window();
            if window.is_null() {
                return None;
            }
            let view: Id = msg_send![window, contentView];
            if view.is_null() {
                return None;
            }
            let flipped: bool = msg_send![view, isFlipped];
            let bounds: Rect = msg_send![view, bounds];
            let r = Rect { x, y: if flipped { y } else { bounds.h - y - h }, w, h };
            let in_window: Rect = msg_send![view, convertRect: r, toView: nil()];
            Some(msg_send![window, convertRectToScreen: in_window])
        }
    }

    /// The app's window: the main one, else (an app not active, as on a locked test Mac) the
    /// first visible window that isn't the panel.
    fn app_window() -> Id {
        // SAFETY: NSApplication's main window and window list, read on the main thread.
        unsafe {
            let main: Id = msg_send![app(), mainWindow];
            if !main.is_null() {
                return main;
            }
            let panel = panel_class();
            let windows: Id = msg_send![app(), windows];
            let n: usize = if windows.is_null() { 0 } else { msg_send![windows, count] };
            for i in 0..n {
                let w: Id = msg_send![windows, objectAtIndex: i];
                let visible: bool = msg_send![w, isVisible];
                let is_panel: bool = panel.is_some_and(|c| msg_send![w, isKindOfClass: c]);
                if visible && !is_panel {
                    return w;
                }
            }
            nil()
        }
    }

    pub(super) fn show(files: &[PathBuf], at: usize, from: Option<[f32; 4]>) -> bool {
        if files.is_empty() || !main_thread() {
            return false;
        }
        let Some(class) = panel_class() else { return false };
        if controller().is_none() {
            return false;
        }
        install();
        let at = at.min(files.len() - 1);
        let same = SHOWN.lock().is_ok_and(|s| s.as_ref().is_some_and(|s| s.files == files && s.at == at));
        if let Ok(mut s) = SHOWN.lock() {
            *s = Some(Shown { files: files.to_vec(), at, from });
        }
        // SAFETY: the shared panel (made here if it isn't yet), on the main thread.
        unsafe {
            let panel: Id = msg_send![class, sharedPreviewPanel];
            if panel.is_null() {
                return false;
            }
            let visible: bool = msg_send![panel, isVisible];
            if visible && same {
                let _: () = msg_send![panel, orderOut: nil()];
                return true;
            }
            // The controller is the app (its responder chain); where AppKit finds none, the
            // data source and delegate are set directly.
            let _: () = msg_send![panel, updateController];
            let controller: Id = msg_send![panel, currentController];
            if controller.is_null() {
                attach(panel);
            }
            let _: () = msg_send![panel, reloadData];
            let _: () = msg_send![panel, setCurrentPreviewItemIndex: isize::try_from(at).unwrap_or(0)];
            if !visible {
                let _: () = msg_send![panel, makeKeyAndOrderFront: nil()];
            }
        }
        true
    }

    pub(super) fn shown() -> bool {
        // SAFETY: the shared panel, if made.
        existing_panel().is_some_and(|p| unsafe { msg_send![p, isVisible] })
    }

    pub(super) fn close() {
        if let Some(p) = existing_panel() {
            // SAFETY: the shared panel.
            unsafe {
                let _: () = msg_send![p, orderOut: nil()];
            }
        }
    }

    pub(super) fn key(name: &str) {
        let Some(panel) = existing_panel() else { return };
        let (chars, code): (&str, u16) = match name {
            "right" => ("\u{f703}", 124),
            "left" => ("\u{f702}", 123),
            "space" => (" ", 49),
            "escape" => ("\u{1b}", 53),
            _ => return,
        };
        let c = ns(chars);
        // SAFETY: a key-down NSEvent made with NSEvent's documented factory (type 10, no
        // modifiers, the panel's window number) and handed to the panel as AppKit would.
        unsafe {
            let number: isize = msg_send![panel, windowNumber];
            let event: Id = msg_send![class!(NSEvent), keyEventWithType: 10usize, location: Point { x: 0.0, y: 0.0 }, modifierFlags: 0usize, timestamp: 0.0f64, windowNumber: number, context: nil(), characters: c, charactersIgnoringModifiers: c, isARepeat: false, keyCode: code];
            if !event.is_null() {
                let _: () = msg_send![panel, sendEvent: event];
            }
        }
    }

    pub(super) fn report() -> String {
        let Some(panel) = existing_panel() else { return String::from("panel=none") };
        let ours = controller().unwrap_or(nil());
        // SAFETY: the shared panel, its data source and delegate (this module's object or nil),
        // and the app's window list, read on the main thread.
        unsafe {
            let visible: bool = msg_send![panel, isVisible];
            let key: bool = msg_send![panel, isKeyWindow];
            let controller: Id = msg_send![panel, currentController];
            let source: Id = msg_send![panel, dataSource];
            let delegate: Id = msg_send![panel, delegate];
            let items: isize = if source.is_null() { -1 } else { msg_send![source, numberOfPreviewItemsInPreviewPanel: panel] };
            let index: isize = msg_send![panel, currentPreviewItemIndex];
            let item: Id = msg_send![panel, currentPreviewItem];
            let path = if item.is_null() { String::new() } else { text(msg_send![item, path]) };
            let zoom: Rect = if delegate.is_null() { Rect::default() } else { msg_send![delegate, previewPanel: panel, sourceFrameOnScreenForPreviewItem: item] };
            let frame: Rect = msg_send![panel, frame];
            let windows: Id = msg_send![app(), windows];
            let n: usize = if windows.is_null() { 0 } else { msg_send![windows, count] };
            let mut on = Vec::new();
            for i in 0..n {
                let w: Id = msg_send![windows, objectAtIndex: i];
                let v: bool = msg_send![w, isVisible];
                if v {
                    let class: Id = msg_send![w, className];
                    on.push(text(class));
                }
            }
            format!(
                "panel={} key={key} controller={} source={} delegate={} items={items} index={index} item={} zoom={:.0},{:.0} {:.0}x{:.0} frame={:.0},{:.0} {:.0}x{:.0} visible_windows=[{}]",
                if visible { "shown" } else { "hidden" },
                if controller.is_null() { "none" } else if controller == app() { "app" } else { "other" },
                if source == ours { "ours" } else if source.is_null() { "nil" } else { "other" },
                if delegate == ours { "ours" } else if delegate.is_null() { "nil" } else { "other" },
                path.rsplit('/').next().unwrap_or(""),
                zoom.x, zoom.y, zoom.w, zoom.h, frame.x, frame.y, frame.w, frame.h,
                on.join(", ")
            )
        }
    }
}
