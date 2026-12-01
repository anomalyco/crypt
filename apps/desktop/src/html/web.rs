//! The reader's HTML in a browser: one message at a time, each in a task of its own on the page's
//! one thread, so a frame and an input event fit between any two; and remote pictures through
//! the service, which fetches them by the desktop's rules (public https addresses only).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, Mutex, mpsc};

use inbox_html::{HtmlEngine, WebFace};

use super::{AT_ONCE, Arrival, Done, GROUP_MS, Job, MAX_IMAGE, MAX_TOTAL, MAX_URLS, allowed, prepare, refused};

type Wake = Arc<dyn Fn() + Send + Sync>;

struct Worker {
    rx: mpsc::Receiver<Job>,
    still: Arc<Mutex<HashMap<String, u64>>>,
    done: mpsc::Sender<Done>,
    wake: Wake,
    engine: HtmlEngine,
    queue: Vec<Job>,
    /// The open conversation's documents go to the app together, as on native.
    open: Vec<Done>,
    open_ms: f64,
    waiting: bool,
    /// Faces asked for, and whether each has come (or can't): a message waits for its own.
    faces: HashMap<WebFace, bool>,
    held: Vec<Job>,
}

/// Where a face is on the service.
fn file(face: WebFace) -> &'static str {
    match face {
        WebFace::Emoji => "fonts/NotoColorEmoji.ttf",
        WebFace::Arabic => "fonts/NotoSansArabic.ttf",
        WebFace::Hebrew => "fonts/NotoSansHebrew.ttf",
        WebFace::Thai => "fonts/NotoSansThai.ttf",
        WebFace::Devanagari => "fonts/NotoSansDevanagari.ttf",
        WebFace::Cjk => "fonts/DroidSansFallbackFull.ttf",
        WebFace::Korean => "fonts/NanumGothic.ttf",
    }
}

/// Fetches a face once; the messages waiting for it are laid out when it's here, or without it.
fn face(which: WebFace) {
    wasm_bindgen_futures::spawn_local(async move {
        if let Some(bytes) = crate::web::get(file(which)).await {
            inbox_html::add_font(which, Box::leak(bytes.into_boxed_slice()));
        }
        WORKER.with_borrow_mut(|w| {
            if let Some(w) = w.as_mut() {
                w.faces.insert(which, true);
                w.queue.append(&mut w.held);
            }
        });
        asked();
    });
}

thread_local! {
    static WORKER: RefCell<Option<Worker>> = const { RefCell::new(None) };
}

pub(super) fn serve(rx: mpsc::Receiver<Job>, still: Arc<Mutex<HashMap<String, u64>>>, done: mpsc::Sender<Done>, wake: Wake) {
    inbox_html::set_code_rule(crate::mail::machine::code_line);
    inbox_html::set_code_runs(crate::mail::machine::code_runs);
    inbox_html::set_reader_link_prefix(crate::mail::machine::reader_links());
    WORKER.with_borrow_mut(|w| *w = Some(Worker { rx, still, done, wake, engine: HtmlEngine::new(), queue: Vec::new(), open: Vec::new(), open_ms: 0.0, waiting: false, faces: HashMap::new(), held: Vec::new() }));
}

/// A preparation was asked for.
pub(super) fn asked() {
    let start = WORKER.with_borrow_mut(|w| w.as_mut().is_some_and(|w| !std::mem::replace(&mut w.waiting, true)));
    if start {
        later();
    }
}

fn later() {
    let _task = rune::task::spawn("html-prepare", step);
}

