//! Sender HTML in the reader. One `HtmlEngine`, made on a thread of its own at launch (its font
//! index takes tens of milliseconds) and shared. A message's HTML is prepared on that thread
//! when it arrives and again when the look changes (appearance, text size, the
//! reader's width) or the person asks for its images; the reader shows the result in place of
//! the display text, or the display text when the renderer says the HTML would read worse
//! (its fallback verdict) or fails. A conversation that lands with its HTML already here is
//! prepared on the interface thread before the frame (under a millisecond for most mail), so it
//! opens formatted. Documents are kept by message: the open conversation's, the ones read ahead
//! of the cursor (`Mail::html_ahead`, prepared after the open conversation's on the same
//! worker, skipped once the cursor has moved on) and the last few shown, whose tiles go.
//!
//! Remote images load only for a message the person asks to show them for, and only here:
//! `fetch` downloads the addresses the renderer reported blocked, https only, into memory, and
//! the message is prepared again with a fetcher that serves those bytes and nothing else.

use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock, mpsc};
use std::time::Duration;

use rune::time::Instant;

use inbox_api::{ContentState, Key};
use inbox_html::{BaseStyle, DarkModePolicy, FetchedAsset, HtmlEngine, PrepareError, PrepareOptions, PreparedHtml, RemoteContentPolicy, RemoteFetcher, SurfaceMode};
use inbox_html_rune::HtmlViewState;

use crate::mail::Mail;

#[cfg(not(target_arch = "wasm32"))]
mod batch;
#[cfg(not(target_arch = "wasm32"))]
pub use batch::batch;
#[cfg(target_arch = "wasm32")]
mod web;

/// What a preparation depends on besides the message.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    /// The width the message is laid out at, in points.
    pub width: f32,
    /// Pixels per point: the display's scale times the text size.
    pub scale: f32,
    pub style: BaseStyle,
    /// The message's quoted history is open: its whole HTML is laid out, not the cut.
    pub whole: bool,
    /// Its long code is folded ("Show all N lines"): machine mail, until that's pressed.
    pub fold: bool,
}

/// What the reader shows for an HTML message.
pub enum Shown<'a> {
    /// Not prepared yet: hold its space.
    Waiting,
    Html(&'a HtmlViewState),
    /// The display text: the renderer's verdict, a failure, or the person's choice.
    Text,
}

enum Ready {
    Html(Box<HtmlViewState>),
    Text,
}

struct Entry {
    ready: Option<Ready>,
    /// The look and pictures `ready` was prepared with: None, its remote pictures blocked;
    /// Some((n, pending)), allowed, with the n that had arrived and whether downloads are in flight.
    made: Option<(Look, Option<(usize, bool)>)>,
    /// The same for the newest preparation asked for.
    asked: Option<(Look, Option<(usize, bool)>)>,
    serial: u64,
    blocked: Vec<String>,
    /// The keys of the pictures the message's pass found to be trackers
    /// (`PreparedHtml::picture_trackers`): never requested, not even as a redirect's target.
    refused: Vec<String>,
    /// How many of `blocked` are pictures someone would see (`PreparedHtml::blocked_pictures`).
    pictures: usize,
    /// The document's own size (`PreparedHtml::approx_bytes`), measured once where it was made.
    bytes: usize,
}

/// What Show downloaded for one message, kept for the session (`PICTURES_KEPT` bytes in all).
#[derive(Default)]
struct Pictures {
    /// The pictures that arrived, each behind an `Arc` so cloning the map on batch arrivals
    /// clones 8-byte pointers instead of deep-copying tens of megabytes on the UI thread.
    got: Arc<HashMap<String, Arc<Vec<u8>>>>,
    /// The addresses that couldn't be fetched (refused, failed, too large, timed out).
    failed: HashSet<String>,
    /// How many addresses were asked for.
    asked: usize,
    /// Downloads still running.
    loading: bool,
    /// True when started as a background read-ahead prefetch (capped separately from open fetches).
    prefetch: bool,
    bytes: usize,
    /// When it was last wanted, for keeping the most recent.
    used: u64,
}

/// What a message's picture download reports, as it goes.
enum Arrival {
    /// Pictures that arrived (bytes) or failed (None) since the last report.
    Some(Vec<(String, Option<Vec<u8>>)>),
    /// Everything asked for has arrived, failed or run out of time.
    Done,
}

/// How a message's remote pictures stand, for the reader's line in its header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PictureCounts {
    /// Addresses the message's pictures come from (https; others are never fetched).
    pub total: usize,
    pub arrived: usize,
    pub failed: usize,
    /// Still downloading.
    pub loading: usize,
}

/// Bytes of downloaded pictures kept across conversations in a session.
const PICTURES_KEPT: usize = 64 * 1024 * 1024;
/// Disk cache ceiling for downloaded remote images under the profile's `image-cache/` folder.
#[cfg(not(target_arch = "wasm32"))]
const DISK_CACHE_BYTES: usize = 64 * 1024 * 1024;
/// Maximum cached URL -> intrinsic `(width, height)` entries kept in memory and on disk.
const URL_DIMS_MAX: usize = 4096;
/// How often a download reports what arrived after the initial in-viewport flush.
const REPORT_EVERY: Duration = Duration::from_millis(200);
/// Early flush for partial in-viewport arrivals so fast images still paint before the 150 ms hold ends.
#[cfg(not(target_arch = "wasm32"))]
const EARLY_REPORT_AT: Duration = Duration::from_millis(95);
/// Maximum time the reader holds initial reveal of the first screenful for in-viewport images.
const REVEAL_IMAGE_HOLD: Duration = Duration::from_millis(150);
/// Concurrent background image prefetches around the list cursor (unmetered only).
const MAX_PREFETCH_FETCHES: usize = 2;
/// Concurrent HTTP connections for background image prefetch (yields bandwidth to open messages).
#[cfg(not(target_arch = "wasm32"))]
const AT_ONCE_PREFETCH: usize = 3;

/// Deterministic 128-bit hash of a URL string (two independent 64-bit FNV-1a/SplitMix lanes),
/// used to key disk cache files and `dims.tsv` without ever writing plaintext URLs to disk.
fn url_hash(url: &str) -> [u8; 16] {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for &b in url.trim().as_bytes() {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x0100_0000_01b3);
        h2 = h2.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ u64::from(b).wrapping_add(0x517c_c1b7_2722_0a95);
        h2 = h2.rotate_left(19);
    }
    h1 ^= h1 >> 33;
    h1 = h1.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h1 ^= h1 >> 33;
    h2 ^= h2 >> 30;
    h2 = h2.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h2 ^= h2 >> 31;
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&h1.to_le_bytes());
    out[8..].copy_from_slice(&h2.to_le_bytes());
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn hex16(h: &[u8; 16]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(32);
    for &b in h {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0xf) as usize] as char);
    }
    s
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_hex16(s: &str) -> Option<[u8; 16]> {
    let b = s.as_bytes();
    if b.len() != 32 {
        return None;
    }
    let mut out = [0u8; 16];
    for i in 0..16 {
        let hi = (b[i * 2] as char).to_digit(16)?;
        let lo = (b[i * 2 + 1] as char).to_digit(16)?;
        out[i] = ((hi << 4) | lo) as u8;
    }
    Some(out)
}

/// Shared cross-message URL image cache (in-memory LRU + optional profile disk cache) and
/// intrinsic `(width, height)` index. All disk I/O runs strictly on background threads.
struct UrlImageCache {
    bytes: HashMap<[u8; 16], (Arc<Vec<u8>>, u64)>,
    total_bytes: usize,
    dims: HashMap<[u8; 16], (u32, u32)>,
    tick: u64,
    #[cfg(not(target_arch = "wasm32"))]
    cache_dir: Option<PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    disk_writes: u32,
}

impl UrlImageCache {
    fn new(cache_dir: Option<PathBuf>) -> Self {
        #[cfg(target_arch = "wasm32")]
        let _ = cache_dir;
        Self {
            bytes: HashMap::new(),
            total_bytes: 0,
            dims: HashMap::new(),
            tick: 0,
            #[cfg(not(target_arch = "wasm32"))]
            cache_dir,
            #[cfg(not(target_arch = "wasm32"))]
            disk_writes: 0,
        }
    }

    /// Background-thread initialization: loads persisted URL-hash -> intrinsic dims from `dims.tsv`
    /// and enforces the 64 MiB disk ceiling without touching the UI thread.
    #[cfg(not(target_arch = "wasm32"))]
    fn load_disk_index(cache: &RwLock<Self>) {
        let Some(dir) = cache.read().ok().and_then(|g| g.cache_dir.clone()) else { return };
        if let Ok(raw) = std::fs::read_to_string(dir.join("dims.tsv")) {
            let mut loaded = Vec::new();
            for line in raw.lines().take(URL_DIMS_MAX) {
                let mut parts = line.split('\t');
                let (Some(k), Some(w), Some(h)) = (parts.next(), parts.next(), parts.next()) else { continue };
                if let (Some(key), Ok(w), Ok(h)) = (parse_hex16(k), w.parse::<u32>(), h.parse::<u32>())
                    && w > 0
                    && h > 0
                {
                    loaded.push((key, w, h));
                }
            }
            if !loaded.is_empty()
                && let Ok(mut g) = cache.write()
            {
                for (key, w, h) in loaded {
                    g.dims.entry(key).or_insert((w, h));
                }
            }
        }
        prune_disk_cache(&dir);
    }

    fn get_dims(&self, url: &str) -> Option<(u32, u32)> {
        self.dims.get(&url_hash(url)).copied()
    }

