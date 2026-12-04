//! Where the documents live and who works on them. On native: one thread of its own, which the
//! engine's handles send commands to. In the browser there are no threads: commands run on the
//! page's one thread, a question with an answer at once, and work nobody waits for (a tile, a
//! relayout, what a screen reader reads) one piece at a time from the page's own task queue, so a
//! frame and an input event fit between any two.

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use crate::{WorkerCmd, WorkerState, fonts};
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::mpsc;
    use std::time::Instant;

    pub(crate) type Tx = mpsc::Sender<WorkerCmd>;

    /// Waits for a command's answer.
    pub(crate) fn answer<T>(rx: &mpsc::Receiver<T>) -> Result<T, mpsc::RecvError> {
        rx.recv()
    }

    fn run_loop(rx: mpsc::Receiver<WorkerCmd>, mut state: WorkerState) {
        let mut interactive: std::collections::VecDeque<WorkerCmd> = std::collections::VecDeque::new();
        let mut prepares: std::collections::VecDeque<WorkerCmd> = std::collections::VecDeque::new();
        let push = |cmd: WorkerCmd, interactive: &mut std::collections::VecDeque<WorkerCmd>, prepares: &mut std::collections::VecDeque<WorkerCmd>| {
            if matches!(cmd, WorkerCmd::Prepare { .. }) {
                prepares.push_back(cmd);
            } else {
                interactive.push_back(cmd);
            }
        };
        loop {
            while let Ok(cmd) = rx.try_recv() {
                push(cmd, &mut interactive, &mut prepares);
            }
            let next = interactive.pop_front().or_else(|| prepares.pop_front());
            let cmd = match next {
                Some(c) => c,
                None => match rx.recv() {
                    Ok(c) => {
                        push(c, &mut interactive, &mut prepares);
                        continue;
                    }
                    Err(_) => break,
                },
            };
            // A panic in any command (a paint, a relayout, a hit test) costs that one
            // answer, never the worker: the caller's reply channel closes and it falls
            // back (a blank tile, the old height), and later messages still render.
            let _ = catch_unwind(AssertUnwindSafe(|| state.handle(cmd))).ok();
        }
    }

    /// The worker thread, and how long its fonts took to be ready (milliseconds).
    pub(crate) fn start() -> (Tx, f64) {
        let (tx, rx) = mpsc::channel::<WorkerCmd>();
        let (ready_tx, ready_rx) = mpsc::channel::<f64>();
        let _ = std::thread::Builder::new()
            .name("inbox-html-worker".into())
            // Styles and layout recurse once per level of nesting; `sanitize::MAX_DEPTH` holds mail
            // to a depth this stack covers many times over (a stack overflow aborts the app).
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let t0 = Instant::now();
                let font_ctx = fonts::build_font_context();
                let init_ms = t0.elapsed().as_secs_f64() * 1000.0;
                let _ = ready_tx.send(init_ms).ok();
                run_loop(rx, WorkerState::new(font_ctx));
            })
            .ok();
        let init_ms = ready_rx.recv().unwrap_or(0.0);
        (tx, init_ms)
    }

    /// Two dedicated worker threads (interactive UI and speculative background read-ahead)
    /// that share one initialized font index and decoded image cache, so background read-ahead
    /// prepares never head-of-line block an interactive open or tile paint.
    pub(crate) fn start_pair() -> (Tx, Tx, f64) {
        let (ui_tx, ui_rx) = mpsc::channel::<WorkerCmd>();
        let (bg_tx, bg_rx) = mpsc::channel::<WorkerCmd>();
        let (ready_tx, ready_rx) = mpsc::channel::<f64>();
        let _ = std::thread::Builder::new()
            .name("inbox-html-ui".into())
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let t0 = Instant::now();
                let font_ctx = fonts::build_font_context();
                let init_ms = t0.elapsed().as_secs_f64() * 1000.0;
                let ui_state = WorkerState::new(font_ctx.clone());
                let bg_cache = ui_state.shared_image_cache();
                let _ = std::thread::Builder::new()
                    .name("inbox-html-bg".into())
                    .stack_size(64 * 1024 * 1024)
                    .spawn(move || {
                        run_loop(bg_rx, WorkerState::with_cache(font_ctx, bg_cache));
                    })
                    .ok();
                let _ = ready_tx.send(init_ms).ok();
                run_loop(ui_rx, ui_state);
            })
            .ok();
        let init_ms = ready_rx.recv().unwrap_or(0.0);
        (ui_tx, bg_tx, init_ms)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::{Tx, answer, start, start_pair};

#[cfg(target_arch = "wasm32")]
mod web {
    use crate::{WorkerCmd, WorkerState, fonts};
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::sync::mpsc;
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use web_time::Instant;

    /// The page's thread is the worker; nothing to hold.
    pub(crate) struct Tx(());

