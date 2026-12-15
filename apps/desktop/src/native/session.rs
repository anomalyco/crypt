//! The window as the person left it: the frame agent's `mail::Place` (mailbox, open
//! conversation or cursor, which pane has the keys, the list's scroll, an open draft), kept under
//! `session` in the preferences file whenever it changes (written off the frame, at most every
//! two seconds while scrolling, so a crash keeps the last of it). The window's frame is AppKit's
//! (`mod.rs`); the sidebar, list width and bundles are kept with the frame settings.
//!
//! At launch the mailbox comes back before the first list is asked for, so the window opens on
//! it; the rest (`App::restore_place`) once that list has landed; the draft once the outbox
//! knows it (an account's drafts are listed a moment after launch), caret and all.
//!
//! Writing is never lost: quitting and closing the window save the open draft at once
//! (`App::save_writing`); a crash can't reach the engine, so the panic hook writes the draft as
//! last typed beside the profile (`unsaved-draft.json`) and the next launch puts it back into
//! that draft when it opens.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use rune::time::Instant;

use rune::Tx;

use crate::app::App;
use crate::compose::Draft;
use crate::host::Host;
use crate::mail::{Event, Place};

/// How often a changing place (a scroll) is written at most.
const EVERY: Duration = Duration::from_secs(2);
/// How long a restored draft may take to be listed before it's given up.
const DRAFT_WAIT: Duration = Duration::from_secs(8);
/// The draft as last typed, beside the profile, written only by the panic hook.
const UNSAVED: &str = "unsaved-draft.json";
/// A place kept longer ago than this (a night, a day away) comes back as the inbox's top: the
/// mailbox, conversation and scroll of yesterday are history by now. A draft still comes back.
const STALE_MS: i64 = 8 * 60 * 60 * 1000;

/// Where the restore is.
#[derive(Default, Debug)]
pub enum Restore {
    /// Nothing kept, or done.
    #[default]
    Done,
    /// The mailbox is back; the rest waits for its list.
    Waiting(Box<Place>),
    /// Everything but the draft is back; it waits for the outbox to know it.
    Draft { id: String, until: Instant },
}

/// The open draft as last typed, for the panic hook: where it goes, and the draft.
static LAST: Mutex<Option<(PathBuf, Draft)>> = Mutex::new(None);

/// Keeps the place when it changed (after the restore, so a half-restored one isn't kept), at
/// most every `EVERY`, with a wake for the last change of a burst. And the open draft as last
/// typed, for a crash.
pub(super) fn keep(s: &mut App, tx: &mut Tx) {
    // A headless run keeps its place only with a settings folder of its own (Rune's isolated-run
    // variables), so a walk can quit and come back to it; others keep nothing.
    if s.native.headless && !["RUNE_PREFS_DIR", "RUNE_DIRS_ROOT"].iter().any(|v| std::env::var_os(v).is_some()) {
        return;
    }
    // What's in the fields now, cheaply: a keystroke changes a length or the caret even where the
    // composer's revision doesn't move.
    let seen = if s.composer.draft.is_none() {
        0
    } else {
        use crate::compose::Field;
        let c = &s.composer;
        let lens = [Field::To, Field::Cc, Field::Bcc, Field::Subject, Field::Body].map(|f| c.edit_ref(f).text.len() as u64);
        let caret = c.edit_ref(Field::Body).focus as u64;
        lens.iter().fold(c.revision.wrapping_mul(31).wrapping_add(caret) | 1, |h, l| h.wrapping_mul(1_000_003).wrapping_add(*l))
    };
    if seen != s.native.draft_seen {
        s.native.draft_seen = seen;
        s.composer.collect();
        let last = s.composer.draft.clone().map(|d| (s.profile_path().join(UNSAVED), d));
        if let Ok(mut slot) = LAST.lock() {
            *slot = last;
        }
    }
    if !matches!(s.native.restore, Restore::Done) || !s.mail.ready() {
        return;
    }
    let now = s.place();
    if now == s.native.kept {
        return;
    }
    let at = Instant::now();
    // Leaving a mailbox or closing a draft can be the last thing before a quit.
    // Don't let the scroll throttle reopen a composer the person just dismissed.
    let same_place = now.draft == s.native.kept.draft && now.mailbox == s.native.kept.mailbox;
    match s.native.kept_at.map(|t| t + EVERY) {
        Some(due) if same_place && at < due => tx.wake_after(due - at),
        _ => {
            s.save_session(&super::Session { place: now.clone(), at_ms: Some(crate::compose::now_ms()) });
            s.native.kept = now;
            s.native.kept_at = Some(at);
        }
    }
}