    fn has_mem_or_disk(&self, url: &str) -> bool {
        let key = url_hash(url);
        if self.bytes.contains_key(&key) {
            return true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = &self.cache_dir {
            return dir.join(format!("{}.img", hex16(&key))).is_file();
        }
        false
    }

    fn insert_mem(&mut self, key: [u8; 16], data: Arc<Vec<u8>>) -> bool {
        let mut dims_added = false;
        if let Some((w, h)) = inbox_html::image_size(&data)
            && w > 0
            && h > 0
        {
            if self.dims.len() >= URL_DIMS_MAX && !self.dims.contains_key(&key) {
                self.dims.clear();
            }
            dims_added = self.dims.insert(key, (w, h)) != Some((w, h));
        }
        let len = data.len();
        if len <= PICTURES_KEPT / 2 {
            self.tick = self.tick.wrapping_add(1);
            if let Some((old, _)) = self.bytes.insert(key, (data, self.tick)) {
                self.total_bytes = self.total_bytes.saturating_sub(old.len());
            }
            self.total_bytes += len;
            while self.total_bytes > PICTURES_KEPT {
                let Some(victim) = self.bytes.iter().min_by_key(|(_, (_, t))| *t).map(|(k, _)| *k) else { break };
                if let Some((old, _)) = self.bytes.remove(&victim) {
                    self.total_bytes = self.total_bytes.saturating_sub(old.len());
                }
            }
        }
        dims_added
    }

    /// Background-thread read: checks RAM first, then the profile's `image-cache/` folder.
    fn get_or_disk(cache: &RwLock<Self>, url: &str) -> Option<Arc<Vec<u8>>> {
        let key = url_hash(url);
        #[cfg(not(target_arch = "wasm32"))]
        let disk_path = {
            let guard = cache.read().ok()?;
            if let Some((b, _)) = guard.bytes.get(&key) {
                return Some(Arc::clone(b));
            }
            guard.cache_dir.as_ref().map(|d| d.join(format!("{}.img", hex16(&key))))
        };
        #[cfg(target_arch = "wasm32")]
        {
            let guard = cache.read().ok()?;
            return guard.bytes.get(&key).map(|(b, _)| Arc::clone(b));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = disk_path?;
            let raw = std::fs::read(&path).ok()?;
            if raw.is_empty() || raw.len() > MAX_IMAGE || inbox_html::image_too_large(&raw) {
                return None;
            }
            let arc = Arc::new(raw);
            if let Ok(mut guard) = cache.write() {
                guard.insert_mem(key, Arc::clone(&arc));
            }
            Some(arc)
        }
    }

    /// Background-thread store: records bytes and intrinsic dims in RAM, and persists to disk.
    fn put(cache: &RwLock<Self>, url: &str, data: Arc<Vec<u8>>, staging: Option<&std::path::Path>) {
        let key = url_hash(url);
        #[cfg(target_arch = "wasm32")]
        {
            let _ = staging;
            if let Ok(mut guard) = cache.write() {
                guard.insert_mem(key, data);
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (dir, dims_snapshot, should_prune) = {
                let Ok(mut guard) = cache.write() else { return };
                let dims_added = guard.insert_mem(key, Arc::clone(&data));
                let dir = staging.and(guard.cache_dir.clone());
                let dims_snap = if dims_added && dir.is_some() {
                    Some(guard.dims.iter().map(|(k, (w, h))| (*k, *w, *h)).collect::<Vec<_>>())
                } else {
                    None
                };
                let prune = if dir.is_some() {
                    guard.disk_writes = guard.disk_writes.wrapping_add(1);
                    guard.disk_writes.is_multiple_of(32)
                } else {
                    false
                };
                (dir, dims_snap, prune)
            };
            let (Some(dir), Some(staging)) = (dir, staging) else { return };
            let target = dir.join(format!("{}.img", hex16(&key)));
            if !target.exists() {
                let tmp = staging.join(format!("{}.tmp", hex16(&key)));
                if std::fs::write(&tmp, data.as_slice()).is_ok() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _p = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
                    }
                    let _r = std::fs::rename(&tmp, &target);
                }
            }
            if let Some(entries) = dims_snapshot {
                let mut text = String::with_capacity(entries.len() * 44);
                for (k, w, h) in entries {
                    use std::fmt::Write;
                    let _w = writeln!(text, "{}\t{w}\t{h}", hex16(&k));
                }
                let tmp = staging.join("dims.tsv.tmp");
                if std::fs::write(&tmp, text.as_bytes()).is_ok() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _p = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
                    }
                    let _r = std::fs::rename(&tmp, dir.join("dims.tsv"));
                }
            }
            if should_prune {
                prune_disk_cache(&dir);
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn prune_disk_cache(dir: &std::path::Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
    let mut total: u64 = 0;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("img") {
            continue;
        }
        if let Ok(m) = entry.metadata() {
            let len = m.len();
            let mt = m.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            total = total.saturating_add(len);
            files.push((p, len, mt));
        }
    }
    if total <= DISK_CACHE_BYTES as u64 {
        return;
    }
    files.sort_by_key(|(_, _, mt)| *mt);
    for (p, len, _) in files {
        if total <= DISK_CACHE_BYTES as u64 {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

struct Job {
    id: String,
    serial: u64,
    /// Read ahead of the cursor: made after the open conversation's.
    ahead: bool,
    html: Arc<crate::mail::Body>,
    look: Look,
    wants_images: bool,
    images: Option<Arc<HashMap<String, Arc<Vec<u8>>>>>,
    url_cache: Arc<RwLock<UrlImageCache>>,
    refused_keys: Arc<HashSet<String>>,
    fixture: bool,
    /// True while more remote images are still in flight (keep reserved boxes, don't degrade yet).
    images_pending: bool,
    /// A message whose design width isn't known yet: the least and most width a design is laid
    /// out at, so its first preparation lays a design out at its own width
    /// (`PrepareOptions::design_room`), not at the text column and then again.
    room: Option<[f32; 2]>,
    /// The reader's height (`Html::set_screen_height`).
    screen: Option<f32>,
}

struct Done {
    id: String,
    serial: u64,
    look: Look,
    images: Option<(usize, bool)>,
    result: Result<PreparedHtml, PrepareError>,
    ms: f64,
    /// `PreparedHtml::approx_bytes`, asked here: it's a round trip to the document's worker,
    /// which on the interface thread waited behind whatever the worker was preparing (up to
    /// 117 ms 0.73 s after a key, the read-ahead's next document: 6, the worst frames).
    bytes: usize,
}

pub struct Html {
    reflowed: bool,
    jobs: mpsc::Sender<Job>,
    done: mpsc::Receiver<Done>,
    fetched_tx: mpsc::Sender<(String, Arrival)>,
    fetched: mpsc::Receiver<(String, Arrival)>,
    wake: Arc<dyn Fn() + Send + Sync>,
    entries: HashMap<String, Entry>,
    /// The conversation the entries belong to.
    key: Option<Key>,
    /// Each message's downloaded pictures, by message id, kept for the session.
    pictures: HashMap<String, Pictures>,
    /// Senders (lower-case addresses) whose pictures show without asking when auto-load is off.
    trusted: HashSet<String>,
    /// Messages in the open conversation for which remote images are allowed (auto or explicit),
    /// recorded before fetch starts so the "Images hidden" row never flashes on first paint.
    auto_wanted: HashSet<String>,
    /// For a message just laid out again with more pictures: previous accessibility nodes and
    /// height so the reader keeps its scroll position steady (`follow` / `scroll_delta`).
    before: HashMap<String, (std::rc::Rc<Vec<inbox_html::A11yNode>>, f32)>,
    tick: u64,
    serial: u64,
    /// Bumped whenever what the reader shows for a message changes.
    pub revision: u64,
    /// Documents installed so far (a message laid out, or laid out again): the reader's find
    /// asks for marks again when it changes.
    installs: u64,
    /// The link under the pointer, shown quietly at the reader's foot.
    pub hover: Option<String>,
    /// The link the keys are on, if any (`link_for_focus`).
    pub focus_link: Option<String>,
    /// The messages of the open conversation laid out now (`sync`'s `current`).
    shown_ids: Vec<String>,
    /// A link whose words name another address than where it goes, pressed once: the foot asks
    /// before it opens.
    pub confirm: Option<String>,
    /// A link that won't open here (not http, https or mailto), pressed: the foot says why.
    pub refused: Option<String>,
    /// Pixels per point of the frame being drawn, which the view keeps current.
    scale: Cell<f32>,
    /// How tall the reader is (points), when the app has said: a message's preparation paints
    /// only the tiles that fill it, so it opens sooner.
    screen: Option<f32>,
    /// Fixture profiles trust only the test certificate authority and loopback hosts.
    fixture_ca: Option<PathBuf>,
    fixture: bool,
    /// Milliseconds the last preparation took, for INBOX_METRICS.
    pub last_ms: Option<f64>,
    /// The height each message had when last prepared, by width, kept across conversations
    /// (at most `HEIGHTS`), so a reader can hold a body's exact space before it's prepared.
    heights: HashMap<(String, u32), f32>,
    /// The open conversation's messages past `KEPT_BYTES` / `OPEN_DOCS` from where the reader is:
    /// shown as text until it comes near them.
    over: HashSet<String>,
    budget_seen: (usize, usize),
    /// The last formatted message seen in the reader's window: the budget's anchor while the
    /// reader rests.
    anchor: Option<String>,
    /// What the last sync of the open conversation wanted.
    held: HashSet<String>,
    /// The preparation each message still wants (its serial), shared with the worker, which
    /// skips a job no longer wanted (the cursor moved on).
    wanted: Arc<Mutex<HashMap<String, u64>>>,
    /// Messages shown lately, newest first: their documents are kept (tiles released) so going
    /// back shows them at once.
    recent: VecDeque<String>,
    /// Find's query while the reader's find is open, the messages searched, and the current
    /// match (in one message at a time).
    finding: Option<String>,
    found: HashSet<String>,
    current_match: HashMap<String, usize>,
    /// Each message's design width once known (None: prose-like), kept across conversations
    /// (at most `HEIGHTS`), so its next preparation is at the right width the first time.
    designs: HashMap<String, Option<f32>>,
    /// The open conversation's messages prepared with one painted tile (`LONG_CONVERSATION`).
    lone: HashSet<String>,
    /// The anchor and the two messages nearest it (they keep a first tile when idle).
    near: Vec<String>,
    /// Messages the HTML engine panicked on (shown as their text; `engine_panicked`).
    panicked: HashSet<String>,
    /// A wake is due to let idle documents' tiles go.
    trim_wake: Arc<std::sync::atomic::AtomicBool>,
    /// Shared cross-message remote image cache (RAM + disk) and intrinsic `(width, height)` map.
    url_cache: Arc<RwLock<UrlImageCache>>,
    /// Brief (<= 150 ms) initial reveal holds per message while in-viewport images finish loading.
    reveal_holds: HashMap<String, Instant>,
    /// Messages whose initial paint has already been revealed in the current open conversation
    /// (never re-hidden once shown).
    revealed: HashSet<String>,
}

/// How many recently shown messages keep their documents (bounded by `RECENT_BYTES`, with first-screen
/// painted tiles kept warm within `AHEAD_TILE_BYTES` so reopening paints in frame 0).
/// INBOX_HTML_RECENT overrides it, to measure.
const RECENT: usize = 12;
/// Bytes the recently shown documents may hold together (each its approx_bytes and its live
/// tiles), least recently shown going first.
const RECENT_BYTES: usize = 64 * 1024 * 1024;
/// The most of one conversation prepared at once, in the HTML it lays out and in messages: a
/// thread of thousands of large unread messages (each 200 KB one is about 17 MB laid out and
/// 25 ms to prepare) is prepared outward from where the reader is, the rest showing its text
/// until the reader comes near it. Ordinary conversations are far inside it.
const OPEN_DOCS: usize = 16;
/// What one conversation's prepared documents may keep together (their `approx_bytes`): the
/// same 64 MB as the recently shown ones. A 200 KB long-thread message keeps about 17 MB, so a
/// thread of them holds three or four at a time, nearest the reader first.
const KEPT_BYTES: usize = RECENT_BYTES;
/// A message not prepared yet is counted at this many bytes kept per byte of its HTML: the
/// real set's documents keep 37 at the median and 77 at most, a 200 KB long-thread message 85.
const EST_PER_HTML_BYTE: usize = 80;
/// Past this many formatted messages, a conversation's messages away from the reader are
/// prepared with one painted tile.
const LONG_CONVERSATION: usize = 4;
/// A conversation's formatted messages reach the reader together (one frame, not one each),
/// in groups once they've taken this long to prepare, so a long one fills in as it goes.
const GROUP_MS: f64 = 50.0;
/// The painted first screens the documents prepared ahead may keep together.
const AHEAD_TILE_BYTES: usize = 16 * 1024 * 1024;

fn recent_limit() -> usize {
    std::env::var("INBOX_HTML_RECENT").ok().and_then(|v| v.parse().ok()).unwrap_or(RECENT)
}

/// Lays out one message.
fn prepare(engine: &HtmlEngine, job: Job) -> Done {
    let started = Instant::now();
    let mut opts = options(&job.look, None);
    let dims_cache = Arc::clone(&job.url_cache);
    opts.known_image_dims = Some(Arc::new(move |url: &str| dims_cache.read().ok().and_then(|c| c.get_dims(url))));
    if job.wants_images {
        opts.remote_content = RemoteContentPolicy::Allowed(Arc::new(CachedFetcher {
            local: job.images.clone(),
            shared: Arc::clone(&job.url_cache),
            blocked: Arc::clone(&job.refused_keys),
            fixture: job.fixture,
        }));
    }
    opts.images_pending = job.images_pending;
    opts.design_room = job.room;
    opts.first_screen_pt = job.screen;
    let source = if job.look.whole {
        job.html.whole()
    } else if job.look.fold {
        job.html.folded()
    } else {
        &job.html.html
    };
    // Laying out one message never stops the worker for the rest (shield): a panic
    // outside the engine's own catch is that message's failure.
    let result = crate::mail::shield::quietly("measure", || {
        crate::mail::shield::inject_bytes("measure", source);
        engine.prepare(source, &job.html.inline, &opts)
    })
    .unwrap_or(Err(PrepareError::EnginePanic));
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    // A design laid out at its own width was made at that width.
    let mut look = job.look;
    if let Ok(doc) = &result {
        look.width = doc.width_pt();
    }
    let bytes = result.as_ref().map_or(0, PreparedHtml::approx_bytes);
    let made_images = job.wants_images.then(|| (job.images.as_ref().map_or(0, |m| m.len()), job.images_pending));
    Done { id: job.id, serial: job.serial, look, images: made_images, result, ms, bytes }
}

/// How many prepared heights `Html` remembers.
const HEIGHTS: usize = 2048;

impl Html {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>, fixture: bool, fixture_ca: Option<PathBuf>, cache_dir: Option<PathBuf>) -> Html {
        let (jobs, rx) = mpsc::channel::<Job>();
        let wanted: Arc<Mutex<HashMap<String, u64>>> = Arc::new(Mutex::new(HashMap::new()));
        let still = wanted.clone();
        let (done_tx, done) = mpsc::channel();
        let (fetched_tx, fetched) = mpsc::channel();
        let url_cache = Arc::new(RwLock::new(UrlImageCache::new(cache_dir)));
        #[cfg(not(target_arch = "wasm32"))]
        let url_cache_bg = Arc::clone(&url_cache);
        let wake2 = wake.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let _spawned = std::thread::Builder::new().name("html-prepare".into()).spawn(move || {
            UrlImageCache::load_disk_index(&url_cache_bg);
            // Machine mail's code lines: the reader's rule, one for plain text and HTML.
            inbox_html::set_code_rule(crate::mail::machine::code_line);
            inbox_html::set_code_runs(crate::mail::machine::code_runs);
            inbox_html::set_reader_link_prefix(crate::mail::machine::reader_links());
            let engine = HtmlEngine::new();
            wake2();
            while let Ok(first) = rx.recv() {
                // Only the newest preparation of each message is worth making.
                let mut queue = vec![first];
                queue.extend(rx.try_iter());
                let mut newest: Vec<Job> = Vec::new();
                for job in queue {
                    newest.retain(|j| j.id != job.id);
                    newest.push(job);
                }
                // The open conversation's first, then what's read ahead in the order asked.
                newest.sort_by_key(|j| j.ahead);
                // The open conversation's documents go to the app together, with one wake, so a
                // conversation of three formatted messages appears in one frame, not three.
                let mut open: Vec<Done> = Vec::new();
                let mut open_ms = 0.0f64;
                let flush = |open: &mut Vec<Done>| -> bool {
                    if open.is_empty() {
                        return true;
                    }
                    for done in open.drain(..) {
                        if done_tx.send(done).is_err() {
                            return false;
                        }
                    }
                    wake2();
                    true
                };
                for job in newest {
                    if job.ahead && !flush(&mut open) {
                        return;
                    }
                    // The cursor moved on, or a newer preparation was asked for.
                    if still.lock().ok().and_then(|w| w.get(&job.id).copied()) != Some(job.serial) {
                        if std::env::var_os("INBOX_HTML_DEBUG_BUDGET").is_some() {
                            eprintln!("inbox: html budget: skipped {} serial {}", &job.id[job.id.len().saturating_sub(6)..], job.serial);
                        }
                        continue;
                    }
                    let ahead = job.ahead;
                    let done = prepare(&engine, job);
                    if !ahead {
                        open_ms += done.ms;
                        open.push(done);
                        if open_ms >= GROUP_MS {
                            open_ms = 0.0;
                            if !flush(&mut open) {
                                return;
                            }
                        }
                        continue;
                    }
                    if done_tx.send(done).is_err() {
                        return;
                    }
                    wake2();
                }
                if !flush(&mut open) {
                    return;
                }
            }
        });
        #[cfg(target_arch = "wasm32")]
        web::serve(rx, still, done_tx, wake2);
        Html {
            jobs,
            done,
            fetched_tx,
            fetched,
            wake,
            entries: HashMap::new(),
            key: None,
            pictures: HashMap::new(),
            trusted: HashSet::new(),
            auto_wanted: HashSet::new(),
            before: HashMap::new(),
            tick: 0,
            serial: 0,
            revision: 0,
            installs: 0,
            hover: None,
            confirm: None,
            refused: None,
            focus_link: None,
            shown_ids: Vec::new(),
            scale: Cell::new(2.0),
            screen: None,
            fixture_ca,
            reflowed: false,
            fixture,
            last_ms: None,
            heights: HashMap::new(),
            over: HashSet::new(),
            budget_seen: (0, 0),
            anchor: None,
            held: HashSet::new(),
            wanted,
            recent: VecDeque::new(),
            finding: None,
            found: HashSet::new(),
            current_match: HashMap::new(),
            designs: HashMap::new(),
            lone: HashSet::new(),
            near: Vec::new(),
            panicked: HashSet::new(),
            trim_wake: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            url_cache,
            reveal_holds: HashMap::new(),
            revealed: HashSet::new(),
        }
    }

    /// The engine purges disk on removal. Detach old workers from the live RAM cache.
    pub fn clear_image_cache(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        let dir = self.url_cache.write().ok().and_then(|mut cache| cache.cache_dir.take());
        #[cfg(target_arch = "wasm32")]
        let dir = None;
        self.url_cache = Arc::new(RwLock::new(UrlImageCache::new(dir)));
        self.pictures.clear();
        self.entries.clear();
        self.recent.clear();
        self.reveal_holds.clear();
        self.revealed.clear();
    }

    /// True while message `id` is briefly (<= 150 ms) holding initial reveal so in-viewport
    /// remote images finish loading before first paint (zero shift, zero fade).
    pub fn holding_reveal(&self, id: &str) -> bool {
        self.reveal_holds.get(id).is_some_and(|&deadline| Instant::now() < deadline)
    }

    /// Soonest remaining hold deadline so the host schedules a wake right when it expires.
    pub fn reveal_wake(&self) -> Option<Duration> {
        let now = Instant::now();
        self.reveal_holds.values().map(|&d| d.saturating_duration_since(now)).min()
    }

    pub fn set_scale(&self, scale: f32) {
        self.scale.set(scale);
    }
    pub fn scale(&self) -> f32 {
        self.scale.get()
    }

    /// What the reader shows for message `id`.
    pub fn shown(&self, id: &str) -> Shown<'_> {
        match self.entries.get(id).and_then(|e| e.ready.as_ref()) {
            Some(Ready::Html(v)) => Shown::Html(v),
            Some(Ready::Text) => Shown::Text,
            None if self.over.contains(id) => Shown::Text,
            None => Shown::Waiting,
        }
    }
    pub fn view(&self, id: &str) -> Option<&HtmlViewState> {
        match self.entries.get(id)?.ready.as_ref()? {
            Ready::Html(v) => Some(v),
            Ready::Text => None,
        }
    }
    pub fn view_mut(&mut self, id: &str) -> Option<&mut HtmlViewState> {
        match self.entries.get_mut(id)?.ready.as_mut()? {
            Ready::Html(v) => Some(v),
            Ready::Text => None,
        }
    }
    /// The message's remote images are blocked (images are off for this message — setting off,
    /// Spam, or flagged suspicious — and the person has not pressed Show).
    pub fn images_hidden(&self, id: &str) -> bool {
        // Only tracking pixels (or fonts) blocked, or images already allowed/loading: nothing hidden.
        !self.auto_wanted.contains(id)
            && !self.pictures.contains_key(id)
            && self.entries.get(id).is_some_and(|e| e.pictures > 0 && e.made.as_ref().is_some_and(|(_, images)| images.is_none()))
    }
    /// Message `id` is a fixed design whose white was dropped: line it up with the header
    /// instead of centring it (`PreparedHtml::design_on_page`).
    pub fn design_on_page(&self, id: &str) -> bool {
        self.view(id).is_some_and(HtmlViewState::design_on_page)
    }
    /// How message `id`'s remote pictures stand: how many there are, arrived, failed and still
    /// loading. All zero until Show (or a trusted sender) asked for them.
    pub fn picture_counts(&self, id: &str) -> PictureCounts {
        let Some(p) = self.pictures.get(id) else { return PictureCounts::default() };
        let arrived = p.got.len();
        let failed = p.failed.len();
        PictureCounts { total: p.asked, arrived, failed, loading: if p.loading { p.asked.saturating_sub(arrived + failed) } else { 0 } }
    }
    /// How many of the message's pictures couldn't be loaded after Show (offline, refused, too
    /// large, out of time), once its downloads have finished: their placeholders stay, and the
    /// reader can say so and offer to try again.
    pub fn images_failed(&self, id: &str) -> usize {
        self.pictures.get(id).filter(|p| !p.loading).map_or(0, |p| p.failed.len())
    }
    /// Forgets what Show downloaded for message `id`, so the next sync asks again ("Try again").
    pub fn retry_images(&mut self, id: &str) {
        self.pictures.remove(id);
        if let Some(e) = self.entries.get_mut(id) {
            e.asked = None;
        }
    }
    /// Find in formatted mail (the reader's Cmd+F): marks every match of `query` in message
    /// `id` and returns them in reading order, [x, y, width, height] in points from the top
    /// left of the message's HTML (ignoring case and accents, across inline elements, never in
    /// hidden text). The query is kept: a message prepared again (pictures, theme, width) is
    /// searched again and keeps its current match. An empty query clears every message's marks.
    pub fn find(&mut self, id: &str, query: &str) -> Vec<[f32; 4]> {
        if query.trim().is_empty() {
            self.finding = None;
            // Only the documents a query was put to have marks: clearing is a round trip to the
            // worker each, which waits behind what it's preparing (asked of every document on
            // each new conversation, it cost up to 48 ms 0.1 s after a key).
            for id in &self.found {
                if let Some(Entry { ready: Some(Ready::Html(v)), .. }) = self.entries.get_mut(id) {
                    v.find("");
                }
            }
            self.current_match.clear();
            self.found.clear();
            return Vec::new();
        }
        if self.finding.as_deref() != Some(query) {
            self.finding = Some(query.to_owned());
            self.current_match.clear();
        }
        self.found.insert(id.to_owned());
        self.revision += 1;
        self.view_mut(id).map(|v| v.find(query)).unwrap_or_default()
    }
    /// What the reader should show for the link to `href` in message `id` while it's under the
    /// pointer or has the keys: where it really goes (its host, punycode when its letters mix
    /// scripts), and whether its words name another address (`mismatch`: show the host
    /// prominently, or a warning). None for a link that isn't to the web or mail.
    pub fn check_link(&self, id: &str, href: &str) -> Option<inbox_html::LinkCheck> {
        let text = self.view(id).and_then(|v| v.accessible().iter().find(|n| n.url.as_deref() == Some(href)).map(|n| n.text.clone())).unwrap_or_default();
        inbox_html::check_link(&text, href)
    }
    /// The message a focused link piece ("<tag>a7") is in.
    pub fn message_for_focus(&self, mail: &Mail, focused: &str) -> Option<String> {
        let (tag, i) = focused.rsplit_once('a')?;
        i.parse::<usize>().ok()?;
        let page = mail.reader().page.as_ref()?;
        page.messages.iter().find(|m| focus_tag(&m.header.id) == tag).map(|m| m.header.id.clone())
    }
    /// The address of the link with keyboard focus `focused` (`Tx::focused`): a formatted
    /// message's link stand-in ("a7": the seventh node of its accessible text, in whichever
    /// message shown in full has a link there), or plain text's own link (its address).
    pub fn link_for_focus(&self, mail: &Mail, focused: &str) -> Option<String> {
        if focused.starts_with("http://") || focused.starts_with("https://") || focused.starts_with("mailto:") {
            return Some(focused.to_owned());
        }
        // "<tag>a7": the seventh piece of the message whose tag it is.
        let (tag, i) = focused.rsplit_once('a')?;
        let i: usize = i.parse().ok()?;
        let page = mail.reader().page.as_ref()?;
        let m = page.messages.iter().find(|m| focus_tag(&m.header.id) == tag)?;
        let n = self.view(&m.header.id)?.accessible().get(i)?.clone();
        matches!(n.role, inbox_html::A11yRole::Link).then_some(n.url).flatten()
    }
    /// `check_link` for a link in whichever prepared message has it (the pointer's and a press's
    /// link carry no message).
    ///
    /// The press carries only the address, not which link was pressed, so every link in the open
    /// conversation with that address counts: if any one's words name another address (a logo
    /// link and a "www.paypal.com" link to the same place), it's a mismatch. Documents read
    /// ahead or shown before never decide it.
    pub fn check_any(&self, href: &str) -> Option<inbox_html::LinkCheck> {
        let mut first = None;
        for id in &self.shown_ids {
            let Some(Ready::Html(v)) = self.entries.get(id).and_then(|e| e.ready.as_ref()) else { continue };
            for n in v.accessible().iter().filter(|n| n.url.as_deref() == Some(href)) {
                let c = inbox_html::check_link(&n.text, href);
                if c.as_ref().is_some_and(|c| c.mismatch) {
                    return c;
                }
                first = first.or(c);
            }
        }
        first.or_else(|| inbox_html::check_link("", href))
    }
    /// Makes match `index` of message `id` the current one (strong, ringed), or none; every other
    /// message's current match goes. Returns where it is now, in points from the top of the
    /// message's HTML, to bring into view.
    pub fn set_current_match(&mut self, id: &str, index: Option<usize>) -> Option<[f32; 4]> {
        let others: Vec<String> = self.current_match.keys().filter(|k| *k != id).cloned().collect();
        for o in others {
            self.current_match.remove(&o);
            if let Some(v) = self.view_mut(&o) {
                v.set_current_match(None);
            }
        }
        match index {
            Some(i) => self.current_match.insert(id.to_owned(), i),
            None => self.current_match.remove(id),
        };
        self.revision += 1;
        self.view_mut(id)?.set_current_match(index)
    }
    /// The images are on their way (some may have arrived and show already).
    pub fn images_loading(&self, id: &str) -> bool {
        self.pictures.get(id).is_some_and(|p| p.loading)
    }
    /// Message `id` as a page for a browser or a printer ("Open in browser"): its whole HTML (the
    /// quoted history the reader trims included), inline pictures embedded, its header (subject,
    /// from, to, cc, date) at the top, and its remote pictures loaded only if the person showed
    /// them here (Show for this message, or a sender they trust). None when it has no HTML.
    pub fn export(&self, mail: &Mail, id: &str) -> Option<String> {
        let body = mail.html_body(id)?;
        let page = mail.reader().page.as_ref();
        let message = page.and_then(|p| p.messages.iter().find(|m| m.header.id == id));
        let person = |name: &str, address: Option<&str>| match (name.trim(), address) {
            ("", Some(a)) => a.to_owned(),
            (n, Some(a)) => format!("{n} <{a}>"),
            (n, None) => n.to_owned(),
        };
        let people = |list: Vec<String>| list.join(", ");
        let header = message.map(|m| {
            let (t, clock) = (m.header.date, mail.clock());
            inbox_html::ExportHeader {
                subject: page.map(|p| p.title.clone()).unwrap_or_default(),
                from: person(&m.header.from.name, m.header.from.address.as_deref()),
                to: people(m.header.to.iter().map(|p| person(&p.name, p.address.as_deref())).collect()),
                cc: people(m.header.cc.iter().map(|p| person(&p.name, p.address.as_deref())).collect()),
                // The one printed date (docs/style.md, `print_date`).
                date: clock.print_date(t),
            }
        });
        let remote = match (page, message) {
            (Some(p), Some(m)) => mail.wants_remote_images(&p.key, m, m.header.from.address.as_deref().is_some_and(|a| self.trusts(a))),
            _ => mail.allows_remote(id) || message.and_then(|m| m.header.from.address.as_deref()).is_some_and(|a| self.trusts(a)),
        };
        let html = body.whole();
        // The sender's width rules as the reader decided them, so the printout shows what was read.
        let width_pt = self.view(id).map(HtmlViewState::media_width_pt);
        let doc = inbox_html::export_message(html, &body.inline, &inbox_html::ExportOptions { header, remote_images: remote, width_pt });
        // Shown pictures go in as the copies already downloaded; the browser loads nothing
        // (round 8's attacker: it fetched again, names the app's downloader had refused).
        Some(if remote { self.downloaded_only(id, doc) } else { doc })
    }

    /// `export` without the export's own header, for a printout that heads every message the same
    /// way (`crate::print::head`).
    pub fn export_bare(&self, mail: &Mail, id: &str) -> Option<String> {
        let body = mail.html_body(id)?;
        let page = mail.reader().page.as_ref();
        let message = page.and_then(|p| p.messages.iter().find(|m| m.header.id == id));
        let remote = match (page, message) {
            (Some(p), Some(m)) => mail.wants_remote_images(&p.key, m, m.header.from.address.as_deref().is_some_and(|a| self.trusts(a))),
            _ => mail.allows_remote(id) || message.and_then(|m| m.header.from.address.as_deref()).is_some_and(|a| self.trusts(a)),
        };
        let html = body.whole();
        let width_pt = self.view(id).map(HtmlViewState::media_width_pt);
        Some(inbox_html::export_message(html, &body.inline, &inbox_html::ExportOptions { header: None, remote_images: remote, width_pt }))
    }

    /// `export_bare` for printing: the pictures the person showed set into it from the copies
    /// already downloaded (data: addresses, so the page loads nothing; an http: one prints
    /// too); any that didn't download stay out.
    pub fn export_printable(&self, mail: &Mail, id: &str) -> Option<String> {
        let doc = self.export_bare(mail, id)?;
        Some(self.downloaded_only(id, doc))
    }

    /// An exported page with its shown pictures set in from the copies already downloaded (data:
    /// addresses) and a policy that loads pictures from nowhere else, so any that didn't
    /// download (refused, failed, never asked) stay out instead of loading in the browser.
    fn downloaded_only(&self, id: &str, mut doc: String) -> String {
        if let Some(p) = self.pictures.get(id) {
            for (url, bytes) in p.got.iter() {
                if bytes.is_empty() {
                    continue;
                }
                let data = format!("data:{};base64,{}", crate::print::picture_type(bytes), crate::print::base64(bytes));
                for form in [url.clone(), url.replace('&', "&amp;")] {
                    doc = doc.replace(&format!("\"{form}\""), &format!("\"{data}\"")).replace(&format!("'{form}'"), &format!("'{data}'"));
                }
            }
        }
        doc.replacen("img-src data: https:;", "img-src data:;", 1)
    }

    /// Whether the document shown for `id` was prepared whole (its quoted history kept): the
    /// reader's fold control follows what's drawn.
    pub fn prepared_whole(&self, id: &str) -> bool {
        self.entries.get(id).and_then(|e| e.made.as_ref()).is_some_and(|(l, _)| l.whole)
    }

    /// How many of message `id`'s pictures a printout leaves out: those the person never showed
    /// (none is fetched to print). 0 when its pictures are allowed for it or its sender.
    pub fn pictures_left_out(&self, mail: &Mail, id: &str) -> usize {
        let page = mail.reader().page.as_ref();
        let message = page.and_then(|p| p.messages.iter().find(|m| m.header.id == id));
        let allowed = match (page, message) {
            (Some(p), Some(m)) => mail.wants_remote_images(&p.key, m, m.header.from.address.as_deref().is_some_and(|a| self.trusts(a))),
            _ => mail.allows_remote(id) || message.and_then(|m| m.header.from.address.as_deref()).is_some_and(|a| self.trusts(a)),
        };
        if allowed {
            return 0;
        }
        // The view's count, else the preparation's, else the message's own remote pictures
        // (Print All prints messages never shown, and so never prepared).
        self.view(id).map(|v| v.blocked_pictures()).or_else(|| self.entries.get(id).map(|e| e.pictures)).unwrap_or_else(|| mail.html_body(id).map_or(0, |b| remote_pictures(b.whole())))
    }

    /// The HTML engine panicked on this message (it shows as its text).
    pub fn engine_panicked(&self, id: &str) -> bool {
        self.panicked.contains(id)
    }

    /// The senders (addresses, any case) whose pictures show without asking, as the person set
    /// them in Settings: Show's choice made once for every message from them.
    pub fn set_trusted_senders(&mut self, senders: impl IntoIterator<Item = String>) {
        let next: HashSet<String> = senders.into_iter().map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect();
        if next != self.trusted {
            self.trusted = next;
            self.revision += 1;
        }
    }
    /// Whether pictures from `address` show without asking: the address, or its whole domain
    /// ("@example.com", as the store keeps a domain).
    pub fn trusts(&self, address: &str) -> bool {
        let a = address.trim().to_ascii_lowercase();
        self.trusted.contains(&a) || a.rsplit_once('@').is_some_and(|(_, domain)| self.trusted.contains(&format!("@{domain}")))
    }
    /// How many documents have been installed: changes whenever a message is laid out (again).
    pub fn revision_of_docs(&self) -> u64 {
        self.installs
    }
    /// The messages laid out again with more pictures at the last `poll`: their reading place
    /// is kept with `follow`.
    pub fn relaid(&self) -> Vec<String> {
        self.before.keys().cloned().collect()
    }
    /// Where a reading position `y` points (from the top of message `id`'s body) moved to when
    /// the message was laid out again with more pictures: the same words, found by what a
    /// screen reader reads. None when nothing moved or the words aren't found. Good until the
    /// next `poll`.
    pub fn follow(&self, id: &str, y: f32) -> Option<f32> {
        let (old, old_h) = self.before.get(id)?;
        let view = self.view(id)?;
        // Message sits completely above the viewport top: shift by its total height delta.
        if y >= *old_h - 0.5 {
            return Some(y + (view.height_pt() - *old_h));
        }
        let new = view.accessible();
        // Prefer anchoring to a stable text/heading/link node (images themselves may change height).
        let text_like = |r: &inbox_html::A11yRole| !matches!(r, inbox_html::A11yRole::Image);
        let picked = old
            .iter()
            .enumerate()
            .find(|(_, n)| text_like(&n.role) && !n.text.trim().is_empty() && n.rect[1] + n.rect[3] > y)
            .or_else(|| old.iter().enumerate().find(|(_, n)| n.rect[1] + n.rect[3] > y));
        let Some((k, at)) = picked else {
            return Some(y + (view.height_pt() - *old_h));
        };
        let offset = y - at.rect[1];
        let near = |j: usize| new.get(j).filter(|n| n.text == at.text && n.role == at.role);
        let found = (0..=200)
            .find_map(|d| near(k + d).or_else(|| k.checked_sub(d).and_then(near)))
            .or_else(|| new.iter().find(|n| n.text == at.text && n.role == at.role))?;
        Some(found.rect[1] + offset.min(found.rect[3]))
    }

    /// Scroll adjustment (points) needed when message `id` relaid out with newly arrived images,
    /// accounting for both content height changes above the viewport and top-trim changes.
    pub fn scroll_delta(&self, id: &str, room_top: f32, view_top: f32, old_trim: f32, new_trim: f32) -> Option<f32> {
        let y = view_top - room_top + old_trim;
        if y <= 0.0 {
            return None;
        }
        let to = self.follow(id, y)?;
        Some((to - new_trim) - (y - old_trim))
    }
    /// How wide the reader should set message `id`'s formatted body: `Some(None)` for prose-like
    /// mail (exactly the text column), `Some(Some(w))` for a fixed design `w` points wide (its
    /// own width up to a cap, centred), None while it isn't prepared or shows as text.
    pub fn design_width(&self, id: &str) -> Option<Option<f32>> {
        self.view(id).map(HtmlViewState::design_width_pt)
    }
    /// The surface the message was prepared for.
    pub fn surface(&self, id: &str) -> Option<SurfaceMode> {
        self.view(id).map(HtmlViewState::surface_mode)
    }
    /// Live tile and document memory, for INBOX_METRICS.
    pub fn tile_bytes(&self) -> (usize, usize) {
        let views = self.entries.values().filter_map(|e| match &e.ready {
            Some(Ready::Html(v)) => Some(v),
            _ => None,
        });
        views.fold((0, 0), |(n, b), v| (n + 1, b + v.cached_tile_bytes()))
    }

    /// The height message `id`'s HTML had when last prepared at `width` points, to reserve its
    /// exact space while it prepares again.
    pub fn known_height(&self, id: &str, width: f32) -> Option<f32> {
        self.heights.get(&(id.to_owned(), width.round() as u32)).copied()
    }
    fn remember_height(&mut self, id: &str) {
        if let Some((w, h)) = self.view(id).map(|v| (v.width_pt(), v.height_pt())) {
            if self.heights.len() >= HEIGHTS {
                self.heights.clear();
            }
            self.heights.insert((id.to_owned(), w.round() as u32), h);
        }
    }

    /// Whether a shown message was laid out again since the last ask.
    pub fn take_reflowed(&mut self) -> bool {
        std::mem::take(&mut self.reflowed)
    }

    /// Takes finished preparations and downloaded images. Returns whether the reader changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        self.before.clear();
        // Release any initial reveal holds that reached the 150 ms ceiling.
        let now = Instant::now();
        let mut expired = Vec::new();
        self.reveal_holds.retain(|id, deadline| {
            if now >= *deadline {
                expired.push(id.clone());
                false
            } else {
                true
            }
        });
        for id in expired {
            self.revealed.insert(id);
            self.revision += 1;
            changed = true;
        }
        // A message's view whose own work panicked (painting, laying out, hit testing: the view
        // catches it): the view goes, and the message shows as its text, or as one that couldn't
        // be shown when it has none (the reader's `engine_panicked` rule).
        for (id, e) in self.entries.iter_mut() {
            if matches!(&e.ready, Some(Ready::Html(v)) if v.failed()) {
                e.ready = Some(Ready::Text);
                self.panicked.insert(id.clone());
                self.revision += 1;
                changed = true;
            }
        }
        while let Ok((id, arrival)) = self.fetched.try_recv() {
            // A download for a message the person asked to try again: it starts afresh.
            let Some(p) = self.pictures.get_mut(&id) else { continue };
            match arrival {
                Arrival::Some(batch) => {
                    let any_bytes = batch.iter().any(|(_, b)| b.is_some());
                    if any_bytes {
                        let got = Arc::make_mut(&mut p.got);
                        for (url, bytes) in batch {
                            match bytes {
                                Some(b) => {
                                    p.bytes += b.len();
                                    let arc = Arc::new(b);
                                    #[cfg(target_arch = "wasm32")]
                                    UrlImageCache::put(&self.url_cache, &url, Arc::clone(&arc), None);
                                    got.insert(url, arc);
                                }
                                None => {
                                    p.failed.insert(url);
                                }
                            }
                        }
                    } else {
                        for (url, _) in batch {
                            p.failed.insert(url);
                        }
                    }
                }
                Arrival::Done => p.loading = false,
            }
            if std::env::var_os("INBOX_HTML_TIMING").is_some() {
                eprintln!("inbox: html pictures {} arrived, {} failed, still loading: {}", p.got.len(), p.failed.len(), p.loading);
            }
            // The header's line about them changes even when no picture did.
            self.revision += 1;
            changed = true;
        }
        while let Ok(done) = self.done.try_recv() {
            // A message whose view panicked stays as its text: a preparation already on its way
            // isn't shown.
            if self.panicked.contains(&done.id) {
                continue;
            }
            let Some(entry) = self.entries.get_mut(&done.id) else { continue };
            if entry.serial != done.serial {
                continue;
            }
            self.last_ms = Some(done.ms);
            let was_html = matches!(entry.ready, Some(Ready::Html(_)));
            // More pictures in the same look: keep what was read before, so the reader can keep
            // its place (`follow`) and crossfade newly arrived images over their placeholders.
            let more = matches!(&entry.made, Some((look, n)) if *look == done.look && *n != done.images);
            if more && let Some(Ready::Html(v)) = &entry.ready {
                self.before.insert(done.id.clone(), (v.accessible(), v.height_pt()));
            }
            // Asked at the text column with room for a design, made at the design's width: that's
            // what was asked for now, so the next sync (which knows the width) doesn't ask again.
            if entry.asked.as_ref().is_some_and(|(l, n)| *n == done.images && l.width != done.look.width) {
                entry.asked = Some((done.look.clone(), done.images));
            }
            let t0 = Instant::now();
            entry.bytes = done.bytes;
            // The engine gave up on it with a panic (its own catch, or the worker's): it shows as
            // its text, as before; with no text it can't be shown (the reader marks it).
            if matches!(done.result, Err(PrepareError::EnginePanic)) {
                self.panicked.insert(done.id.clone());
            }
            install(entry, &done.id, done.result, (done.look, done.images), &self.wake);
            // Debug builds: INBOX_TEST_PANIC=paint|layout|pointer|drag|key arms a panic inside
            // the view of a message whose text says "panic-test" (proves the view's catch).
            if cfg!(debug_assertions)
                && let Ok(place) = inbox_api::lab_var!("INBOX_TEST_PANIC")
                && matches!(place.as_str(), "paint" | "layout" | "pointer" | "drag" | "key")
                && let Some(Ready::Html(v)) = &mut entry.ready
                && v.accessible().iter().any(|n| n.text.contains("panic-test"))
            {
                v.arm_test_panic(&place);
            }
            self.installs += 1;
            if std::env::var_os("INBOX_HTML_TIMING").is_some() {
                eprintln!("inbox: html installed {:.2} ms", t0.elapsed().as_secs_f64() * 1000.0);
            }
            let id = done.id.clone();
            self.remember_height(&id);
            // Find goes on in a message prepared again.
            if let Some(q) = self.finding.clone().filter(|_| self.found.contains(&id)) {
                let current = self.current_match.get(&id).copied();
                if let Some(v) = self.view_mut(&id) {
                    v.find(&q);
                    if current.is_some() {
                        v.set_current_match(current);
                    }
                }
            }
            if let Some(d) = self.view(&id).map(HtmlViewState::design_width_pt) {
                if self.designs.len() >= HEIGHTS {
                    self.designs.clear();
                }
                self.designs.insert(id.clone(), d);
            }
            let Some(entry) = self.entries.get_mut(&id) else { continue };
            // If every downloadable in-viewport image is now painted, release any reveal hold at once.
            if let Some(Ready::Html(v)) = &entry.ready {
                let refused_set: HashSet<String> = entry.refused.iter().cloned().collect();
                let vp_left = v.viewport_pending_urls().into_iter().any(|u| allowed(&u, self.fixture) && !refused(&u, &refused_set));
                if !vp_left && self.reveal_holds.remove(&id).is_some() {
                    self.revealed.insert(id.clone());
                }
            } else if self.reveal_holds.remove(&id).is_some() {
                self.revealed.insert(id.clone());
            }
            // A shown message laid out again (its images arrived): what's under it moves on the
            // reader's motion instead of jumping.
            if was_html && matches!(entry.ready, Some(Ready::Html(_))) {
                self.reflowed = true;
            }
            self.revision += 1;
            changed = true;
        }
        changed
    }

    /// Brings every HTML message the reader shows in full up to date with `look`: asks the
    /// worker for the preparations it lacks, and drops the ones it no longer shows. Nothing is
    /// prepared on the interface thread: the reader holds a conversation until its formatting
    /// is in, so `_now` (once: prepare small mail before the frame) no longer changes anything.
    /// `width_for` sets each message's width from its design width once known (None for
    /// prose-like mail, or before it's first prepared): `parts::thread::html_width`.
    /// The reader's height in points (the most of a message on screen at once): a message's
    /// first preparation paints only the tiles that fill it. Unset, it paints a tall window's.
    pub fn set_screen_height(&mut self, pt: f32) {
        self.screen = (pt > 0.0).then_some(pt);
    }

    pub fn sync(&mut self, mail: &Mail, look: &Look, _now: bool, shown: bool, width_for: &dyn Fn(Option<f32>) -> f32) {
        // What the worker finished since the last frame: a resize's layouts and what a screen
        // reader reads of them (never waited for on this thread).
        for e in self.entries.values_mut() {
            if let Some(Ready::Html(v)) = &mut e.ready
                && v.poll()
            {
                self.revision += 1;
            }
        }
        let reader = mail.reader();
        let screen_pt = self.screen.unwrap_or(1024.0);
        // When the reader closes, trim recent messages down to their first screenful (within
        // AHEAD_TILE_BYTES) instead of wiping tile 0, so reopening paints in frame 0.
        if !shown {
            let mut kept_bytes = 0usize;
            for id in &self.recent {
                if let Some(Ready::Html(v)) = self.entries.get_mut(id).and_then(|e| e.ready.as_mut()) {
                    if kept_bytes < AHEAD_TILE_BYTES {
                        v.keep_screen_tiles(screen_pt);
                        kept_bytes += v.cached_tile_bytes();
                    } else {
                        v.release_tiles();
                    }
                }
            }
            self.hover = None;
        }
        // Another conversation: documents are kept by message (the ones read ahead of the
        // cursor are what it shows now), only the link under the pointer and reveal state reset.
        if reader.key != self.key {
            self.key = reader.key.clone();
            self.held.clear();
            self.hover = None;
            self.confirm = None;
            self.refused = None;
            self.reveal_holds.clear();
            self.revealed.clear();
            self.revision += 1;
            self.keep_pictures();
        }
        let Some(page) = reader.page.as_ref().filter(|_| shown) else { return };
        // A diagnostic: no sender HTML at all, to tell its cost from the rest of a frame's.
        if std::env::var_os("INBOX_HTML_OFF").is_some() {
            return;
        }
        let is_open = mail.open_key().is_some();
        let current_unmetered = mail.is_unmetered(&page.key.account);
        let mut keep = HashSet::new();
        let mut current = HashSet::new();
        let mut auto_wanted = HashSet::new();
        // (id, body, wants_images, may_fetch_network, ahead)
        let mut asks: Vec<(String, Arc<crate::mail::Body>, bool, bool, bool)> = Vec::new();
        let mut dupes = 0usize;
        for (i, m) in page.messages.iter().enumerate() {
            let id = &m.header.id;
            if !mail.shows_in_full(page, i) || m.content != ContentState::Loaded || mail.is_plain(id) {
                continue;
            }
            let Some(body) = mail.html_body(id) else { continue };
            let trusted = m.header.from.address.as_deref().is_some_and(|a| self.trusts(a));
            let wants_images = mail.wants_remote_images(&page.key, m, trusted);
            if wants_images {
                auto_wanted.insert(id.clone());
            }
            // Once each: a page can list a message twice while its pages gather.
            if !current.insert(id.clone()) {
                dupes += 1;
                continue;
            }
            let may_fetch = is_open || current_unmetered;
            asks.push((id.clone(), body.clone(), wants_images, may_fetch, false));
        }
        self.auto_wanted = auto_wanted;
        // A long conversation is prepared outward from where the reader is, to the cap on kept
        // documents: the formatted message in the window (its view knows where it sits, after
        // scrolling, and was drawn this last second), else the message the keys are on, else the
        // one read first, else the newest. Each counts what it keeps (`approx_bytes`) or, not
        // prepared yet, `EST_PER_HTML_BYTE` per byte of its HTML.
        let mut husks: HashSet<String> = HashSet::new();
        {
            let n = page.messages.len();
            // Each message's place, once (a linear search per comparison was 44 million string
            // comparisons a sync in a 2,000-message thread: 165 ms frames).
            let places: HashMap<&str, usize> = page.messages.iter().enumerate().map(|(i, m)| (m.header.id.as_str(), i)).collect();
            let pos = |id: &str| places.get(id).copied();
            let screen = self.screen.unwrap_or(1200.0);
            let lately = Instant::now().checked_sub(Duration::from_secs(1));
            let in_window = page.messages.iter().position(|m| {
                self.view(&m.header.id).is_some_and(|v| lately.is_some_and(|t| !v.idle_since(t)) && v.window_span().is_some_and(|(y, h)| y < screen && y + h > 0.0))
            });
            // The last message seen in the window stays the anchor while the reader rests: none
            // is drawn then, and falling back to the keys' message swapped what was kept back and
            // forth (1,571 preparations in a still window).
            if let Some(i) = in_window {
                self.anchor = Some(page.messages[i].header.id.clone());
            }
            let rested = self.anchor.as_deref().and_then(pos);
            let anchor = in_window.or(rested).or_else(|| mail.reader_at().and_then(pos)).or_else(|| reader.focus.as_deref().and_then(pos)).unwrap_or(n.saturating_sub(1));
            asks.sort_by_key(|a| {
                let i = pos(&a.0).unwrap_or(0);
                (u8::from(i != anchor), i.abs_diff(anchor))
            });
            let (mut bytes, mut docs) = (0usize, 0usize);
            let unbounded = std::env::var_os("INBOX_HTML_UNBOUNDED").is_some();
            let mut over = HashSet::new();
            let entries = &self.entries;
            asks.retain(|a| {
                // Prepared or released, what it keeps prepared; never prepared, a guess from its
                // HTML.
                let size = match entries.get(&a.0).and_then(|e| e.ready.as_ref()) {
                    Some(Ready::Html(v)) => v.prepared_bytes(),
                    _ => a.1.html.len() * EST_PER_HTML_BYTE,
                };
                // INBOX_HTML_UNBOUNDED: every message prepared, as before (a measuring aid).
                let fits = docs == 0 || unbounded || (bytes + size <= KEPT_BYTES && docs < OPEN_DOCS);
                if fits {
                    bytes += size;
                    docs += 1;
                } else {
                    over.insert(a.0.clone());
                }
                fits
            });
            current.retain(|id| !over.contains(id));
            // What's past the cap keeps only what showing it again needs: its height (the reader
            // holds its exact space), released; it's prepared again when it comes within the cap.
            for id in &over {
                if let Some(e) = self.entries.get_mut(id)
                    && let Some(Ready::Html(v)) = &mut e.ready
                {
                    if !v.released() {
                        v.release();
                        e.asked = None;
                        e.made = None;
                    }
                    husks.insert(id.clone());
                }
            }
            // A long conversation's messages away from where the reader is are prepared with one
            // painted tile, not a screenful: they're off screen, and arriving at one's top shows
            // that tile at once (a 2,000-message thread: 10 documents held 234 MiB of tiles).
            self.lone = if asks.len() > LONG_CONVERSATION { asks.iter().skip(1).map(|a| a.0.clone()).collect() } else { HashSet::new() };
            self.near = asks.iter().take(3).map(|a| a.0.clone()).collect();
            // INBOX_HTML_DEBUG_BUDGET: what the budget kept, when it changes (a debugging aid).
            if std::env::var_os("INBOX_HTML_DEBUG_BUDGET").is_some() && (docs, over.len()) != self.budget_seen {
                self.budget_seen = (docs, over.len());
                eprintln!("inbox: html budget: {docs} kept (about {:.1} MB), {} past it ({} released), anchor {anchor} of {n}, {dupes} listed twice", bytes as f64 / 1e6, over.len(), husks.len());
            }
            self.over = over;
        }
        // Conversations around the cursor (the ones J/K would open next): prepared ahead with
        // remote images prefetched on unmetered networks (never spam/suspicious/trackers).
        let ahead_items = mail.html_ahead(&|a| self.trusts(a));
        for (id, body, prefetch_images) in &ahead_items {
            if !current.contains(id) && !asks.iter().any(|a| a.0 == *id) {
                asks.push((id.clone(), body.clone(), *prefetch_images, *prefetch_images, true));
            }
        }
        let stepping = mail.is_stepping_keys();
        let mut prefetch_active = self.pictures.values().filter(|p| p.loading && p.prefetch).count();
        for (id, body, wants_images, may_fetch, ahead) in asks {
            keep.insert(id.clone());
            // Start image download as soon as the parsed DOM has reported its non-tracker URLs.
            let can_start_fetch = wants_images
                && may_fetch
                && !self.pictures.contains_key(&id)
                && (!ahead || (!stepping && prefetch_active < MAX_PREFETCH_FETCHES));
            if can_start_fetch
                && let Some((blocked, refused, vp)) = self.entries.get(&id).map(|e| {
                    let vp = match &e.ready {
                        Some(Ready::Html(v)) => v.viewport_pending_urls(),
                        _ => Vec::new(),
                    };
                    (e.blocked.clone(), e.refused.clone(), vp)
                }).filter(|(b, _ , _)| !b.is_empty())
            {
                if ahead {
                    prefetch_active += 1;
                }
                self.fetch(id.clone(), blocked, refused, vp, ahead);
            }
            self.tick += 1;
            if let Some(p) = self.pictures.get_mut(&id).filter(|_| wants_images) {
                p.used = self.tick;
            }
            // Brief (<= 150 ms) reveal hold for open messages that still have downloadable
            // in-viewport images loading or re-preparing, so first paint has pictures in place.
            if !ahead && is_open && wants_images && !self.revealed.contains(&id)
                && let Some(e) = self.entries.get(&id)
                && let Some(Ready::Html(v)) = &e.ready
            {
                let refused_set: HashSet<String> = e.refused.iter().cloned().collect();
                let vp_downloadable: Vec<String> = v
                    .viewport_pending_urls()
                    .into_iter()
                    .filter(|u| allowed(u, self.fixture) && !refused(u, &refused_set))
                    .collect();
                let still_loading_vp = !vp_downloadable.is_empty()
                    && self.pictures.get(&id).is_none_or(|p| {
                        p.loading
                            || vp_downloadable.iter().any(|u| p.got.contains_key(u))
                    });
                if still_loading_vp {
                    let now = Instant::now();
                    let deadline = *self.reveal_holds.entry(id.clone()).or_insert_with(|| now + REVEAL_IMAGE_HOLD);
                    if now >= deadline {
                        self.reveal_holds.remove(&id);
                        self.revealed.insert(id.clone());
                    } else {
                        self.arm_reveal_wake(deadline.saturating_duration_since(now));
                    }
                } else {
                    self.reveal_holds.remove(&id);
                    self.revealed.insert(id.clone());
                }
            }
            // Laid out with cached + arrived pictures via `CachedFetcher`: while downloads are
            // still in flight (or before fetch starts on Job #1), `images_pending = true` holds
            // aspect-ratio placeholders; once downloads finish with any failures, one final pass
            // degrades only failed URLs to alt text.
            let (images, images_pending, target_imgs) = if !wants_images {
                (None, false, None)
            } else {
                match self.pictures.get(&id) {
                    Some(p) => {
                        let need_degrade = !p.loading && (!p.failed.is_empty() || p.got.len() < p.asked);
                        let pending = !need_degrade;
                        (Some(p.got.clone()), pending, Some((p.got.len(), pending)))
                    }
                    None => (None, true, Some((0, true))),
                }
            };
            // Designed mail is laid out at its own width (up to the reader's cap), prose-like
            // mail at the text column.
            let design = match self.entries.get(&id).and_then(|e| e.ready.as_ref()) {
                Some(Ready::Html(v)) => v.design_width_pt(),
                _ => self.designs.get(&id).copied().flatten(),
            };
            let width = width_for(design);
            let mut mine = if (width - look.width).abs() > 0.5 { Look { width, ..look.clone() } } else { look.clone() };
            // Machine mail's unstyled text a step down, as the reader sets its plain text.
            if mail.is_machine(&id) {
                // Its code in the fixed-width face, by the reader's rule (appearance 90).
                mine.style.machine = true;
                let line = mine.style.font_size_pt * mine.style.line_height;
                mine.style.font_size_pt -= 1.0;
                mine.style.line_height = ((line - 2.0) / mine.style.font_size_pt * 100.0).round() / 100.0;
            } else if mail.is_person(&id) {
                // A person's own words (a support desk's, a reply where the person wrote): its
                // unstyled text in the primary text colour, as Turns sets it, and the history it
                // quotes a step back, in the secondary one (AA on the page).
                let (text, muted) = person_inks(look.dark);
                mine.style.text_color = text;
                mine.style.quote_color = Some(muted);
            }
            // "Show quoted text" on a cut message: the whole HTML as sent.
            // Cut history that isn't in the earlier messages shows whole (it may be the person's).
            mine.whole = body.trimmed() && (mail.is_quoted_open(&id) || !mail.quote_holds(&id));
            mine.fold = mail.is_machine(&id) && !mail.is_code_open(&id);
            let look = &mine;
            let target = (look.clone(), target_imgs);
            let entry = self.entries.entry(id.clone()).or_insert_with(|| Entry { ready: None, made: None, asked: None, serial: 0, blocked: Vec::new(), refused: Vec::new(), pictures: 0, bytes: 0 });
            // Its view panicked once (the engine, or painting and laying it out): it stays as its
            // text this run, not laid out again to panic again (an evicted entry comes back as text).
            if self.panicked.contains(&id) {
                entry.ready = Some(Ready::Text);
                entry.asked = Some(target.clone());
                entry.made = Some(target);
                continue;
            }
            // Skip duplicate preparations; for ahead messages with prefetched images, re-prepare
            // once images arrive so opening/stepping paints them on frame 0.
            if entry.asked.as_ref() == Some(&target) || (ahead && !wants_images && entry.asked.as_ref().is_some_and(|(l, _)| *l == target.0)) {
                continue;
            }
            // Live resize (width/scale-only change on an already-prepared view): relayout in
            // place on the worker without re-parsing HTML or replacing the view, keeping the
            // last painted tiles visible until freshly painted tiles land atomically.
            if !ahead
                && let Some(Ready::Html(v)) = &mut entry.ready
                && !v.released()
                && let Some((made_look, made_imgs)) = &entry.made
                && *made_imgs == target.1
                && made_look.dark == look.dark
                && made_look.style == look.style
                && made_look.whole == look.whole
                && made_look.fold == look.fold
            {
                v.sync_geometry(look.width, look.scale);
                entry.asked = Some(target.clone());
                entry.made = Some(target);
                continue;
            }
            // Only more pictures: wait for the preparation already on its way, then ask with all
            // that have arrived by then (a page of pictures isn't laid out once per picture).
            let in_flight = entry.asked != entry.made;
            let same_look = entry.asked.as_ref().is_some_and(|(l, _)| *l == target.0);
            if in_flight && same_look {
                continue;
            }
            self.serial += 1;
            entry.serial = self.serial;
            entry.asked = Some(target.clone());
            if let Ok(mut w) = self.wanted.lock() {
                w.insert(id.clone(), entry.serial);
            }
            let room = if design.is_none() && !self.designs.contains_key(&id) { Some([width_for(Some(0.0)), width_for(Some(1.0e6))]) } else { None };
            if std::env::var_os("INBOX_HTML_DEBUG_BUDGET").is_some() {
                eprintln!("inbox: html budget: asked {} serial {} ahead {ahead}", &id[id.len().saturating_sub(6)..], entry.serial);
            }
            let screen = if !ahead && self.lone.contains(&id) { Some(inbox_html::INITIAL_TILE_HEIGHT_PT) } else { self.screen };
            let refused_keys: Arc<HashSet<String>> = Arc::new(entry.refused.iter().cloned().collect());
            let _sent = self.jobs.send(Job {
                id: id.clone(),
                serial: entry.serial,
                ahead,
                html: body.clone(),
                look: look.clone(),
                wants_images,
                images,
                url_cache: Arc::clone(&self.url_cache),
                refused_keys,
                fixture: self.fixture,
                images_pending,
                room,
                screen,
            });
            #[cfg(target_arch = "wasm32")]
            web::asked();
        }
        // What was shown lately stays (going back is instant); its tiles go.
        for id in &current {
            self.recent.retain(|r| r != id);
            self.recent.push_front(id.clone());
        }
        self.recent.truncate(recent_limit());
        // Within the count, the bytes: the newest shown first, until the cap (the open
        // conversation and the ones ahead are kept apart from it).
        let mut bytes = 0usize;
        let mut kept = 0usize;
        for id in &self.recent {
            if keep.contains(id) {
                kept += 1;
                continue;
            }
            // Each document's own size (PreparedHtml::approx_bytes) and its tiles.
            bytes += match self.entries.get(id).and_then(|e| e.ready.as_ref()) {
                Some(Ready::Html(v)) => self.entries.get(id).map_or(0, |e| e.bytes) + v.cached_tile_bytes(),
                _ => 0,
            };
            if bytes > RECENT_BYTES {
                break;
            }
            kept += 1;
        }
        self.recent.truncate(kept);
        self.shown_ids = page.messages.iter().map(|m| m.header.id.clone()).filter(|id| current.contains(id)).collect();
        let recent: HashSet<&String> = self.recent.iter().collect();
        let before = self.entries.len();
        // What the last sync of this conversation wanted stays wanted for one more: a reader page
        // that shows the first part of the window for a moment (its first 16 of 32) cancelled
        // the rest's preparations each time, so they never finished.
        let held: HashSet<String> = keep.union(&self.held).cloned().collect();
        self.held = keep.clone();
        let keep = held;
        self.entries.retain(|id, _| keep.contains(id) || recent.contains(id) || husks.contains(id));
        // Tiles go from what's neither shown nor prepared ahead: a document prepared ahead keeps
        // the first screen its worker painted, so stepping onto it draws it in the key's frame
        // (45: releasing them left one frame of header over an empty body). Those ahead keep
        // theirs in the direction of travel up to AHEAD_TILE_BYTES; past it they paint again
        // when shown (the 64 MB cap leaves out what's ahead, so this is their bound).
        // Keep first-screen painted tiles warm for read-ahead AND recently opened messages up to
        // AHEAD_TILE_BYTES so stepping onto an ahead message or reopening a recent one paints in
        // frame 0 with every in-viewport image already rasterized.
        let mut warm_bytes = 0usize;
        let mut warm_kept: HashSet<String> = HashSet::new();
        for (id, _, _) in &ahead_items {
            if current.contains(id) || warm_kept.contains(id) {
                continue;
            }
            if let Some(Ready::Html(v)) = self.entries.get_mut(id).and_then(|e| e.ready.as_mut()) {
                v.keep_screen_tiles(screen_pt);
                let b = v.cached_tile_bytes();
                if warm_bytes + b <= AHEAD_TILE_BYTES {
                    warm_bytes += b;
                    warm_kept.insert(id.clone());
                }
            }
        }
        for id in &self.recent {
            if current.contains(id) || warm_kept.contains(id) {
                continue;
            }
            if let Some(Ready::Html(v)) = self.entries.get_mut(id).and_then(|e| e.ready.as_mut()) {
                v.keep_screen_tiles(screen_pt);
                let b = v.cached_tile_bytes();
                if warm_bytes + b <= AHEAD_TILE_BYTES {
                    warm_bytes += b;
                    warm_kept.insert(id.clone());
                }
            }
        }
        for (id, e) in self.entries.iter_mut() {
            if !current.contains(id)
                && !warm_kept.contains(id)
                && let Some(Ready::Html(v)) = &mut e.ready
                && v.cached_tile_count() > 0
            {
                v.release_tiles();
            }
        }
        // The open conversation's documents keep their tiles where the reader is. One not drawn
        // for a second (and not just arrived) lets them go, as they paint again ahead of the
        // reader coming near; the two nearest where the reader is keep their first tile, so
        // stepping onto one shows its top at once. Until then, a wake a second on does it.
        let idle = Instant::now().checked_sub(Duration::from_secs(1));
        let mut busy = false;
        for id in &current {
            if let (Some(t), Some(Ready::Html(v))) = (idle, self.entries.get_mut(id).and_then(|e| e.ready.as_mut())) {
                let near = self.near.iter().any(|n| n == id);
                if v.cached_tile_count() > usize::from(near) {
                    if v.idle_since(t) {
                        if near {
                            v.keep_first_tile();
                        } else {
                            v.release_tiles();
                        }
                    } else {
                        busy = true;
                    }
                }
            }
        }
        if busy && !self.trim_wake.swap(true, std::sync::atomic::Ordering::Relaxed) {
            let (flag, wake) = (self.trim_wake.clone(), self.wake.clone());
            let trim = move || {
                flag.store(false, std::sync::atomic::Ordering::Relaxed);
                wake();
            };
            #[cfg(not(target_arch = "wasm32"))]
            let _spawned = std::thread::Builder::new().name("html-trim".into()).spawn(move || {
                std::thread::sleep(Duration::from_millis(1200));
                trim();
            });
            #[cfg(target_arch = "wasm32")]
            let _timer = rune::task::spawn_after("html-trim", Duration::from_millis(1200), trim);
        }
        // A preparation asked for a message no longer wanted is skipped by the worker: it's asked
        // again if the message is wanted again.
        for (id, e) in self.entries.iter_mut() {
            if !keep.contains(id) && e.asked != e.made {
                e.asked = e.made.clone();
            }
        }
        if let Ok(mut w) = self.wanted.lock() {
            w.retain(|id, _| keep.contains(id));
        }
        if self.entries.len() != before {
            self.revision += 1;
        }
    }

    /// Wakes the UI right when a brief reveal hold expires (native and wasm32).
    fn arm_reveal_wake(&self, wait: Duration) {
        let wake = self.wake.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let _spawned = std::thread::Builder::new().name("html-reveal".into()).spawn(move || {
            std::thread::sleep(wait + Duration::from_millis(2));
            wake();
        });
        #[cfg(target_arch = "wasm32")]
        let _timer = rune::task::spawn_after("html-reveal", wait + Duration::from_millis(2), move || wake());
    }

    /// Downloads a message's blocked images on a thread of its own, prioritizing in-viewport URLs
    /// first, checking the shared RAM/disk cache before hitting the network, and reporting as soon
    /// as all in-viewport images finish (or early at `EARLY_REPORT_AT`).
    fn fetch(&mut self, id: String, urls: Vec<String>, refused_keys: Vec<String>, priority: Vec<String>, prefetch: bool) {
        let blocked: HashSet<String> = refused_keys.into_iter().collect();
        let asked = urls.iter().filter(|u| allowed(u, self.fixture) && !refused(u, &blocked)).collect::<HashSet<_>>().len().min(MAX_URLS);
        self.pictures.insert(id.clone(), Pictures { asked, loading: true, prefetch, used: self.tick, ..Pictures::default() });
        let (tx, wake) = (self.fetched_tx.clone(), self.wake.clone());
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (priority, prefetch);
            web::fetch(id, urls, blocked, tx, wake);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (fixture, ca) = (self.fixture, self.fixture_ca.clone());
            let url_cache = Arc::clone(&self.url_cache);
            let at_once = if prefetch { AT_ONCE_PREFETCH } else { AT_ONCE };
            let _spawned = std::thread::Builder::new().name("html-images".into()).spawn(move || {
                let report = |batch: Vec<(String, Option<Vec<u8>>)>| {
                    if !batch.is_empty() && tx.send((id.clone(), Arrival::Some(batch))).is_ok() {
                        wake();
                    }
                };
                fetch_prioritized(&urls, &blocked, &priority, Some(&url_cache), at_once, fixture, ca.as_deref(), &report);
                if tx.send((id.clone(), Arrival::Done)).is_ok() {
                    wake();
                }
            });
        }
    }