    thread_local! {
        static FONTS: RefCell<Vec<&'static [u8]>> = const { RefCell::new(Vec::new()) };
        static EXTRAS: RefCell<Vec<(fonts::WebFace, &'static [u8])>> = const { RefCell::new(Vec::new()) };
        static STATE: RefCell<Option<WorkerState>> = const { RefCell::new(None) };
        static LATER: RefCell<VecDeque<WorkerCmd>> = const { RefCell::new(VecDeque::new()) };
        static TICKING: Cell<bool> = const { Cell::new(false) };
    }

    /// The faces mail is set in, from the host before the first message is prepared (a browser
    /// has no system fonts to read). Called again, later documents use the new faces.
    pub fn set_fonts(faces: &[&'static [u8]]) {
        FONTS.with(|f| *f.borrow_mut() = faces.to_vec());
        again();
    }

    /// One more, for the scripts it's for.
    pub fn add_font(face: fonts::WebFace, bytes: &'static [u8]) {
        EXTRAS.with(|e| e.borrow_mut().push((face, bytes)));
        again();
    }

    fn context() -> blitz_dom::FontContext {
        FONTS.with(|f| EXTRAS.with(|e| fonts::build_font_context(&f.borrow(), &e.borrow())))
    }

    fn again() {
        STATE.with(|s| {
            if let Some(state) = s.borrow_mut().as_mut() {
                state.font_ctx = context();
            }
        });
    }

    pub(crate) fn start() -> (Tx, f64) {
        let t0 = Instant::now();
        let missing = STATE.with(|s| s.borrow().is_none());
        if missing {
            let state = WorkerState::new(context());
            STATE.with(|s| *s.borrow_mut() = Some(state));
        }
        (Tx(()), t0.elapsed().as_secs_f64() * 1000.0)
    }

    pub(crate) fn start_pair() -> (Tx, Tx, f64) {
        let (tx, ms) = start();
        (Tx(()), tx, ms)
    }

    impl Tx {
        /// Never fails; the native sender's shape.
        pub(crate) fn send(&self, cmd: WorkerCmd) -> Result<(), ()> {
            match cmd {
                WorkerCmd::PaintTileThen { .. } | WorkerCmd::Relayout { then: Some(_), .. } | WorkerCmd::Accessible { then: Some(_), .. } => {
                    LATER.with(|l| l.borrow_mut().push_back(cmd));
                    tick();
                }
                // Also taken out of the queue: work for a document that's gone.
                WorkerCmd::DropDoc { doc_id } => {
                    LATER.with(|l| l.borrow_mut().retain(|c| doc_of(c) != Some(doc_id)));
                    run(cmd);
                }
                cmd => run(cmd),
            }
            Ok(())
        }
    }

    /// A command's answer, there once `send` returned or never: a command that trapped leaves its
    /// reply channel open, and waiting on it would spin the page for ever.
    pub(crate) fn answer<T>(rx: &mpsc::Receiver<T>) -> Result<T, mpsc::RecvError> {
        rx.try_recv().map_err(|_| mpsc::RecvError)
    }

    fn doc_of(cmd: &WorkerCmd) -> Option<u64> {
        match cmd {
            WorkerCmd::PaintTileThen { doc_id, .. } | WorkerCmd::Relayout { doc_id, .. } | WorkerCmd::Accessible { doc_id, .. } => Some(*doc_id),
            _ => None,
        }
    }

    /// One command, caught: the browser's build aborts on a panic (a trap in the page's thread),
    /// and a deep document can run out of the page's stack, but both reach JavaScript as an
    /// exception, which the call through it turns into an error here. As after a caught panic on
    /// native, the documents stay, the caller finds no answer (`answer`) and falls back, and later
    /// messages still render. What the trapped frames held is never freed.
    fn run(cmd: WorkerCmd) {
        // Asked from inside a command (a wake that asked at once): no answer, as if closed.
        let Some(mut state) = STATE.with(|s| s.borrow_mut().take()) else { return };
        // A relayout on its way is told it won't land (its view paints nothing until it's told).
        let relayout = match &cmd {
            WorkerCmd::Relayout { reply, .. } => Some(reply.clone()),
            _ => None,
        };
        let mut job = Some(cmd);
        let done = {
            let mut call = || {
                if let Some(cmd) = job.take() {
                    state.handle(cmd);
                }
            };
            // A closure JavaScript calls during this block only (wasm-bindgen refuses it after).
            let closure = wasm_bindgen::prelude::ScopedClosure::borrow_mut(&mut call);
            closure.as_ref().unchecked_ref::<js_sys::Function>().call0(&JsValue::UNDEFINED).is_ok()
        };
        if !done && let Some(reply) = relayout {
            let _ = reply.send(None).ok();
        }
        STATE.with(|s| *s.borrow_mut() = Some(state));
    }

    /// The next piece of work nobody waits for, from a task of its own.
    fn tick() {
        if TICKING.replace(true) {
            return;
        }
        let next = Closure::once_into_js(|| {
            TICKING.set(false);
            let cmd = LATER.with(|l| l.borrow_mut().pop_front());
            if let Some(cmd) = cmd {
                if LATER.with(|l| !l.borrow().is_empty()) {
                    tick();
                }
                run(cmd);
            }
        });
        let set = web_sys::window().is_some_and(|w| w.set_timeout_with_callback_and_timeout_and_arguments_0(next.unchecked_ref(), 0).is_ok());
        if !set {
            TICKING.set(false);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::{add_font, set_fonts};
#[cfg(target_arch = "wasm32")]
pub(crate) use web::{Tx, answer, start, start_pair};
