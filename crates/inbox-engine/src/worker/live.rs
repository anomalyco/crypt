//! New mail as it happens: IMAP IDLE on the inbox, checks on demand ("Check for New Mail",
//! window activation, "Try now") and a shorter poll while a window is active.
use super::*;
/// How often to look for new mail while a window is active.
pub(super) const FOREGROUND_POLL: Duration = Duration::from_secs(15);
/// IDLE is renewed before servers drop it (RFC 2177: 29 minutes at most).
const IDLE_MAX: Duration = Duration::from_secs(25 * 60);
/// Round 12: a Gmail account with a window active looks every 5 s (history.list, 2 units).
pub(super) const FOREGROUND_POLL_GMAIL: Duration = Duration::from_secs(5);
pub(super) fn interval(poll: Duration, foreground: bool, idling: bool, gmail: bool) -> Duration {
    if foreground && !idling { poll.min(if gmail { FOREGROUND_POLL_GMAIL } else { FOREGROUND_POLL }) } else { poll }
}
/// Round 12: while a Gmail account's first pass (or any backlog) downloads, how often its newest
/// inbox mail is looked at: every 5 s while a window is active, at most every 30 s otherwise.
pub(super) const PASS_HEAD_FOREGROUND: Duration = Duration::from_secs(5);
impl Worker {
    pub(super) fn pass_head_interval(&self) -> Duration {
        if self.foreground { PASS_HEAD_FOREGROUND.min(self.poll) } else { self.poll.min(Duration::from_secs(30)) }
    }
    pub(super) fn check_now(&mut self, account: Option<&str>) -> Result<()> {
        let list: Vec<String> = match account {
            Some(a) => vec![self.account_id(a)?],
            None => self.accounts.keys().cloned().collect(),
        };
        for a in list {
            if let Some(w) = self.accounts.get_mut(&a) {
                if !w.cooldown.lock().unwrap_or_else(|p| p.into_inner()).remaining().is_zero() { continue; }
                w.attempt = 0;
                if w.state == SyncState::SignInNeeded {
                    continue;
                }
                w.due = Instant::now();
            }
            // Gmail: a history check even while a long sync runs; IMAP: a round when idle.
            if let Err(f) = self.check_head(&a, None)
                && f != Fault::Full
            {
                self.sync_end(&a, Err(f));
            }
        }
        Ok(())
    }
    pub(super) fn set_foreground(&mut self, on: bool) {
        self.foreground = on;
        let now = Instant::now();
        for (a, w) in self.accounts.iter_mut() {
            if w.job.is_none() && w.state == SyncState::Idle {
                let idling = self.idlers.contains_key(a);
                let gmail = self.google_clients.contains_key(a);
                let next = now + interval(self.poll, on, idling, gmail);
                if next < w.due {
                    w.due = next;
                } else if !on && w.due > now {
                    // Back in the background: a check due 15 s after the last round now comes the
                    // background interval after it (the round ended at due minus the foreground one).
                    w.due += interval(self.poll, false, idling, gmail).saturating_sub(interval(self.poll, true, idling, gmail));
                }
            }
        }
    }
    /// Wait in IDLE on an IMAP inbox, if the server can and the account syncs by itself.
    pub(super) fn start_idle(&mut self, a: &str) -> Result<()> {
        if !self.fetches(a) || !self.auto || self.path == NetworkPath::Offline || self.idlers.contains_key(a) || self.google_config(a)?.is_some() {
            return Ok(());
        }
        let c = self.config(a)?;
        if !c.caps.split_whitespace().any(|v| v.eq_ignore_ascii_case("IDLE")) {
            return Ok(());
        }
        let dir = self.dir.clone();
        let fixture = self.fixture;
        let account = a.to_owned();
        let job = self.jobs.spawn(async move {
            let result = async {
                let imap = connect(c, dir, fixture, vec![], false).await?;
                Ok(imap.idle_inbox(IDLE_MAX).await?)
            }
            .await;
            Done::Idle { a: account, result }
        });
        self.idlers.insert(a.into(), job);
        Ok(())
    }
    pub(super) fn finish_idle(&mut self, a: String, result: Result<bool>) {
        if self.idlers.remove(&a).is_none() || !self.accounts.contains_key(&a) {
            return;
        }
        match result {
            // New mail (or a change): fetch it now; the round's end waits in IDLE again.
            Ok(true) => {
                if let Err(f) = self.check_head(&a, None)
                    && f != Fault::Full
                {
                    self.sync_end(&a, Err(f));
                }
            }
            // Renewed after IDLE_MAX.
            Ok(false) => {
                crate::log::ok_or_note("start_idle failed", self.start_idle(&a));
            }
            // The next successful round tries IDLE again; polling covers the gap.
            Err(_) => {}
        }
    }
}
