//! Printing: HTML documents laid out by WebKit in an offscreen web view (JavaScript off, nothing
//! kept between jobs), each printed to a PDF part, the parts merged with PDFKit, and the merged
//! document handed to the system's print panel (so Save as PDF works) or, for a test, written
//! to a file without one.
//!
//! The job is a small state machine the app steps from its own poll (`Printing::step`), so
//! no run loop is spun inside a callback. Each part's web view and its window are made for that
//! part and released as soon as it is printed. A part is printed with
//! `runOperationModalForWindow:` on its offscreen window: WebKit lays out asynchronously, and a
//! synchronous `runOperation` on a web view never finishes paginating.

use std::path::PathBuf;

/// Where a job is.
pub enum Step {
    /// Still working: step again shortly.
    Working,
    /// Printed (or saved), or the person cancelled the panel.
    Done,
    /// It couldn't print: what went wrong, in a few words.
    Failed(String),
}

/// One print job.
pub struct Printing {
    #[cfg(target_os = "macos")]
    job: mac::Job,
}

impl Printing {
    /// Starts printing `docs` (whole HTML documents, in order) as one job named `title`. With
    /// `to`, the result is written there as a PDF without a panel; otherwise the print panel
    /// shows on the key window. None where printing isn't possible here.
    pub fn start(docs: Vec<String>, title: &str, to: Option<PathBuf>) -> Option<Printing> {
        #[cfg(target_os = "macos")]
        return mac::Job::start(docs, title, to).map(|job| Printing { job });
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (docs, title, to);
            None
        }
    }

    /// Moves the job on; call again after a short wait while it says `Working`.
    pub fn step(&mut self) -> Step {
        #[cfg(target_os = "macos")]
        return self.job.step();
        #[cfg(not(target_os = "macos"))]
        Step::Done
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac {
    use std::collections::VecDeque;
    use std::ffi::{CString, c_void};
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use objc2::runtime::{AnyClass, AnyObject, Bool, Sel};
    use objc2::{class, msg_send, sel};

    use super::Step;

    type Id = *mut AnyObject;

    #[link(name = "WebKit", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "PDFKit", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        static NSPrintSaveJob: Id;
        static NSPrintJobSavingURL: Id;
    }

    /// The page's margins: (top, right, bottom, left) in points. They come from the paper, never
    /// from the document: the paper size Page Setup or the print panel last chose (the shared
    /// print info), and its printable area (a printer can't reach its paper's edge), with the
    /// look's least margins on top (18 mm above and below, 16 mm beside). WebKit lays a page out
    /// by its document's `@page` margins, not the print info's, so `paper_page` writes these
    /// into each document's last `@page` rule: the document's own (the reader's page style) is
    /// overruled, and the paper decides.
    fn margins() -> (f64, f64, f64, f64) {
        const MM: f64 = 72.0 / 25.4;
        let (paper, printable) = paper();
        let (top, right, bottom, left) = if printable.w > 1.0 && printable.h > 1.0 {
            // AppKit's printable rectangle has its origin at the paper's lower left.
            (paper.h - printable.y - printable.h, paper.w - printable.x - printable.w, printable.y, printable.x)
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };
        (top.max(18.0 * MM), right.max(16.0 * MM), bottom.max(18.0 * MM), left.max(16.0 * MM))
    }

    /// The paper size, and its printable rectangle (zero when AppKit gives none).
    fn paper() -> (Size, Rect) {
        // SAFETY: NSPrintInfo's shared instance, its paper size and imageable bounds, by value.
        unsafe {
            let shared: Id = msg_send![class!(NSPrintInfo), sharedPrintInfo];
            if shared.is_null() {
                return (Size { w: 612.0, h: 792.0 }, Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 });
            }
            let p: Size = msg_send![shared, paperSize];
            let r: Rect = msg_send![shared, imageablePageBounds];
            let p = if p.w > 100.0 && p.h > 100.0 { p } else { Size { w: 612.0, h: 792.0 } };
            (p, r)
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Size {
        w: f64,
        h: f64,
    }
    // SAFETY: the layout of CGSize: two doubles.
    unsafe impl objc2::Encode for Size {
        const ENCODING: objc2::Encoding = objc2::Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
    }

    /// The width a page lays out at: the paper's less its side margins.
    fn view_rect() -> Rect {
        let (paper, _) = paper();
        let (top, right, bottom, left) = margins();
        Rect { x: 0.0, y: 0.0, w: (paper.w - left - right).max(200.0), h: (paper.h - top - bottom).max(200.0) }
    }

    /// The document with the paper's margins as its last `@page` rule. The merged pages are
    /// printed centred in the printable area (`Job::finish`), whose insets needn't be equal (a
    /// printer reaches nearer one edge than the other), so a page lands shifted by half the
    /// difference; the margins here take that half back, and the text lands where `margins` says.
    fn paper_page(html: &str) -> String {
        let (top, right, bottom, left) = margins();
        let (paper, printable) = paper();
        let (dx, dy) = if printable.w > 1.0 && printable.h > 1.0 {
            let (it, ir, ib, il) = (paper.h - printable.y - printable.h, paper.w - printable.x - printable.w, printable.y, printable.x);
            ((il - ir) / 2.0, (ib - it) / 2.0)
        } else {
            (0.0, 0.0)
        };
        let (top, bottom) = (top + dy, (bottom - dy).max(0.0));
        let (left, right) = ((left - dx).max(0.0), right + dx);
        let rule = format!("<style>@page{{margin:{top:.1}pt {right:.1}pt {bottom:.1}pt {left:.1}pt !important}}</style>");
        match html.to_ascii_lowercase().rfind("</head>") {
            Some(at) => format!("{}{rule}{}", &html[..at], &html[at..]),
            None => format!("{rule}{html}"),
        }
    }
    /// How long a part may take to load (its pictures, when allowed) before it prints as it is.
    const LOAD_LIMIT: Duration = Duration::from_secs(15);
    /// How long one part's print may take.
    const PRINT_LIMIT: Duration = Duration::from_secs(60);

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }

    // SAFETY: the layout of CGRect: two CGPoint/CGSize structs of two doubles each.
    unsafe impl objc2::Encode for Rect {
        const ENCODING: objc2::Encoding = objc2::Encoding::Struct(
            "CGRect",
            &[objc2::Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]), objc2::Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING])],
        );
    }

    /// Print operations that have finished, by the token passed as their context.
    static FINISHED: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    static NEXT_TOKEN: Mutex<usize> = Mutex::new(1);

    /// The print operations' delegate: notes each finished operation's token.
    extern "C" fn did_run(_this: Id, _cmd: Sel, _op: Id, _success: Bool, context: *mut c_void) {
        if let Ok(mut done) = FINISHED.lock() {
            done.push(context as usize);
        }
    }

    fn delegate() -> Option<Id> {
        static DELEGATE: Mutex<usize> = Mutex::new(0);
        let mut slot = DELEGATE.lock().ok()?;
        if *slot != 0 {
            return Some(*slot as Id);
        }
        let class: &AnyClass = match AnyClass::get("InboxPrintDelegate") {
            Some(c) => c,
            None => {
                let mut builder = objc2::declare::ClassBuilder::new("InboxPrintDelegate", class!(NSObject))?;
                // SAFETY: the method's signature matches the didRunSelector AppKit documents:
                // (NSPrintOperation *, BOOL, void *contextInfo) returning void.
                unsafe {
                    builder.add_method(sel!(printOperationDidRun:success:contextInfo:), did_run as extern "C" fn(Id, Sel, Id, Bool, *mut c_void));
                }
                builder.register()
            }
        };
        // SAFETY: a plain NSObject subclass, allocated and initialised once and kept for the
        // life of the process (AppKit doesn't retain a print operation's delegate).
        let object: Id = unsafe { msg_send![class, new] };
        if object.is_null() {
            return None;
        }
        *slot = object as usize;
        Some(object)
    }

    fn token() -> usize {
        NEXT_TOKEN.lock().map_or(0, |mut n| {
            *n += 1;
            *n
        })
    }

    fn finished(token: usize) -> bool {
        FINISHED.lock().is_ok_and(|mut done| {
            let found = done.iter().position(|t| *t == token);
            if let Some(i) = found {
                done.remove(i);
            }
            found.is_some()
        })
    }

    /// An autoreleased NSString, or nil for a string with a NUL in it.
    fn ns(s: &str) -> Id {
        let Ok(c) = CString::new(s) else { return std::ptr::null_mut() };
        // SAFETY: a valid NUL-terminated UTF-8 C string, copied by NSString.
        unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] }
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

    /// Releases an object this code owns (+1), if any.
    fn release(o: Id) {
        if !o.is_null() {
            // SAFETY: every object passed here was created with alloc/init, new, copy or retain
            // by this module and is released exactly once.
            unsafe {
                let _: () = msg_send![o, release];
            }
        }
    }

    /// A copy of the shared print info with `margin` on each side; +1, the caller releases it.
    /// With `save`, it writes a PDF there instead of printing.
    fn print_info(save: Option<&Path>, margins: (f64, f64, f64, f64)) -> Id {
        // SAFETY: NSPrintInfo's shared instance copied (+1); its documented setters; the save
        // disposition and URL are AppKit's own constants.
        unsafe {
            let shared: Id = msg_send![class!(NSPrintInfo), sharedPrintInfo];
            let info: Id = msg_send![shared, copy];
            if info.is_null() {
                return info;
            }
            let (top, right, bottom, left) = margins;
            let _: () = msg_send![info, setTopMargin: top];
            let _: () = msg_send![info, setBottomMargin: bottom];
            let _: () = msg_send![info, setLeftMargin: left];
            let _: () = msg_send![info, setRightMargin: right];
            let _: () = msg_send![info, setHorizontallyCentered: false];
            let _: () = msg_send![info, setVerticallyCentered: false];
            if let Some(path) = save {
                let _: () = msg_send![info, setJobDisposition: NSPrintSaveJob];
                let dict: Id = msg_send![info, dictionary];
                let url = file_url(path);
                if !dict.is_null() && !url.is_null() {
                    let _: () = msg_send![dict, setObject: url, forKey: NSPrintJobSavingURL];
                }
            }
            info
        }
    }

    /// One part being laid out and printed.
    struct Part {
        view: Id,
        window: Id,
        path: PathBuf,
        started: Instant,
        /// The print operation (retained) and its token, once it runs.
        printing: Option<(Id, usize)>,
    }

    impl Part {
        /// A web view for one document, in an offscreen window: JavaScript off, no persistent
        /// website data, light appearance, nothing but the HTML given (no base URL).
        fn load(html: &str, path: PathBuf) -> Option<Part> {
            let s = ns(&paper_page(html));
            if s.is_null() {
                return None;
            }
            // SAFETY: WebKit's documented initialisers and setters, on the main thread; the
            // view and the window are +1 here and released by `Part::end`.
            unsafe {
                let config: Id = msg_send![class!(WKWebViewConfiguration), new];
                if config.is_null() {
                    return None;
                }
                let prefs: Id = msg_send![config, defaultWebpagePreferences];
                if !prefs.is_null() {
                    let _: () = msg_send![prefs, setAllowsContentJavaScript: false];
                }
                let store: Id = msg_send![class!(WKWebsiteDataStore), nonPersistentDataStore];
                if !store.is_null() {
                    let _: () = msg_send![config, setWebsiteDataStore: store];
                }
                // The mail's own backgrounds print (light paper stays light; a dark design keeps
                // its ground rather than losing it under white text). macOS 13.3 and later.
                let wprefs: Id = msg_send![config, preferences];
                let can: bool = !wprefs.is_null() && msg_send![wprefs, respondsToSelector: sel!(setShouldPrintBackgrounds:)];
                if can {
                    let _: () = msg_send![wprefs, setShouldPrintBackgrounds: true];
                }
                let view: Id = msg_send![class!(WKWebView), alloc];
                let rect = view_rect();
                let view: Id = msg_send![view, initWithFrame: rect, configuration: config];
                release(config);
                if view.is_null() {
                    return None;
                }
                // Light, whatever the app's or the system's appearance.
                let aqua: Id = msg_send![class!(NSAppearance), appearanceNamed: ns("NSAppearanceNameAqua")];
                let _: () = msg_send![view, setAppearance: aqua];
                let frame = Rect { x: -20000.0, y: -20000.0, w: rect.w, h: rect.h };
                let window: Id = msg_send![class!(NSWindow), alloc];
                // Borderless (0), buffered (2), not deferred.
                let window: Id = msg_send![window, initWithContentRect: frame, styleMask: 0usize, backing: 2usize, defer: false];
                if window.is_null() {
                    release(view);
                    return None;
                }
                let _: () = msg_send![window, setReleasedWhenClosed: false];
                let _: () = msg_send![window, setContentView: view];
                let nil: Id = std::ptr::null_mut();
                let _navigation: Id = msg_send![view, loadHTMLString: s, baseURL: nil];
                Some(Part { view, window, path, started: Instant::now(), printing: None })
            }
        }

        fn loaded(&self) -> bool {
            // SAFETY: WKWebView's documented properties, on the main thread.
            let (loading, progress): (bool, f64) = unsafe { (msg_send![self.view, isLoading], msg_send![self.view, estimatedProgress]) };
            self.started.elapsed() >= Duration::from_millis(100) && !loading && progress >= 1.0
        }

        /// Prints the laid-out page to its PDF, without a panel.
        fn print(&mut self, delegate: Id) -> bool {
            let info = print_info(Some(&self.path), margins());
            if info.is_null() {
                return false;
            }
            let token = token();
            // SAFETY: WKWebView's print operation for the info (macOS 11), retained until it
            // has run; its view sized to the web view; run modally for the web view's own
            // offscreen window with the delegate's documented didRun selector.
            unsafe {
                let op: Id = msg_send![self.view, printOperationWithPrintInfo: info];
                release(info);
                if op.is_null() {
                    return false;
                }
                let _: Id = msg_send![op, retain];
                let _: () = msg_send![op, setShowsPrintPanel: false];
                let _: () = msg_send![op, setShowsProgressPanel: false];
                let view: Id = msg_send![op, view];
                if !view.is_null() {
                    let _: () = msg_send![view, setFrame: view_rect()];
                }
                let _: () = msg_send![op, runOperationModalForWindow: self.window, delegate: delegate, didRunSelector: sel!(printOperationDidRun:success:contextInfo:), contextInfo: token as *mut c_void];
                self.printing = Some((op, token));
            }
            true
        }

        fn end(self) {
            if let Some((op, _)) = self.printing {
                release(op);
            }
            // SAFETY: the window this part made (+1, not released when closed); emptied first so
            // the web view goes with the release below.
            unsafe {
                let nil: Id = std::ptr::null_mut();
                let _: () = msg_send![self.window, setContentView: nil];
                let _: () = msg_send![self.window, close];
            }
            release(self.window);
            release(self.view);
        }
    }

    enum Stage {
        Next,
        Part(Part),
        /// The merged document's print operation (retained), its token, and the document.
        Final(Id, usize, Id),
    }

    pub(super) struct Job {
        docs: VecDeque<String>,
        dir: PathBuf,
        parts: Vec<PathBuf>,
        title: String,
        to: Option<PathBuf>,
        delegate: Id,
        stage: Stage,
    }

    impl Job {
        pub(super) fn start(docs: Vec<String>, title: &str, to: Option<PathBuf>) -> Option<Job> {
            if docs.is_empty() {
                return None;
            }
            let delegate = delegate()?;
            // A private folder for the parts, removed when the job ends.
            static RUN: Mutex<u32> = Mutex::new(0);
            let n = RUN.lock().map_or(0, |mut r| {
                *r += 1;
                *r
            });
            let dir = std::env::temp_dir().join(format!("inbox-print-{}-{n}", std::process::id()));
            let _stale = std::fs::remove_dir_all(&dir);
            {
                use std::os::unix::fs::DirBuilderExt as _;
                std::fs::DirBuilder::new().mode(0o700).create(&dir).ok()?;
            }
            Some(Job { docs: docs.into(), dir, parts: Vec::new(), title: title.to_owned(), to, delegate, stage: Stage::Next })
        }

        pub(super) fn step(&mut self) -> Step {
            match std::mem::replace(&mut self.stage, Stage::Next) {
                Stage::Next => {
                    let Some(html) = self.docs.pop_front() else { return self.finish() };
                    let path = self.dir.join(format!("part-{}.pdf", self.parts.len()));
                    match Part::load(&html, path) {
                        Some(part) => self.stage = Stage::Part(part),
                        None => return self.fail("A page couldn't be laid out. Try printing again."),
                    }
                    Step::Working
                }
                Stage::Part(mut part) => {
                    match part.printing {
                        None if part.loaded() || part.started.elapsed() > LOAD_LIMIT => {
                            if !part.print(self.delegate) {
                                part.end();
                                return self.fail("A page couldn't be printed. Try printing again.");
                            }
                            part.started = Instant::now();
                        }
                        Some((_, token)) if finished(token) => {
                            let path = part.path.clone();
                            part.end();
                            if !path.is_file() {
                                return self.fail("A page couldn't be printed. Try printing again.");
                            }
                            self.parts.push(path);
                            return Step::Working;
                        }
                        Some(_) if part.started.elapsed() > PRINT_LIMIT => {
                            part.end();
                            return self.fail("Printing took too long. Try printing again.");
                        }
                        _ => {}
                    }
                    self.stage = Stage::Part(part);
                    Step::Working
                }
                Stage::Final(op, token, doc) => {
                    if finished(token) {
                        release(op);
                        release(doc);
                        self.clean();
                        return Step::Done;
                    }
                    self.stage = Stage::Final(op, token, doc);
                    Step::Working
                }
            }
        }

        /// Every part is printed: merge them and print the whole, with the panel or to the file.
        fn finish(&mut self) -> Step {
            // SAFETY: PDFKit's documented initialisers and page calls on the main thread; each
            // part's page is copied (+1) into the merged document and released after.
            let doc: Id = unsafe {
                let doc: Id = msg_send![class!(PDFDocument), new];
                if doc.is_null() {
                    return self.fail("The pages couldn't be put together. Try printing again.");
                }
                for path in &self.parts {
                    let part: Id = msg_send![class!(PDFDocument), alloc];
                    let part: Id = msg_send![part, initWithURL: file_url(path)];
                    if part.is_null() {
                        release(doc);
                        return self.fail("The pages couldn't be put together. Try printing again.");
                    }
                    let n: usize = msg_send![part, pageCount];
                    for i in 0..n {
                        let page: Id = msg_send![part, pageAtIndex: i];
                        if page.is_null() {
                            continue;
                        }
                        let copy: Id = msg_send![page, copy];
                        let at: usize = msg_send![doc, pageCount];
                        let _: () = msg_send![doc, insertPage: copy, atIndex: at];
                        release(copy);
                    }
                    release(part);
                }
                doc
            };
            // The merged pages already carry their margins: they print edge to edge as they are.
            let info = print_info(self.to.as_deref(), (0.0, 0.0, 0.0, 0.0));
            // The merged pages are the paper's size with their margins in them: centred, they land
            // where they were laid out, not shifted by the printer's printable inset.
            // SAFETY: NSPrintInfo's documented setters on the +1 copy above (or nil, checked).
            if !info.is_null() {
                unsafe {
                    let _: () = msg_send![info, setHorizontallyCentered: true];
                    let _: () = msg_send![info, setVerticallyCentered: true];
                }
            }
            if info.is_null() {
                release(doc);
                return self.fail("Printing isn't available.");
            }
            let token = token();
            // SAFETY: PDFDocument's print operation (scale none: the pages are already page
            // sized; no auto-rotation), retained until it has run; the panel shows on the key
            // window as a sheet, or app-modal where there is none; for a file, no panel.
            unsafe {
                let op: Id = msg_send![doc, printOperationForPrintInfo: info, scalingMode: 0isize, autoRotate: false];
                release(info);
                if op.is_null() {
                    release(doc);
                    return self.fail("Printing isn't available.");
                }
                let _: Id = msg_send![op, retain];
                let _: () = msg_send![op, setJobTitle: ns(&self.title)];
                let panel = self.to.is_none();
                let _: () = msg_send![op, setShowsPrintPanel: panel];
                let _: () = msg_send![op, setShowsProgressPanel: panel];
                let app: Id = msg_send![class!(NSApplication), sharedApplication];
                let window: Id = msg_send![app, keyWindow];
                let window: Id = if window.is_null() { msg_send![app, mainWindow] } else { window };
                if window.is_null() {
                    let _: bool = msg_send![op, runOperation];
                    did_run(self.delegate, sel!(printOperationDidRun:success:contextInfo:), op, Bool::YES, token as *mut c_void);
                } else {
                    let _: () = msg_send![op, runOperationModalForWindow: window, delegate: self.delegate, didRunSelector: sel!(printOperationDidRun:success:contextInfo:), contextInfo: token as *mut c_void];
                }
                self.stage = Stage::Final(op, token, doc);
            }
            Step::Working
        }

        fn fail(&mut self, why: &str) -> Step {
            self.clean();
            Step::Failed(why.to_owned())
        }

        fn clean(&mut self) {
            let _removed = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            match std::mem::replace(&mut self.stage, Stage::Next) {
                Stage::Part(part) => part.end(),
                Stage::Final(op, _, doc) => {
                    release(op);
                    release(doc);
                }
                Stage::Next => {}
            }
            self.clean();
        }
    }
}
