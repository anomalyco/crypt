//! Mute and block, kept in the store so they last across restarts.
//!
//! A muted conversation's later replies stay out of the inbox unless they're to the person alone;
//! a blocked sender's mail goes to Trash. quiet_seen is the cursor: the newest entry already
//! looked at, set to the newest one when the first rule is added, so mail already here is never
//! taken.
use super::*;
pub use inbox_api::quiet::{Blocked, Muted, Quiet};

/// New mail a mute or a block takes: in one conversation, the messages to move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuietHit {
    pub a: String,
    pub conversation: String,
    pub entries: Vec<String>,
    /// To Trash (a blocked sender's); else out of the inbox (a muted conversation's).
    pub block: bool,
}

impl Store {
    pub(crate) fn init_quiet(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS muted_conversation(a TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,conversation TEXT NOT NULL,at_ms INTEGER NOT NULL,PRIMARY KEY(a,conversation)) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS blocked_sender(address TEXT PRIMARY KEY,name TEXT NOT NULL,at_ms INTEGER NOT NULL,from_a TEXT,from_conversation TEXT) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS quiet_seen(id INTEGER PRIMARY KEY CHECK(id=1),row_id INTEGER NOT NULL);",
        )?;
        Ok(())
    }
    /// The cursor starts now: the first mute or block takes no mail already here.
    fn start_cursor(tx: &Transaction<'_>) -> Result<()> {
        if !tx.query_row("SELECT EXISTS(SELECT 1 FROM muted_conversation) OR EXISTS(SELECT 1 FROM blocked_sender)", [], |r| r.get::<_, bool>(0))? {
            tx.execute("INSERT OR REPLACE INTO quiet_seen(id,row_id) VALUES(1,(SELECT coalesce(max(row_id),0) FROM entries))", [])?;
        }
        Ok(())
    }
    pub fn mute_set(&mut self, a: &str, conversation: &str, on: bool, now: i64) -> Result<bool> {
        let versioned = self.has_table("projection_rev")?;
        let tx = self.db.transaction()?;
        let changed = if on {
            Self::start_cursor(&tx)?;
            tx.execute("INSERT OR REPLACE INTO muted_conversation(a,conversation,at_ms) VALUES(?1,?2,?3)", params![a, conversation, now])? > 0
        } else {
            tx.execute("DELETE FROM muted_conversation WHERE a=?1 AND conversation=?2", params![a, conversation])? > 0
        };
        // A pending select-all snapshot must not include a thread after unmuting.
        if changed && versioned {
            tx.execute("UPDATE projection_rev SET value=value+1", [])?;
        }
        tx.commit()?;
        Ok(changed)
    }
    pub fn block_set(&mut self, address: &str, name: &str, on: bool, from: Option<(&str, &str)>, now: i64) -> Result<bool> {
        let address = address.trim().to_lowercase();
        if !address.contains('@') {
            return Err(Error::Invalid("not an address"));
        }
        if !on {
            return Ok(self.db.execute("DELETE FROM blocked_sender WHERE address=?1", [&address])? > 0);
        }
        let (from_a, from_conversation) = from.unzip();
        let tx = self.db.transaction()?;
        Self::start_cursor(&tx)?;
        tx.execute("INSERT OR REPLACE INTO blocked_sender(address,name,at_ms,from_a,from_conversation) VALUES(?1,?2,?3,?4,?5)", params![address, name.trim(), now, from_a, from_conversation])?;
        tx.commit()?;
        Ok(true)
    }
    pub fn quiet(&self) -> Result<Quiet> {
        Ok(Quiet {
            muted: self.db.prepare("SELECT a,conversation,at_ms FROM muted_conversation ORDER BY at_ms DESC,a,conversation")?
                .query_map([], |r| Ok(Muted { a: r.get(0)?, conversation: r.get(1)?, at_ms: r.get(2)? }))?
                .collect::<rusqlite::Result<_>>()?,
            blocked: self.db.prepare("SELECT address,name,at_ms FROM blocked_sender ORDER BY at_ms DESC,address")?
                .query_map([], |r| Ok(Blocked { address: r.get(0)?, name: r.get(1)?, at_ms: r.get(2)? }))?
                .collect::<rusqlite::Result<_>>()?,
        })
    }
    /// A mute or a block made with a mail action goes with its undo: rows within 15 s either side
    /// of the action's group. True when any went.
    pub fn quiet_undone(&mut self, op: i64) -> Result<bool> {
        let group: Option<(String, i64)> = self.db.prepare_cached("SELECT a,created FROM write_group WHERE id=?1")?.query_row([op], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let Some((a, created)) = group else { return Ok(false) };
        let threads: Vec<String> = self.db.prepare("SELECT DISTINCT thread FROM write_job WHERE op=?1")?.query_map([op], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let tx = self.db.transaction()?;
        let mut n = 0;
        for t in threads {
            n += tx.execute("DELETE FROM muted_conversation WHERE a=?1 AND conversation=?2 AND abs(at_ms-?3)<=15000", params![a, t, created])?;
            n += tx.execute("DELETE FROM blocked_sender WHERE from_a=?1 AND from_conversation=?2 AND abs(at_ms-?3)<=15000", params![a, t, created])?;
        }
        tx.commit()?;
        Ok(n > 0)
    }
    /// Whether a rule and new mail the cursor has not reached are both here.
    pub fn quiet_pending(&self) -> Result<bool> {
        let (cursor, newest): (Option<i64>, i64) = self.db.query_row("SELECT (SELECT row_id FROM quiet_seen WHERE id=1),(SELECT coalesce(max(row_id),0) FROM entries)", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(cursor.is_some_and(|c| newest > c)
            && self.db.query_row("SELECT EXISTS(SELECT 1 FROM muted_conversation) OR EXISTS(SELECT 1 FROM blocked_sender)", [], |r| r.get::<_, bool>(0))?)
    }
    /// The new mail a mute or a block takes, then the cursor moves to the newest entry.
    pub fn quiet_scan(&mut self) -> Result<Vec<QuietHit>> {
        // Unchecked so own_addresses can read through self while the snapshot is open.
        let tx = self.db.unchecked_transaction()?;
        let (newest, cursor): (i64, Option<i64>) = tx.query_row("SELECT (SELECT coalesce(max(row_id),0) FROM entries),(SELECT row_id FROM quiet_seen WHERE id=1)", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let after = cursor.unwrap_or(newest);
        let muted: Vec<(String, String)> = tx.prepare("SELECT a,conversation FROM muted_conversation")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let blocked: Vec<String> = tx.prepare("SELECT address FROM blocked_sender")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let mut hits: Vec<QuietHit> = vec![];
        if !muted.is_empty() || !blocked.is_empty() {
            let rows: Vec<(String, String, String, Option<String>)> = tx.prepare("SELECT a,id,conversation,endpoint FROM entries WHERE row_id>?1 AND row_id<=?2 ORDER BY row_id")?.query_map(params![after, newest], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
            let mut own: std::collections::HashMap<String, Vec<String>> = Default::default();
            for (a, id, conversation, endpoint) in rows {
                if !own.contains_key(&a) {
                    own.insert(a.clone(), self.own_addresses(&a)?.into_iter().map(|v| v.trim().to_lowercase()).collect());
                }
                let mine = own.get(&a).map(Vec::as_slice).unwrap_or_default();
                let endpoint = endpoint.map(|v| v.trim().to_lowercase());
                let blocked_here = endpoint.as_deref().is_some_and(|e| !mine.contains(&e.to_owned()) && blocked.iter().any(|b| b == e));
                let block = blocked_here && !tx.query_row("SELECT EXISTS(SELECT 1 FROM memberships m JOIN collections c ON (c.a,c.id)=(m.a,m.box) WHERE m.a=?1 AND m.entry=?2 AND c.role IN ('trash','junk'))", params![a, id], |r| r.get::<_, bool>(0))?;
                let mute = !block
                    && muted.iter().any(|(ma, mc)| ma == &a && mc == &conversation)
                    && !endpoint.as_deref().is_some_and(|e| mine.contains(&e.to_owned()))
                    && tx.query_row("SELECT EXISTS(SELECT 1 FROM memberships m JOIN collections c ON (c.a,c.id)=(m.a,m.box) WHERE m.a=?1 AND m.entry=?2 AND c.role='inbox')", params![a, id], |r| r.get::<_, bool>(0))?
                    && !to_person_alone(&tx, &a, &id, mine)?;
                if block || mute {
                    if let Some(h) = hits.iter_mut().find(|h| h.a == a && h.conversation == conversation && h.block == block) {
                        h.entries.push(id);
                    } else {
                        hits.push(QuietHit { a, conversation, entries: vec![id], block });
                    }
                }
            }
        }
        tx.execute("INSERT OR REPLACE INTO quiet_seen(id,row_id) VALUES(1,?1)", [newest])?;
        tx.commit()?;
        Ok(hits)
    }
}

/// Addressed to the person alone: at least one 'to' or 'cc' recipient, every one of them the
/// account's own. A message with none is not, and is taken.
fn to_person_alone(tx: &Transaction<'_>, a: &str, entry: &str, own: &[String]) -> Result<bool> {
    let to: Vec<Option<String>> = tx.prepare("SELECT endpoint FROM recipients WHERE a=?1 AND entry=?2 AND role IN ('to','cc')")?.query_map(params![a, entry], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(!to.is_empty() && to.iter().all(|v| v.as_deref().is_some_and(|v| own.contains(&v.trim().to_lowercase()))))
}