/// One message.
fn step() {
    let more = WORKER.with_borrow_mut(|w| {
        let Some(w) = w.as_mut() else { return false };
        for job in w.rx.try_iter() {
            w.held.retain(|j| j.id != job.id);
            w.queue.retain(|j| j.id != job.id);
            w.queue.push(job);
        }
        for job in std::mem::take(&mut w.queue) {
            let mut here = true;
            for f in WebFace::needed(&job.html.html) {
                let came = *w.faces.entry(f).or_insert_with(|| {
                    face(f);
                    false
                });
                here &= came;
            }
            if here { w.queue.push(job) } else { w.held.push(job) }
        }
        // The open conversation's first, then what's read ahead in the order asked; none the
        // cursor has left or a newer preparation replaced.
        w.queue.sort_by_key(|j| j.ahead);
        if let Ok(still) = w.still.lock() {
            w.queue.retain(|j| still.get(&j.id) == Some(&j.serial));
        }
        if !w.queue.is_empty() {
            let job = w.queue.remove(0);
            let ahead = job.ahead;
            let done = prepare(&w.engine, job);
            if ahead {
                let _sent = w.done.send(done);
                (w.wake)();
            } else {
                w.open_ms += done.ms;
                w.open.push(done);
            }
        }
        let last = w.queue.first().is_none_or(|j| j.ahead);
        if !w.open.is_empty() && (last || w.open_ms >= GROUP_MS) {
            for done in w.open.drain(..) {
                let _sent = w.done.send(done);
            }
            w.open_ms = 0.0;
            (w.wake)();
        }
        w.waiting = !w.queue.is_empty();
        w.waiting
    });
    if more {
        later();
    }
}

/// A picture to download, for the message it's in.
struct Picture {
    url: String,
    of: Rc<Pictures>,
}

/// One message's downloads: how many are left, and what they have weighed.
struct Pictures {
    id: String,
    tx: mpsc::Sender<(String, Arrival)>,
    wake: Wake,
    left: Cell<usize>,
    total: Cell<usize>,
}

thread_local! {
    static PICTURES: RefCell<VecDeque<Picture>> = const { RefCell::new(VecDeque::new()) };
    static FETCHING: Cell<usize> = const { Cell::new(0) };
}

/// Downloads a message's blocked pictures, reporting each as it arrives: AT_ONCE at a time for the
/// whole page, whatever it shows (the service keeps a device to a share of its connections).
pub(super) fn fetch(id: String, urls: Vec<String>, blocked: std::collections::HashSet<String>, tx: mpsc::Sender<(String, Arrival)>, wake: Wake) {
    let mut seen = std::collections::HashSet::new();
    let urls: Vec<String> = urls.into_iter().filter(|u| allowed(u, false) && !refused(u, &blocked) && seen.insert(u.clone())).take(MAX_URLS).collect();
    if urls.is_empty() {
        if tx.send((id, Arrival::Done)).is_ok() {
            wake();
        }
        return;
    }
    let of = Rc::new(Pictures { id, tx, wake, left: Cell::new(urls.len()), total: Cell::new(0) });
    // Ahead of those still waiting: this is the message being read.
    PICTURES.with_borrow_mut(|p| urls.into_iter().rev().for_each(|url| p.push_front(Picture { url, of: of.clone() })));
    while FETCHING.get() < AT_ONCE && PICTURES.with_borrow(|p| !p.is_empty()) {
        FETCHING.set(FETCHING.get() + 1);
        let Some(first) = PICTURES.with_borrow_mut(VecDeque::pop_front) else { break };
        wasm_bindgen_futures::spawn_local(async move {
            let mut next = Some(first);
            while let Some(Picture { url, of }) = next {
                let bytes = crate::web::get(&format!("/api/image?url={}", crate::web::encode(&url))).await;
                let kept = bytes.filter(|b| b.len() <= MAX_IMAGE && of.total.get() + b.len() <= MAX_TOTAL && !inbox_html::image_too_large(b));
                if let Some(b) = &kept {
                    of.total.set(of.total.get() + b.len());
                }
                let mut heard = of.tx.send((of.id.clone(), Arrival::Some(vec![(url, kept)]))).is_ok();
                of.left.set(of.left.get() - 1);
                if of.left.get() == 0 {
                    heard |= of.tx.send((of.id.clone(), Arrival::Done)).is_ok();
                }
                if heard {
                    (of.wake)();
                }
                next = PICTURES.with_borrow_mut(VecDeque::pop_front);
            }
            FETCHING.set(FETCHING.get() - 1);
        });
    }
}
