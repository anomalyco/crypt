//! Label changes made here on Gmail, until Gmail's own history has said them back.
//!
//! Gmail's history comes after the fact, oldest first, a page at a time: the words for "archived"
//! arrive after "archived, then undone" was already done here, and taken as they come they archive
//! the mail again until the page that says "undone" (10 to 30 s at the usual poll). So each label a
//! write changed is kept (`label_due`) until the history names that change; until the last one of a
//! label is named, the label stays as the person last left it, and what the history says meanwhile
//! is kept beside it. Once named, the history rules again, so a change made elsewhere wins. A change
//! the history never names (it was so already) stops counting `WAIT_MS` after it was made, once the
//! history has been read to its end since; the label is then as the history last said.
//!
//! `label_seen` is where in the history each message's labels here stand: the same events read
//! twice (the new-mail look and the sync round both follow it), and events older than a read of the
//! message, change nothing.
use crate::{Result, Store};
use inbox_source::LabelEvent;
use rusqlite::{OptionalExtension, Transaction, params};
use std::collections::BTreeSet;

/// How long a write waits for its own words in the history.
const WAIT_MS: i64 = 120_000;
/// How long a message's place in the history is kept once the history was read past it.
const KEEP_MS: i64 = 600_000;

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
/// A label of a Gmail account, from a write's field.
fn label<'a>(a: &str, field: &'a str) -> Option<&'a str> {
    field.strip_prefix("box:").filter(|b| b.strip_prefix(a).is_some_and(|r| r.starts_with(":g:l:")))
}
impl Store {
    pub(crate) fn init_echo(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS label_due(a TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,entry TEXT NOT NULL,box TEXT NOT NULL,j INTEGER NOT NULL,desired INTEGER NOT NULL,at_ms INTEGER NOT NULL,said INTEGER,PRIMARY KEY(a,entry,box,j)) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS label_seen(a TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,entry TEXT NOT NULL,h INTEGER NOT NULL,at_ms INTEGER NOT NULL,PRIMARY KEY(a,entry)) WITHOUT ROWID;",
        )?;
        Ok(())
    }
    /// Whether any change made here is still to be named by the history.
    pub fn any_label_due(&self, a: &str) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='label_due')", [], |r| r.get::<_, bool>(0))? && self.db.query_row("SELECT EXISTS(SELECT 1 FROM label_due WHERE a=?1)", [a], |r| r.get(0))?)
    }
    /// Messages whose labels were changed here and whose change the history hasn't named yet.
    pub fn labels_due(&self, a: &str) -> Result<BTreeSet<String>> {
        Ok(self.db.prepare("SELECT DISTINCT entry FROM label_due WHERE a=?1")?.query_map([a], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }
}
/// A write of this field was accepted (or was found already so): the history is to say it.
pub(crate) fn expect(tx: &Transaction<'_>, a: &str, entry: &str, j: i64, field: &str, desired: bool, now: i64) -> Result<()> {
    if let Some(b) = label(a, field) {
        tx.prepare("INSERT OR REPLACE INTO label_due VALUES(?1,?2,?3,?4,?5,?6,NULL)")?.execute(params![a, entry, b, j, desired, now])?;
    }
    Ok(())
}
struct Due {
    label: String,
    j: i64,
    desired: bool,
}
fn due(tx: &Transaction<'_>, a: &str, entry: &str) -> Result<Vec<Due>> {
    Ok(tx
        .prepare("SELECT box,j,desired FROM label_due WHERE a=?1 AND entry=?2 ORDER BY j")?
        .query_map([a, entry], |r| Ok(Due { label: r.get(0)?, j: r.get(1)?, desired: r.get(2)? }))?
        .collect::<rusqlite::Result<_>>()?)
}
/// These labels with what the person last did here still standing over them, what they said of
/// it kept.
fn stand(tx: &Transaction<'_>, a: &str, entry: &str, due: &[Due], want: &mut BTreeSet<String>) -> Result<()> {
    let labels: BTreeSet<&str> = due.iter().map(|d| d.label.as_str()).collect();
    for l in labels {
        tx.prepare("UPDATE label_due SET said=?4 WHERE a=?1 AND entry=?2 AND box=?3")?.execute(params![a, entry, l, want.contains(l)])?;
        // A label deleted meanwhile isn't put back.
        let on = due.iter().rfind(|d| d.label == l).is_some_and(|d| d.desired) && tx.prepare("SELECT 1 FROM collections WHERE a=?1 AND id=?2")?.exists([a, l])?;
        if on {
            want.insert(l.to_owned());
        } else {
            want.remove(l);
        }
    }
    Ok(())
}
/// Write a message's labels and flags where they differ; whether anything did.
fn put(tx: &Transaction<'_>, a: &str, entry: &str, want: &BTreeSet<String>, unread: bool, starred: bool) -> Result<bool> {
    let have: BTreeSet<String> = tx.prepare("SELECT box FROM memberships WHERE a=?1 AND entry=?2")?.query_map([a, entry], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut changed = false;
    for b in have.difference(want) {
        tx.prepare("DELETE FROM memberships WHERE a=?1 AND entry=?2 AND box=?3")?.execute(params![a, entry, b])?;
        changed = true;
    }
    for b in want.difference(&have) {
        tx.prepare("INSERT INTO memberships VALUES(?1,?2,?3)")?.execute(params![a, entry, b])?;
        changed = true;
    }
    // A draft sent as it was (its label gone), or a message become one: the conversation's date
    // counts its messages alone.
    for b in have.symmetric_difference(want) {
        if tx.prepare("SELECT 1 FROM collections WHERE a=?1 AND id=?2 AND role='drafts'")?.exists([a, b])? {
            let c: String = tx.query_row("SELECT conversation FROM entries WHERE a=?1 AND id=?2", [a, entry], |r| r.get(0))?;
            crate::imap::refresh_group(tx, a, &c)?;
        }
    }
    // A draft sent elsewhere (Gmail keeps its message, its labels DRAFT → SENT): the message
    // reached Sent without insert_entry, so its recipients are marked written here.
    if !went(tx, a, &have)? && went(tx, a, want)? {
        let at: i64 = tx.query_row("SELECT date_ms FROM entries WHERE a=?1 AND id=?2", [a, entry], |r| r.get(0))?;
        crate::people::sent(tx, a, entry, at)?;
    }
    changed |= tx.prepare("UPDATE entries SET unread=?3,starred=?4 WHERE a=?1 AND id=?2 AND (unread!=?3 OR starred!=?4)")?.execute(params![a, entry, unread, starred])? > 0;
    Ok(changed)
}
/// Whether these boxes make the message one that went: in Sent, and not in Drafts (drafts win).
fn went(tx: &Transaction<'_>, a: &str, boxes: &BTreeSet<String>) -> Result<bool> {
    let (mut sent, mut drafts) = (false, false);
    for b in boxes {
        let role: Option<String> = tx.prepare("SELECT role FROM collections WHERE a=?1 AND id=?2")?.query_row([a, b], |r| r.get(0)).optional()?;
        sent |= role.as_deref() == Some("sent");
        drafts |= role.as_deref() == Some("drafts");
    }
    Ok(sent && !drafts)
}
fn here(tx: &Transaction<'_>, a: &str, entry: &str) -> Result<bool> {
    Ok(tx.prepare("SELECT 1 FROM entries WHERE a=?1 AND id=?2")?.exists([a, entry])?)
}
/// A flag as its label has it, where one was held back; else as given.
fn flag(a: &str, due: &[Due], want: &BTreeSet<String>, label: &str, given: bool) -> bool {
    let l = format!("{a}:g:l:{label}");
    if due.iter().any(|d| d.label == l) { want.contains(&l) } else { given }
}
/// A message's labels as read, not following the history (Change::Placements).
pub(crate) fn place(tx: &Transaction<'_>, a: &str, entry: &str, collections: Vec<String>, unread: bool, starred: bool) -> Result<bool> {
    if !here(tx, a, entry)? {
        return Ok(false);
    }
    let due = due(tx, a, entry)?;
    let mut want: BTreeSet<String> = collections.into_iter().collect();
    stand(tx, a, entry, &due, &mut want)?;
    let (unread, starred) = (flag(a, &due, &want, "UNREAD", unread), flag(a, &due, &want, "STARRED", starred));
    put(tx, a, entry, &want, unread, starred)
}
/// A message's labels as the history gives them, or as read while following it (Change::Labels).
/// True when anything shown changed.
#[allow(clippy::too_many_arguments, reason = "one observation's fields, passed through")]
pub(crate) fn labels(tx: &Transaction<'_>, a: &str, entry: &str, collections: Vec<String>, unread: bool, starred: bool, read: bool, at: u64, events: &[LabelEvent]) -> Result<bool> {
    if !here(tx, a, entry)? {
        return Ok(false);
    }
    let at = i64::try_from(at).unwrap_or(0);
    let seen: i64 = tx.prepare("SELECT h FROM label_seen WHERE a=?1 AND entry=?2")?.query_row([a, entry], |r| r.get(0)).optional()?.unwrap_or(0);
    if at != 0 && at <= seen {
        return Ok(false);
    }
    let mut want: BTreeSet<String> = collections.into_iter().collect();
    let mut due = due(tx, a, entry)?;
    if !due.is_empty() {
        if read {
            // Read after the writes were accepted: what they left is known.
            tx.execute("DELETE FROM label_due WHERE a=?1 AND entry=?2", [a, entry])?;
            due.clear();
        } else {
            for e in events.iter().filter(|e| e.at == 0 || i64::try_from(e.at).is_ok_and(|h| h > seen)) {
                // The oldest write of this label still unnamed that did just this: it, and any
                // before it, is in the history now.
                if let Some(j) = due.iter().find(|d| d.label == e.collection && d.desired == e.added).map(|d| d.j) {
                    tx.prepare("DELETE FROM label_due WHERE a=?1 AND entry=?2 AND box=?3 AND j<=?4")?.execute(params![a, entry, e.collection, j])?;
                    due.retain(|d| d.label != e.collection || d.j > j);
                }
            }
            stand(tx, a, entry, &due, &mut want)?;
        }
    }
    if at != 0 {
        tx.prepare("INSERT INTO label_seen VALUES(?1,?2,?3,?4) ON CONFLICT(a,entry) DO UPDATE SET h=excluded.h,at_ms=excluded.at_ms")?.execute(params![a, entry, at, now_ms()])?;
    }
    let (unread, starred) = (flag(a, &due, &want, "UNREAD", unread), flag(a, &due, &want, "STARRED", starred));
    put(tx, a, entry, &want, unread, starred)
}
/// The history was read to its end: writes it had its time to name and didn't stop counting, and
/// the message's label is as it last said. `through`: the sync round's new position, to forget
/// the places it passed.
pub(crate) fn settle(tx: &Transaction<'_>, a: &str, through: Option<i64>) -> Result<()> {
    let now = now_ms();
    let over: Vec<(String, String, bool, Option<bool>)> = tx
        .prepare("SELECT entry,box,desired,said FROM label_due d WHERE a=?1 AND at_ms<?2 AND j=(SELECT max(j) FROM label_due k WHERE (k.a,k.entry,k.box)=(d.a,d.entry,d.box))")?
        .query_map(params![a, now - WAIT_MS], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (entry, label, desired, said) in over {
        if let Some(v) = said.filter(|v| *v != desired) {
            crate::outbox::assign(tx, a, &entry, &format!("box:{label}"), v)?;
            if let Some(f) = label.strip_prefix(a).and_then(|l| match l {
                ":g:l:UNREAD" => Some("unread"),
                ":g:l:STARRED" => Some("starred"),
                _ => None,
            }) {
                crate::outbox::assign(tx, a, &entry, f, v)?;
            }
        }
        tx.prepare("DELETE FROM label_due WHERE a=?1 AND entry=?2 AND box=?3")?.execute(params![a, entry, label])?;
    }
    if let Some(h) = through {
        tx.prepare("DELETE FROM label_seen WHERE a=?1 AND h<=?2 AND at_ms<?3")?.execute(params![a, h, now - KEEP_MS])?;
    }
    Ok(())
}
