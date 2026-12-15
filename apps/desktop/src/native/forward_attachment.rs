//! Message › Forward as Attachment: a new message with the original attached as an .eml file
//! (message/rfc822), so it goes as a forwarded message part (`inbox_mail::freeze`). The
//! original is the one Save Original… would save (`original.rs`): the message under the
//! reader's cursor, else the open conversation's newest; from the list, the conversation's
//! newest. The engine's `ExportMessages` writes it into the same kind of private temporary
//! folder, and the draft takes the engine's own copy of it (`AttachFile`) once it's whole;
//! until then its row is "Attaching…", as any file being attached is.

use std::path::PathBuf;

use inbox_api::{Answer, Command, Fault, Key};

use crate::app::App;
use crate::compose::{Attached, Can, Field, FileOp, Mode, Source};
use crate::mail::{Effect, Effects, Event, Item, Mail};

/// What to forward: the conversation, its message (None from the list before its messages are
/// here: every one is written and the newest kept), and its subject.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    key: Key,
    message: Option<String>,
    subject: String,
}

/// An export the engine is writing for a draft, then the file it wrote, until the draft has its
/// own copy.
pub struct Export {
    stage: Stage,
    dir: PathBuf,
    /// The draft's row for the file ("Attaching…" until the engine has its copy).
    token: u64,
    /// The draft holding that row, as last seen (its id changes once the engine begins it).
    draft: String,
    name: String,
}

enum Stage {
    /// The engine is writing it (its request).
    Asked(u64),
    /// Written, for the draft once the outbox knows it by the id the composer shows (a draft
    /// being begun gets the engine's id there a moment before the composer does).
    Written(PathBuf),
    /// The draft is taking its copy.
    Handed,
}

/// What Forward as Attachment would forward now: the conversation in the reader or under the
/// list's cursor, from an account that can send. Not demo mail: nothing was ever sent, so it has
/// no original.
pub fn target(m: &Mail) -> Option<Target> {
    if m.picking() {
        return None;
    }
    let open = m.open_key().cloned();
    let key = match open.clone() {
        Some(k) => k,
        None if m.composing_new() => return None,
        None => match m.cursor()? {
            Item::Thread(k) => k,
            _ => return None,
        },
    };
    let dir = m.directory();
    if dir.account(&key.account).is_none_or(|a| a.info.kind == "synthetic") || crate::compose::can_compose(dir, &key.account) != Can::Yes {
        return None;
    }
    let page = m.reader().page.as_ref().filter(|p| p.key == key);
    let message = match page.filter(|p| !p.messages.is_empty()) {
        // Reading: the message the keys are on, else the newest. The list: the newest.
        Some(p) => {
            let at = open.as_ref().and(m.reader_at()).filter(|id| p.messages.iter().any(|x| x.header.id == *id));
            Some(at.map(str::to_owned).or_else(|| p.messages.last().map(|x| x.header.id.clone()))?)
        }
        // Open, its messages not here yet: Save Original… waits for them too.
        None if open.is_some() => return None,
        None => None,
    };
    let subject = match page {
        Some(p) => p.title.clone(),
        None => m.summary(&key)?.facts.subject.clone(),
    };
    Some(Target { key, message, subject })
}

/// The mail model's step for `Event::ForwardAttachment`: a new message, then the file for it.
pub fn step(m: &mut Mail, now: f64) -> Effects {
    let Some(t) = target(m) else { return Vec::new() };
    let mut fx = m.step(Event::Compose(Mode::New), now);
    fx.push(Effect::ForwardAttachment(t));
    fx
}

/// The new message is open (`Effect::Compose` came first): its subject, the file's row, and the
/// engine asked to write the original.
pub(crate) fn start(s: &mut App, t: Target) {
    let Some(draft) = s.composer.draft.as_ref().filter(|d| d.engine).map(|d| d.id.clone()) else { return };
    let subject = crate::compose::prefixed(Mode::Forward, &t.subject);
    s.composer.edit(Field::Subject).replace_text(subject);
    s.composer.edited(Field::Subject);
    // Named as Save Original… names it.
    let base = if t.subject.trim().is_empty() { "No subject" } else { t.subject.as_str() };
    let name = crate::compose::shown_name(&format!("{}.eml", super::original::safe(base)));
    let token = s.composer.outbox.next_token();
    if let Some(d) = s.composer.draft.as_mut() {
        d.fields.attachments.push(Attached { name: name.clone(), bytes: 0, mime: crate::compose::mime_of(&name), source: Source::Copied, modified_ms: None, engine: None, token: Some(token) });
    }
    s.composer.revision += 1;
    let made = super::original::private_dir();
    let asked = made.as_ref().ok().and_then(|dir| s.submit_native(Command::ExportMessages { key: t.key, message: t.message, dir: dir.clone() }));
    match (made, asked) {
        (Ok(dir), Some(id)) => s.native.forwards.push(Export { stage: Stage::Asked(id), dir, token, draft, name }),
        (made, _) => {
            if let Ok(dir) = made {
                let _removed = std::fs::remove_dir_all(&dir);
            }
            refused(s, &draft, token, &Fault::Stale);
        }
    }
}

