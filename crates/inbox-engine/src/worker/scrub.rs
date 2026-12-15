//! A slow scrub at idle: one table a quiet minute checked by SQLite (quick_check of that table
//! and its indexes, on its own read-only connection, off the worker), every table in turn, so a
//! damaged page nobody reads is found before something needs it. Reported as
//! DirectoryPage.damaged, with the check marker for the next start. Not in Low Power Mode or on
//! battery below half, where the system says so (pmset on the Mac, the platform's power state on
//! Windows and Linux).
use super::*;

struct Scrub {
    tables: Vec<String>,
    at: usize,
    last: Option<Instant>,
    running: bool,
    power: Option<(Instant, bool)>,
    passes: u32,
}
static SCRUB: std::sync::Mutex<Scrub> = std::sync::Mutex::new(Scrub { tables: vec![], at: 0, last: None, running: false, power: None, passes: 0 });
const EVERY: Duration = Duration::from_secs(60);
/// Messages with facts may be left without their authenticated domain; one fill at a time.
static AUTH_LEFT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static FILLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Messages may be left for the schema.org pass (until a pass finds none).
static MARKUP_LEFT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// The scrub may run on this power: on AC, or on battery at half or more, not in Low Power
/// Mode. Read at most every 10 minutes.
fn power_ok(s: &mut Scrub) -> bool {
    if let Some((_, ok)) = s.power.filter(|(t, _)| t.elapsed() < Duration::from_secs(600)) {
        return ok;
    }
    let ok = if cfg!(target_os = "macos") {
        let batt = std::process::Command::new("/usr/bin/pmset").args(["-g", "batt"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        let low_power = std::process::Command::new("/usr/bin/pmset").arg("-g").output().ok().is_some_and(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.split_whitespace().collect::<Vec<_>>() == ["lowpowermode", "1"]));
        let on_battery = batt.contains("'Battery Power'");
        let percent = batt.split(|c: char| c.is_whitespace() || c == ';').find_map(|w| w.strip_suffix('%').and_then(|v| v.parse::<u32>().ok())).unwrap_or(100);
        !low_power && !(on_battery && percent < 50)
    } else if cfg!(any(target_os = "windows", target_os = "linux")) {
        inbox_platform::scrub_power_ok()
    } else {
        true
    };
    s.power = Some((Instant::now(), ok));
    ok
}
impl Worker {
    /// After Ready, once a day at most: SQLite's quick check over the whole file, off the
    /// worker, so damage no read of this session would meet is found and repaired in this
    /// session (round 8), not when a read happens to land on it.
    pub(super) fn launch_check(&mut self) {
        let dir = self.dir.clone();
        let stamp = dir.join(inbox_store::salvage::LAST_CHECK);
        let due = std::fs::metadata(&stamp).and_then(|m| m.modified()).map_or(true, |t| t.elapsed().map_or(true, |e| e > Duration::from_secs(86_400)));
        if !due || crate::api::DAMAGED.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        // Track the SQLite reader itself. Aborting an async wrapper on quit detached
        // its blocking read, lost the completion stamp and raced the WAL checkpoint.
        self.jobs.spawn_blocking(move || {
            if inbox_store::salvage::whole_ok(&dir) {
                crate::log::ok_or_note("marker not written", std::fs::write(&stamp, b""));
            } else {
                crate::api::note_damage();
            }
            Done::LaunchChecked
        });
    }
    /// Messages that carry schema.org facts but were synced before Authentication-Results was
    /// read: their headers read again, 50 an account a quiet turn (Gmail: messages.get with
    /// metadata, 5 units each). Until then their match is unknown and nothing is offered.
    fn auth_fill(&mut self) {
        if !AUTH_LEFT.load(std::sync::atomic::Ordering::Relaxed) || FILLING.load(std::sync::atomic::Ordering::Relaxed) || self.accounts.values().any(|w| w.job.is_some()) || self.path == NetworkPath::Offline {
            return;
        }
        let mut todo = None;
        for a in self.accounts.keys().cloned().collect::<Vec<_>>() {
            if self.down.contains(&a) {
                continue;
            }
            match self.store.markup_without_auth(&a, 50) {
                Ok(v) if !v.is_empty() => {
                    todo = Some((a, v));
                    break;
                }
                _ => {}
            }
        }
        let Some((a, entries)) = todo else {
            AUTH_LEFT.store(false, std::sync::atomic::Ordering::Relaxed);
            return;
        };
        let Ok(remote) = self.remote(&a) else { return };
        let dir = self.dir.clone();
        FILLING.store(true, std::sync::atomic::Ordering::Relaxed);
        self.jobs.spawn(async move {
            let result = async {
                let (src, _, _) = remote.open_source(&dir, false).await?;
                let mut got = vec![];
                for e in entries {
                    match src.compose_headers(&e).await {
                        Ok(h) => got.push((e, Some(h))),
                        // Gone from the server: nothing to read, marked read all the same.
                        Err(x) if x.not_found() => got.push((e, None)),
                        Err(x) if got.is_empty() => return Err(Fault::from(x)),
                        Err(_) => break,
                    }
                }
                Ok(got)
            }
            .await;
            Done::AuthFill { a, result }
        });
    }
    pub(super) fn finish_auth_fill(&mut self, a: String, result: Result<Vec<(String, Option<inbox_source::MailHeaders>)>>) {
        FILLING.store(false, std::sync::atomic::Ordering::Relaxed);
        let Ok(got) = result else { return };
        let mut keys = vec![];
        for (e, h) in got {
            let none = inbox_source::MailHeaders { unsubscribe: None, unsubscribe_post: false, bcc: vec![], delivery_addresses: Default::default(), mid: String::new(), refs: vec![], reply_to: vec![], subject: String::new(), signals: Default::default(), authenticated: None };
            let r = match &h {
                Some(h) => self.store.refresh_headers(&a, &e, h),
                None => self.store.refresh_headers(&a, &e, &none),
            };
            if r.is_ok()
                && let Ok(Some(t)) = self.store.conversation_for(&a, &e)
            {
                keys.push(Key::new(&a, &t));
            }
        }
        crate::log::ok_or_note("change not announced", self.changed(vec![a], keys, false, false, true, false));
    }
    pub(super) fn idle_scrub(&mut self) {
        // The schema.org pass over HTML already here, 50 messages a quiet turn, until none left.
        if MARKUP_LEFT.load(std::sync::atomic::Ordering::Relaxed) && !self.accounts.values().any(|w| w.job.is_some()) {
            match self.store.markup_pass(50) {
                Ok((0, _)) => MARKUP_LEFT.store(false, std::sync::atomic::Ordering::Relaxed),
                Ok((_, found)) if found > 0 => {
                    crate::log::ok_or_note("change not announced", self.changed(vec![], vec![], false, false, true, false));
                }
                Ok(_) => {}
                Err(e) => {
                    let _noted = Fault::from(e); // the conversion notes a full disk or damage, all that is wanted here
                    MARKUP_LEFT.store(false, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        self.auth_fill();
        let test = self.fixture && inbox_source::lab_var_os!("INBOX_TEST_SCRUB_NOW").is_some();
        let mut s = SCRUB.lock().unwrap_or_else(|p| p.into_inner());
        if s.running || (!test && s.last.is_some_and(|t| t.elapsed() < EVERY)) || self.accounts.values().any(|w| w.job.is_some()) || crate::api::DAMAGED.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        s.last = Some(Instant::now());
        if !power_ok(&mut s) {
            return;
        }
        if s.at >= s.tables.len() {
            match self.store.scrub_tables() {
                Ok(t) => {
                    if !s.tables.is_empty() {
                        s.passes += 1;
                    }
                    s.tables = t;
                    s.at = 0;
                }
                Err(e) => {
                    let _noted = Fault::from(e); // the conversion notes a full disk or damage, all that is wanted here
                    return;
                }
            }
        }
        let Some(table) = s.tables.get(s.at).cloned() else { return };
        s.at += 1;
        s.running = true;
        let dir = self.dir.clone();
        self.jobs.spawn(async move {
            let ok = tokio::task::spawn_blocking(move || inbox_store::salvage::check_table(&dir, &table)).await.ok().and_then(|r| r.ok()).unwrap_or(true);
            Done::Scrubbed { ok }
        });
    }
    pub(super) fn finish_scrub(&mut self, ok: bool) {
        SCRUB.lock().unwrap_or_else(|p| p.into_inner()).running = false;
        if !ok {
            // As a damaged read does: the directory says so, the next start checks and repairs.
            crate::api::note_damage();
            crate::log::ok_or_note("change not announced", self.changed(vec![], vec![], true, false, false, false));
        }
    }
}