    /// Keeps the session's downloaded pictures under `PICTURES_KEPT`, the least recently wanted
    /// going first (a message whose pictures went shows its placeholders until asked again).
    fn keep_pictures(&mut self) {
        let mut total: usize = self.pictures.values().map(|p| p.bytes).sum();
        while total > PICTURES_KEPT {
            let Some(oldest) = self.pictures.iter().filter(|(_, p)| !p.loading).min_by_key(|(_, p)| p.used).map(|(k, _)| k.clone()) else { break };
            if let Some(p) = self.pictures.remove(&oldest) {
                total -= p.bytes;
            }
        }
    }
}

/// How many `<img>` elements in a message's HTML load from the web (http or https): the
/// pictures a print leaves out when they weren't shown.
fn remote_pictures(html: &[u8]) -> usize {
    let s = String::from_utf8_lossy(html).to_ascii_lowercase();
    let b = s.as_bytes();
    let mut n = 0;
    let mut at = 0;
    while let Some(rel) = s[at..].find("<img") {
        let start = at + rel;
        let end = s[start..].find('>').map_or(s.len(), |e| start + e);
        // Its own src attribute (not data-src), spaces allowed around "=", quoted or not; a
        // web address or one that starts "//".
        let mut i = start + 4;
        let mut remote = false;
        while let Some(r) = s[i..end].find("src") {
            let p = i + r;
            i = p + 3;
            if !b[p - 1].is_ascii_whitespace() {
                continue;
            }
            let rest = s[i..end].trim_start();
            if let Some(v) = rest.strip_prefix('=') {
                let v = v.trim_start().trim_start_matches(['"', '\'']);
                remote = v.starts_with("http:") || v.starts_with("https:") || v.starts_with("//");
                break;
            }
        }
        n += usize::from(remote);
        at = end.max(start + 4);
    }
    n
}

