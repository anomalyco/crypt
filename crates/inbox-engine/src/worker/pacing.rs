use super::*;
use s::download::{self, Download};
use std::{future::Future, pin::Pin, sync::Mutex};

/// One non-bursting clock for all background readers of this engine. No lock held over IO.
#[derive(Default)]
pub(super) struct Link {
    next: Mutex<Option<Instant>>,
    pub busy: watch::Sender<bool>,
}
#[derive(Default)]
pub(super) struct Cooldown {
    until: Option<Instant>,
    attempts: u32,
}
impl Cooldown {
    pub fn remaining(&self) -> Duration {
        self.until.map_or(Duration::ZERO, |t| t.saturating_duration_since(Instant::now()))
    }
    pub fn slow(&mut self, hint: Option<u64>) -> Duration {
        let wait = hint.map(Duration::from_secs).unwrap_or_else(|| download::retry_delay(self.attempts))
            .max(Duration::from_millis(100)).max(self.remaining());
        self.attempts = self.attempts.saturating_add(1);
        // Some proxies send a huge unsigned Retry-After. Keep the account waiting rather
        // than overflowing Instant when computing the scheduler's next wakeup.
        let wait = wait.min(Duration::from_secs(100 * 365 * 86400));
        self.until = Some(Instant::now() + wait);
        wait
    }
    pub fn recovering(&self) -> bool { self.attempts > 0 }
}
struct State {
    floor: Option<Duration>,
    slow_until: Instant,
}
pub(super) struct Backfill {
    shared: Arc<Link>,
    pub progress: Arc<download::Progress>,
    state: Mutex<State>,
    rate: usize,
}
impl Backfill {
    pub fn new(shared: Arc<Link>, gmail_imap: bool) -> Self {
        Self { shared, progress: Arc::default(), state: Mutex::new(State { floor: None, slow_until: Instant::now() }),
            rate: if gmail_imap { download::GMAIL_IMAP_RATE } else { download::BYTES_PER_SECOND } }
    }
    /// Bytes already read, counted on the shared clock without waiting: the next background read
    /// waits for them instead (a read whose answer is wanted now, as list previews are).
    pub fn charge(&self, bytes: usize) {
        let charge = Duration::from_secs_f64(bytes as f64 / self.rate as f64);
        let mut next = self.shared.next.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        *next = Some(next.unwrap_or(now).max(now) + charge);
    }
    pub fn window(&self) -> usize {
        if self.slow() { 2 } else { download::WINDOW }
    }
    fn slow(&self) -> bool {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).slow_until > Instant::now()
    }
}
impl Download for Backfill {
    fn wait(&self, bytes: usize) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            if bytes > 0 {
                let rate = if self.slow() { self.rate / 2 } else { self.rate };
                let charge = Duration::from_secs_f64(bytes as f64 / rate as f64);
                let until = {
                    let mut next = self.shared.next.lock().unwrap_or_else(|p| p.into_inner());
                    let now = Instant::now();
                    let end = next.unwrap_or(now).max(now) + charge;
                    *next = Some(end);
                    end
                };
                let _wait = self.progress.waiting(download::Wait::Budget);
                tokio::time::sleep_until(until.into()).await;
            }
            let mut priority = self.shared.busy.subscribe();
            let _wait = self.progress.waiting(download::Wait::Foreground);
            let _ready = priority.wait_for(|busy| !busy).await;
        })
    }
    fn response(&self, elapsed: Duration) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let floor = state.floor.map_or(elapsed, |f| f.min(elapsed));
        state.floor = Some(floor);
        if elapsed > floor * 2 + Duration::from_millis(40) {
            state.slow_until = state.slow_until.max(Instant::now() + Duration::from_secs(10));
        }
    }
    fn throttled(&self) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.slow_until = Instant::now() + Duration::from_secs(60);
    }
}