/// The open draft as it is in the fields now, for `write_unsaved` (a quit whose save failed).
pub(super) fn keep_now(s: &mut App) {
    s.composer.collect();
    let last = s.composer.draft.clone().map(|d| (s.profile_path().join(UNSAVED), d));
    if let Ok(mut slot) = LAST.lock() {
        *slot = last;
    }
}

/// The panic hook's part (and a quit whose save failed): the open draft as last typed, written
/// beside the profile. Written whole or not at all (a temporary file renamed into place), so a
/// full disk leaves no half file and an earlier copy stands. Returns whether it was written.
pub(super) fn write_unsaved() -> bool {
    let Some((path, draft)) = LAST.try_lock().ok().and_then(|g| g.clone()) else { return false };
    let Ok(json) = serde_json::to_vec(&draft) else { return false };
    let tmp = path.with_extension("json.tmp");
    #[cfg(not(windows))]
    if std::fs::write(&tmp, json).and_then(|()| std::fs::rename(&tmp, &path)).is_ok() {
        return true;
    }
    // Windows won't rename over a file another process holds open; `atomic_replace` retries.
    #[cfg(windows)]
    if std::fs::write(&tmp, json).and_then(|()| inbox_platform::atomic_replace(&tmp, &path)).is_ok() {
        return true;
    }
    let _removed = std::fs::remove_file(&tmp);
    false
}

/// At launch, before the first list: the mailbox the person left, and a draft a crash kept. A
/// place kept a night ago or more opens the inbox at its top instead (only its draft comes back),
/// as Superhuman opens on Important.
pub(crate) fn begin(s: &mut App, saved: Option<super::Session>) {
    let unsaved = s.profile_path().join(UNSAVED);
    if let Ok(bytes) = std::fs::read(&unsaved) {
        let _removed = std::fs::remove_file(&unsaved);
        s.native.unsaved = serde_json::from_slice::<Draft>(&bytes).ok();
    }
    let Some(super::Session { place: saved, at_ms }) = saved else { return };
    let stale = at_ms.is_some_and(|at| crate::compose::now_ms().saturating_sub(at) > STALE_MS);
    if std::env::var_os("INBOX_METRICS").is_some() && at_ms.is_some() {
        eprintln!("inbox: the place was kept {} min ago{}", at_ms.map_or(0, |at| crate::compose::now_ms().saturating_sub(at) / 60_000), if stale { ": the inbox at its top" } else { "" });
    }
    let saved = if stale { Place { draft: saved.draft, ..Place::default() } } else { saved };
    if let Some(scope) = s.mail.scope_of_place(&saved.mailbox).filter(|sc| *sc != inbox_core::MailScope::Inboxes) {
        s.step(Event::SetScope(scope));
    }
    // The conversation it comes back to is read while the list is, for the reader's first frame.
    if let Some(at) = saved.open.as_ref().or(saved.cursor.as_ref()) {
        s.mail.prepare_at_launch(inbox_api::Key::new(at.account.clone(), at.conversation.clone()));
    }
    s.native.kept = saved.clone();
    s.native.restore = Restore::Waiting(Box::new(saved));
}

/// Once the list has landed: the place (`App::restore_place`), then its draft once the outbox
/// knows it, with the crash-kept text put back in.
pub(super) fn finish(s: &mut App, tx: &mut Tx) {
    match std::mem::take(&mut s.native.restore) {
        Restore::Done => {}
        Restore::Waiting(mut place) => {
            if !s.mail.ready() || !s.mail.idle() {
                s.native.restore = Restore::Waiting(place);
                return;
            }
            tx.instant();
            let draft = place.draft.take();
            s.restore_place(*place, tx);
            if let Some(id) = draft {
                s.native.restore = Restore::Draft { id, until: Instant::now() + DRAFT_WAIT };
            }
        }
        Restore::Draft { id, until } => {
            if s.composer.outbox.draft(&id).is_some() {
                s.send(Event::OpenDraft(id), tx);
            } else if Instant::now() < until {
                s.native.restore = Restore::Draft { id, until };
                tx.wake_after(Duration::from_millis(250));
                return;
            }
        }
    }
    // A crash's last words go back into their draft once it's open.
    if let Some(open) = s.composer.draft.as_ref().map(|d| d.id.clone())
        && s.native.unsaved.as_ref().is_some_and(|u| u.id == open)
        && let Some(mut d) = s.native.unsaved.take()
    {
        if let Some(current) = s.composer.draft.as_ref() {
            d.revision = current.revision;
        }
        s.composer.load(d);
        s.composer.save_now();
        s.native.draft_seen = u64::MAX;
    }
}