/// The tag a message's link pieces are keyed with: `m<hash of its id>-`.
fn focus_tag(id: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut h);
    format!("m{:x}-", h.finish())
}

fn install(entry: &mut Entry, id: &str, result: Result<PreparedHtml, PrepareError>, made: (Look, Option<(usize, bool)>), wake: &Arc<dyn Fn() + Send + Sync>) {
    if std::env::var_os("INBOX_METRICS").is_some() {
        match &result {
            Ok(doc) if doc.fallback_verdict().should_fallback => eprintln!("inbox: html shows the text instead: {:?}", doc.fallback_verdict()),
            Err(e) => eprintln!("inbox: html couldn't be prepared: {e}"),
            Ok(doc) => {
                let s = doc.stats();
                eprintln!("inbox: html prepared preprocess {:.1} parse {:.1} layout {:.1} detect {:.1} first tile {:.1} ms at {} pt", s.preprocess_ms, s.parse_ms, s.resolve_ms, s.detect_ms, s.first_tile_paint_ms, made.0.width);
            }
        }
    }
    entry.ready = Some(match result {
        Ok(doc) if !doc.fallback_verdict().should_fallback => {
            // What Show downloads: the pictures the placeholders and backgrounds promised, never
            // a style sheet, a font or an address on the person's own network.
            entry.blocked = doc.picture_urls();
            entry.refused = doc.picture_trackers().to_vec();
            entry.pictures = doc.blocked_pictures();
            let mut view = HtmlViewState::new(doc);
            // Its link pieces keyed by message, for the keyboard focus (`link_for_focus`): every
            // view is made with its tag.
            view.set_key_tag(focus_tag(id));
            // A resize lays it out again without the interface thread waiting (round 7, item 6).
            view.set_wake(wake.clone());
            Ready::Html(Box::new(view))
        }
        _ => Ready::Text,
    });
    entry.made = Some(made);
}