/// The engine's answer for an export in flight; false when `id` isn't one.
pub(super) fn answer(s: &mut App, id: u64, result: &Result<Answer, Fault>) -> bool {
    let Some(at) = s.native.forwards.iter().position(|e| matches!(e.stage, Stage::Asked(asked) if asked == id)) else { return false };
    // One file for one message; every message's in the conversation's order, the newest last.
    let file = match result {
        Ok(Answer::Files(files)) => files.last().cloned().ok_or(Fault::Stale),
        Ok(_) => Err(Fault::Stale),
        Err(f) => Err(*f),
    };
    match file {
        Ok(path) => {
            s.native.forwards[at].stage = Stage::Written(path);
            tend(s);
        }
        Err(f) => {
            follow(s);
            let e = s.native.forwards.remove(at);
            let _removed = std::fs::remove_dir_all(&e.dir);
            if let Some(draft) = here(s, &e) {
                refused(s, &draft, e.token, &f);
            }
        }
    }
    true
}

/// Each poll: the draft a row is on, as its id changes; a written file handed to it; and the
/// file let go once the engine has its copy (nothing on its way to it for any draft), or once
/// the person took the row off.
pub(super) fn tend(s: &mut App) {
    if s.native.forwards.is_empty() {
        return;
    }
    follow(s);
    for at in 0..s.native.forwards.len() {
        let e = &s.native.forwards[at];
        let Stage::Written(path) = &e.stage else { continue };
        let Some(draft) = here(s, e).filter(|d| s.composer.outbox.draft(d).is_some()) else { continue };
        let op = FileOp::Path { token: e.token, path: path.clone(), name: e.name.clone(), mime: crate::compose::mime_of(&e.name) };
        s.composer.outbox.file_op(&draft, op);
        s.native.forwards[at].stage = Stage::Handed;
    }
    let quiet = s.composer.outbox.quiet();
    let open: Vec<u64> = s.composer.draft.iter().flat_map(|d| d.fields.attachments.iter().filter_map(|a| a.token)).collect();
    let mut gone = s.native.forwards.iter().map(|e| match e.stage {
        Stage::Asked(_) => false,
        Stage::Written(_) => here(s, e).is_none(),
        Stage::Handed => quiet && !open.contains(&e.token),
    }).collect::<Vec<_>>().into_iter();
    s.native.forwards.retain(|e| {
        let done = gone.next().unwrap_or(false);
        if done {
            let _removed = std::fs::remove_dir_all(&e.dir);
        }
        !done
    });
}

/// The open draft's id for the rows it holds (the engine gives a begun draft its own).
fn follow(s: &mut App) {
    let Some(d) = s.composer.draft.as_ref() else { return };
    for e in &mut s.native.forwards {
        if d.fields.attachments.iter().any(|a| a.token == Some(e.token)) {
            e.draft.clone_from(&d.id);
        }
    }
}

/// The draft that still has export `e`'s row: open, or closed with it kept. None once the
/// person took the row off.
fn here(s: &App, e: &Export) -> Option<String> {
    let has = |d: &&crate::compose::Draft| d.fields.attachments.iter().any(|a| a.token == Some(e.token));
    s.composer.draft.as_ref().filter(has).or_else(|| s.composer.outbox.draft(&e.draft).filter(has)).map(|d| d.id.clone())
}

/// The original couldn't be written: its row comes off, with why beside Send (the words any file
/// that couldn't be attached has).
fn refused(s: &mut App, draft: &str, token: u64, fault: &Fault) {
    if s.composer.draft.as_ref().is_some_and(|d| d.id == draft) {
        if let Some(words) = s.composer.file_refused(draft, Some(token), fault) {
            s.composer.said = Some(words);
        }
        return;
    }
    // Closed meanwhile: its kept copy loses the row, so it never waits on it.
    if let Some(mut d) = s.composer.outbox.draft(draft).cloned() {
        d.fields.attachments.retain(|a| a.token != Some(token));
        s.composer.outbox.save(&mut d);
    }
}
