//! The release service supplies rollout and immutable file URLs. As in Hex, only the
//! distributed desktop GUI checks it, after the normal profile guard and instance claim.
mod feed;
mod install;

use super::{App, Tx};
use std::time::{Duration, Instant};

const HOUR: Duration = Duration::from_secs(3600);
pub(super) type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Default)]
pub(super) struct Updates {
    next: Option<Instant>,
    busy: bool,
    enabled: bool,
    current: bool,
    staged: Option<install::Staged>,
    restart: bool,
}

impl Updates {
    pub(super) fn state(&self) -> super::Update {
        if !self.enabled {
            super::Update::Off
        } else if self.ready() {
            super::Update::Ready
        } else if self.busy {
            super::Update::Checking
        } else if self.current {
            super::Update::Current
        } else {
            super::Update::Idle
        }
    }

    pub(super) fn ready(&self) -> bool {
        self.staged.is_some()
    }

    pub(super) fn apply(&mut self) {
        if let Some(staged) = self.staged.take()
            && let Err(e) = staged.apply(self.restart)
        {
            eprintln!("inbox: could not install update: {e}");
        }
    }
}

pub(super) fn poll(s: &mut App, tx: &mut Tx) {
    if s.native.updates.next.is_none() {
        s.native.updates.next = Some(Instant::now());
        let allowed = !s.native.headless
            && !std::env::var_os("INBOX_REAL_PROFILE").is_some_and(|v| v == "1")
            && super::super::guard::real_profile_allowed().0;
        // Opening a profile by override never opts the binary into distribution.
        s.native.updates.enabled = allowed && (!cfg!(target_os = "macos") || inbox_mac::distribution_signed());
    }
    if s.native.updates.enabled && s.native.updates.next.is_none_or(|at| Instant::now() >= at) {
        check(s, tx, false);
    }
}

pub(super) fn press(s: &mut App, tx: &mut Tx) {
    if s.native.updates.ready() {
        // Only arm a restart if the same draft-saving gate as a normal quit permits it.
        if s.save_writing(Some(super::SAVE_WITHIN)) {
            s.native.updates.restart = true;
            tx.quit();
        }
    } else {
        check(s, tx, true);
    }
}

fn check(s: &mut App, tx: &mut Tx, manual: bool) {
    let Some(handle) = s.native.handle.clone() else { return };
    let support = s.profile_path().parent().map(std::path::Path::to_owned);
    let state = &mut s.native.updates;
    if !state.enabled || state.busy {
        return;
    }
    state.busy = true;
    state.current = false;
    state.next = Some(Instant::now() + HOUR);
    tx.wake_after(HOUR);
    let staged = state.staged.take();
    let started = std::thread::Builder::new().name("inbox-update".into()).spawn(move || {
        let result = (|| {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
            rt.block_on(feed::check(support.ok_or("no support directory")?, staged, manual))
        })();
        handle.update(move |s: &mut App, _: &mut Tx| {
            let state = &mut s.native.updates;
            state.busy = false;
            match result {
                #[cfg(windows)]
                Ok(feed::Outcome::Ineligible) => state.enabled = false,
                Ok(feed::Outcome::Current) => state.current = manual,
                Ok(feed::Outcome::Ready(staged)) => state.staged = Some(staged),
                Ok(feed::Outcome::Deferred) => {}
                Err(e) => eprintln!("inbox: update check: {e}"),
            }
        });
    });
    if let Err(e) = started {
        state.busy = false;
        eprintln!("inbox: could not start update check: {e}");
    }
}