/// Straight sRGB RGBA bytes from a Rune colour (preserving alpha, e.g. 90% body ink).
fn color_rgba(c: rune::Color) -> [u8; 4] {
    let h = c.hex();
    let b = |idx: usize| u8::from_str_radix(&h[idx..idx + 2], 16).unwrap_or(0);
    [b(1), b(3), b(5), b(7)]
}

/// The primary and secondary text colours as sender HTML takes them (straight sRGB), in the
/// current theme: a person's words and the history they quote.
fn person_inks(dark: bool) -> ([u8; 4], [u8; 4]) {
    let i = crate::theme::palette(crate::theme::Look { dark, ..crate::theme::look() });
    (color_rgba(i.text), color_rgba(i.muted))
}

/// The type and colours sender HTML is set in where it sets none: the reader's `theme::reading`
/// body type (14/24 weight 400, `PARAGRAPH` gap) and `theme::palette` roles (`card`, `body`,
/// `link`, `divider`, `dim`, `highlight`), with white@90% light paper over `page` for designed
/// marketing mail in dark mode. Works uniformly for Slate, OpenCode and user theme files.
pub fn base_style(look: crate::theme::Look, body: rune::TextStyle) -> BaseStyle {
    let i = crate::theme::palette(look);
    let opaque = |c: rune::Color| {
        let [r, g, b, _] = color_rgba(c);
        [r, g, b, 255]
    };
    let size = body.size;
    let line = if body.line_height > 0.0 { body.line_height } else { size * (24.0 / 14.0) };
    let paragraph_gap_pt = (line * crate::theme::reading::PARAGRAPH).round();
    // The reader's face: a family it names first, then the system's.
    let system = "-apple-system, BlinkMacSystemFont, 'Segoe UI', Inter, sans-serif";
    let font_family = match body.family {
        rune::Family::Named(name) => format!("{name}, {system}"),
        rune::Family::Mono | rune::Family::SystemMono => "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace".to_owned(),
        _ => system.to_owned(),
    };
    // Designed light HTML in dark mode sits on white at 90% opacity over the reader's page.
    let light_paper_bg = if look.dark {
        let [pr, pg, pb, _] = opaque(i.page);
        let mix = |p: u8| (255.0 * 0.9 + f32::from(p) * 0.1).round() as u8;
        [mix(pr), mix(pg), mix(pb), 255]
    } else {
        opaque(i.card)
    };
    // Selection is drawn over text by inbox-html, so cap alpha to keep selected text legible.
    let selection_color = {
        let [r, g, b, a] = color_rgba(i.highlight);
        [r, g, b, a.min(if look.dark { 0x5c } else { 0x4c })]
    };
    BaseStyle {
        font_family,
        font_size_pt: size,
        line_height: (line / size * 100.0).round() / 100.0,
        text_color: color_rgba(i.body),
        link_color: color_rgba(i.link),
        page_bg: opaque(i.card),
        light_paper_bg,
        divider_color: color_rgba(i.divider),
        paragraph_gap_pt,
        selection_color,
        machine: false,
        quote_color: Some(color_rgba(i.dim)),
        // Find's marks as the reader draws them in plain text: one design (thread::find_ink).
        find_ink: {
            let (quiet, strong, ring) = crate::parts::thread::find_ink(&crate::theme::kit(look));
            [quiet, strong, ring].map(|c| {
                let h = c.hex();
                let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
                [b(1), b(3), b(5), b(7)]
            })
        },
    }
}

fn options(look: &Look, images: Option<Arc<HashMap<String, Arc<Vec<u8>>>>>) -> PrepareOptions {
    PrepareOptions {
        width_pt: look.width,
        scale: look.scale,
        dark: look.dark,
        // A picture the tracker rules name is never downloaded, images shown or not (mail/trackers.rs).
        picture_verdict: Some(Arc::new(crate::mail::trackers::verdict)),
        // Superhuman .isMarketing: designed light HTML renders on white@90% light paper with its
        // own dark text in dark mode too; unstyled and dark-designed mail sit on the dark card.
        dark_mode: DarkModePolicy::Auto,
        base_style: look.style.clone(),
        remote_content: match images {
            Some(images) => RemoteContentPolicy::Allowed(Arc::new(Fetched(images))),
            None => RemoteContentPolicy::Blocked,
        },
        follow_theme_ink: true,
        // White mail sits on the page in both appearances (dark mode adapts its ink), so a
        // message is laid out the same way in each.
        white_as_page: true,
        // Replies and notifications line up with the header and keep the reader's paragraph gap.
        align_simple: true,
        ..PrepareOptions::default()
    }
}

/// Serves what `fetch` downloaded for one message (used by batch harness).
struct Fetched(Arc<HashMap<String, Arc<Vec<u8>>>>);

impl RemoteFetcher for Fetched {
    fn fetch(&self, url: &str) -> Option<FetchedAsset> {
        if !url.starts_with("https://") {
            return None;
        }
        self.0.get(url).map(|b| FetchedAsset { bytes: (**b).clone() })
    }
    fn has(&self, url: &str) -> bool {
        url.starts_with("https://") && self.0.contains_key(url)
    }
}

/// Serves downloaded images from per-message memory, shared session RAM cache, or the profile's
/// bounded disk cache (all strictly off the UI thread, enforcing tracker/host rules).
struct CachedFetcher {
    local: Option<Arc<HashMap<String, Arc<Vec<u8>>>>>,
    shared: Arc<RwLock<UrlImageCache>>,
    blocked: Arc<HashSet<String>>,
    fixture: bool,
}

impl RemoteFetcher for CachedFetcher {
    fn fetch(&self, url: &str) -> Option<FetchedAsset> {
        if !url.starts_with("https://") || !allowed(url, self.fixture) || refused(url, &self.blocked) {
            return None;
        }
        if let Some(b) = self.local.as_ref().and_then(|m| m.get(url)) {
            return Some(FetchedAsset { bytes: (**b).clone() });
        }
        UrlImageCache::get_or_disk(&self.shared, url).map(|b| FetchedAsset { bytes: (*b).clone() })
    }
    fn has(&self, url: &str) -> bool {
        if !url.starts_with("https://") || !allowed(url, self.fixture) || refused(url, &self.blocked) {
            return false;
        }
        if self.local.as_ref().is_some_and(|m| m.contains_key(url)) {
            return true;
        }
        self.shared.read().ok().is_some_and(|c| c.has_mem_or_disk(url))
    }
}

/// At most this many images per message, each at most `MAX_IMAGE`, all of them at most
/// `MAX_TOTAL`.
const MAX_URLS: usize = 64;
const MAX_IMAGE: usize = 5 * 1024 * 1024;
const MAX_TOTAL: usize = 24 * 1024 * 1024;
/// Downloads at once.
const AT_ONCE: usize = 6;
/// The longest one message's downloads take together; what hasn't arrived by then keeps its
/// placeholder.
const ALL_WITHIN: Duration = Duration::from_secs(20);

/// The one place the app requests remote content: `urls` over https (anything else is refused),
/// with no cookies, no referrer and redirects only to https, each under a time and size limit.
/// A fixture profile trusts only its test authority and loopback hosts.
#[cfg(not(target_arch = "wasm32"))]
type FetchBatch = Vec<(String, Option<Vec<u8>>)>;

#[cfg(not(target_arch = "wasm32"))]
fn fetch(urls: &[String], blocked: &HashSet<String>, fixture: bool, ca: Option<&std::path::Path>, report: &dyn Fn(FetchBatch)) -> HashMap<String, Vec<u8>> {
    fetch_prioritized(urls, blocked, &[], None, AT_ONCE, fixture, ca, report)
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
fn fetch_prioritized(
    urls: &[String],
    blocked: &HashSet<String>,
    priority: &[String],
    url_cache: Option<&Arc<RwLock<UrlImageCache>>>,
    at_once: usize,
    fixture: bool,
    ca: Option<&std::path::Path>,
    report: &dyn Fn(FetchBatch),
) -> HashMap<String, Vec<u8>> {
    let mut out = HashMap::new();
    let prio_set: HashSet<&str> = priority.iter().map(String::as_str).collect();
    let mut seen = HashSet::new();
    let mut prio_urls = Vec::new();
    let mut rest_urls = Vec::new();
    for u in urls {
        if !allowed(u, fixture) || refused(u, blocked) || !seen.insert(u.as_str()) {
            continue;
        }
        if prio_urls.len() + rest_urls.len() >= MAX_URLS {
            break;
        }
        if prio_set.contains(u.as_str()) {
            prio_urls.push(u.clone());
        } else {
            rest_urls.push(u.clone());
        }
    }
    prio_urls.extend(rest_urls);
    let mut urls = prio_urls;
    if urls.is_empty() {
        return out;
    }
    let mut total = 0usize;
    // Satisfy any already-cached URLs from RAM/disk before touching the network.
    if let Some(cache) = url_cache {
        let mut cached_batch = Vec::new();
        let mut missing = Vec::with_capacity(urls.len());
        for u in urls {
            if let Some(arc) = UrlImageCache::get_or_disk(cache, &u)
                && total + arc.len() <= MAX_TOTAL
            {
                total += arc.len();
                let raw = (*arc).clone();
                out.insert(u.clone(), raw.clone());
                cached_batch.push((u, Some(raw)));
            } else {
                missing.push(u);
            }
        }
        if !cached_batch.is_empty() {
            report(cached_batch);
        }
        urls = missing;
        if urls.is_empty() {
            return out;
        }
    }
    let fail_all = |urls: &[String]| report(urls.iter().map(|u| (u.clone(), None)).collect());
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        fail_all(&urls);
        return out;
    };
    let Some(client) = client(fixture, ca, Arc::new(blocked.clone())) else {
        fail_all(&urls);
        return out;
    };
    // Stage in this cache before starting downloads. Removing it unlinks the staging
    // directory too: a late response cannot write into a newly created cache.
    let staging = url_cache.and_then(|cache| {
        let dir = cache.read().ok()?.cache_dir.clone()?;
        inbox_platform::restrict_owner_dir(&dir).ok()?;
        tempfile::Builder::new().prefix(".fetch-").tempdir_in(dir).ok()
    });
    let started = Instant::now();
    let deadline = started + ALL_WITHIN;
    let mut prio_left: HashSet<String> = urls.iter().filter(|u| prio_set.contains(u.as_str())).cloned().collect();
    let had_prio = !prio_left.is_empty();
    let mut early_flushed = false;
    // `at_once` downloads in flight (in-viewport URLs first), each slot refilled as one finishes.
    // Reports immediately once all in-viewport URLs finish, or early at `EARLY_REPORT_AT` (95 ms)
    // so fast above-the-fold images still paint before the 150 ms reveal hold expires.
    let left = rt.block_on(async {
        let mut left: HashSet<String> = urls.iter().cloned().collect();
        let mut queue = urls.into_iter();
        let mut set = tokio::task::JoinSet::new();
        let spawn = |set: &mut tokio::task::JoinSet<_>, url: String| {
            let client = client.clone();
            set.spawn(async move {
                let bytes = download(&client, &url).await;
                (url, bytes)
            });
        };
        for url in queue.by_ref().take(at_once.max(1)) {
            spawn(&mut set, url);
        }
        let mut pending: Vec<(String, Option<Vec<u8>>)> = Vec::new();
        let mut last = started;
        let mut prio_flushed = !had_prio;
        loop {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let next_flush = if !early_flushed && !pending.is_empty() {
                (started + EARLY_REPORT_AT).min(last + REPORT_EVERY)
            } else {
                last + REPORT_EVERY
            };
            let wait = next_flush.max(now).min(deadline) - now;
            match tokio::time::timeout(wait, set.join_next()).await {
                Ok(None) => break,
                Ok(Some(done)) => {
                    if let Some(url) = queue.next() {
                        spawn(&mut set, url);
                    }
                    if let Ok((url, bytes)) = done {
                        left.remove(&url);
                        prio_left.remove(&url);
                        let kept = bytes.filter(|b| total + b.len() <= MAX_TOTAL);
                        if let Some(b) = &kept {
                            total += b.len();
                            if let Some(cache) = url_cache {
                                UrlImageCache::put(cache, &url, Arc::new(b.clone()), staging.as_ref().map(|s| s.path()));
                            }
                            out.insert(url.clone(), b.clone());
                        }
                        pending.push((url, kept));
                    }
                }
                Err(_elapsed) => {}
            }
            let now = Instant::now();
            let prio_done_now = !prio_flushed && prio_left.is_empty();
            let early_due = !early_flushed && now >= started + EARLY_REPORT_AT;
            if !pending.is_empty() && (prio_done_now || early_due || now >= last + REPORT_EVERY) {
                if prio_done_now {
                    prio_flushed = true;
                }
                if early_due {
                    early_flushed = true;
                }
                report(std::mem::take(&mut pending));
                last = now;
            }
        }
        report(pending);
        left
    });
    // Out of time (or a download that failed outright): they failed.
    report(left.into_iter().map(|u| (u, None)).collect());
    out
}

fn allowed(url: &str, fixture: bool) -> bool {
    if !fixture {
        return inbox_html::fetch_allowed(url);
    }
    // A test naming its picture host (debug builds) is held to that host and port, redirects
    // included: any loopback port let a redirect reach another server (round 8's attacker).
    // (The check itself is compiled in debug builds only, so no shipped binary names the variable:
    // Mac round 15's release check looks for it with strings.)
    #[cfg(debug_assertions)]
    if inbox_api::lab_var_os!("INBOX_TEST_PICTURE_HOST").is_some() {
        return inbox_html::test_picture_host(url);
    }
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once(':').map_or(host, |(h, _)| h);
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// Whether a message's download must leave `url` alone: an address that doesn't parse, a known
/// tracker's, or one of the pictures the message's own pass found to be trackers (`blocked` is
/// their keys). The blocked set wins for the address, so a normal picture written as the same
/// address as a pixel isn't fetched either.
fn refused(url: &str, blocked: &HashSet<String>) -> bool {
    inbox_html::url_key(url).is_none_or(|key| crate::mail::trackers::is_tracker(&key) || blocked.contains(&key))
}

#[cfg(not(target_arch = "wasm32"))]
async fn download(client: &reqwest::Client, url: &str) -> Option<Vec<u8>> {
    let mut res = client.get(url).send().await.ok()?;
    if !res.status().is_success() || res.content_length().is_some_and(|n| n as usize > MAX_IMAGE) {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.ok()? {
        if bytes.len() + chunk.len() > MAX_IMAGE {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    // Refused here rather than by the renderer, so the picture keeps its placeholder.
    (!inbox_html::image_too_large(&bytes)).then_some(bytes)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn client(fixture: bool, ca: Option<&std::path::Path>, blocked: Arc<HashSet<String>>) -> Option<reqwest::Client> {
    use rustls::pki_types::{CertificateDer, pem::PemObject};
    use rustls_platform_verifier::BuilderVerifierExt;
    let tls = if fixture {
        // Trust the test authority alone; never the system's roots for a fixture profile.
        let builder = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider())).with_safe_default_protocol_versions().ok()?;
        let mut roots = rustls::RootCertStore::empty();
        roots.add(CertificateDer::from_pem_file(ca?).ok()?).ok()?;
        let mut cfg = builder.with_root_certificates(roots).with_no_client_auth();
        cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        cfg
    } else {
        static PLATFORM_TLS: std::sync::OnceLock<Option<rustls::ClientConfig>> = std::sync::OnceLock::new();
        PLATFORM_TLS
            .get_or_init(|| {
                let builder = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider())).with_safe_default_protocol_versions().ok()?;
                let mut cfg = builder.with_platform_verifier().ok()?.with_no_client_auth();
                cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
                Some(cfg)
            })
            .clone()?
    };
    // A redirect goes on only to where the first request could have gone, and never to a known
    // tracker or a picture this message's pass found to be one.
    let https_only = reqwest::redirect::Policy::custom(move |a| {
        if a.previous().len() >= 3 || a.url().scheme() != "https" || !allowed(a.url().as_str(), fixture) || refused(a.url().as_str(), &blocked) {
            a.stop()
        } else {
            a.follow()
        }
    });
    let builder = reqwest::Client::builder();
    // A name that resolves to the person's own network is refused (a fixture's loopback server
    // is the one exception, and only for a fixture profile).
    let builder = if fixture { builder } else { builder.dns_resolver(Arc::new(PublicOnly)) };
    builder
        .use_preconfigured_tls(tls)
        .redirect(https_only)
        .referer(false)
        .no_proxy()
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0")
        .build()
        .ok()
}

/// Resolves names for picture downloads, refusing any that resolve to the person's own network
/// (`inbox_html::refused_address`): a message mustn't make the app probe it, however its addresses
/// are written.
#[cfg(not(target_arch = "wasm32"))]
struct PublicOnly;

#[cfg(not(target_arch = "wasm32"))]
impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let found = tokio::task::spawn_blocking(move || {
                use std::net::ToSocketAddrs;
                (host.as_str(), 443).to_socket_addrs().map(|a| a.collect::<Vec<_>>())
            })
            .await
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)??;
            if found.is_empty() || found.iter().any(|a| inbox_html::refused_address(a.ip())) {
                return Err("refused: the name resolves to a private or local address".into());
            }
            let addrs: reqwest::dns::Addrs = Box::new(found.into_iter());
            Ok(addrs)
        })
    }
}
