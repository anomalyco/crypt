//! "Remind me if no reply" (follow-ups), kept in the store so they last across restarts.
//!
//! A follow-up brings a conversation back to the inbox at a time unless someone else writes in
//! it first: a reply is someone else's message dated after the person's newest one (after_ms).
//! Set on a draft, it waits for that message to go (followups_settle), then for a reply to it,
//! and is kept as 'returned' for the reader's line for 30 days after it came back.
use super::*;
pub use inbox_api::followup::FollowUp;

impl Store {
    pub(crate) fn init_followups(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS followups(id INTEGER PRIMARY KEY,a TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,conversation TEXT,draft TEXT,after_ms INTEGER NOT NULL,until_ms INTEGER NOT NULL,at_ms INTEGER NOT NULL,state TEXT NOT NULL DEFAULT 'waiting',returned_ms INTEGER);
             CREATE INDEX IF NOT EXISTS followups_due ON followups(state,until_ms);
             CREATE INDEX IF NOT EXISTS followups_of ON followups(a,conversation);",
        )?;
        Ok(())
    }
    /// Set on a conversation: a reply is someone else's message after the person's newest one.
    /// Refused where the person didn't write last: a reply is already in, and the settle would
    /// end it at once.
    pub fn followup_on(&mut self, a: &str, conversation: &str, until_ms: i64, now: i64) -> Result<FollowUp> {
        let own: Vec<String> = self.own_addresses(a)?.into_iter().map(|v| v.trim().to_lowercase()).collect();
        let tx = self.db.transaction()?;
        // The row's newest message as the list's summary reads it (projection::newest): a saved
        // draft says nothing of who wrote last.
        let last: Option<String> = tx
            .query_row(&format!("SELECT endpoint FROM entries WHERE row_id={}", projection::newest("?1,?2", "e.row_id")), params![a, conversation], |r| r.get(0))
            .optional()?
            .flatten();
        if !last.is_some_and(|e| own.contains(&e.trim().to_lowercase())) {
            return Err(Error::Invalid("no reply to wait for"));
        }
        let mut newest: Option<i64> = None;
        for v in &own {
            if let Some(d) = tx.query_row("SELECT max(date_ms) FROM entries WHERE a=?1 AND conversation=?2 AND endpoint IS NOT NULL AND lower(trim(endpoint))=?3", params![a, conversation, v], |r| r.get::<_, Option<i64>>(0))? {
                newest = Some(newest.map_or(d, |n| n.max(d)));
            }
        }
        let after_ms = newest.unwrap_or(now);
        tx.execute("DELETE FROM followups WHERE a=?1 AND conversation=?2", params![a, conversation])?;
        tx.execute("INSERT INTO followups(a,conversation,after_ms,until_ms,at_ms) VALUES(?1,?2,?3,?4,?5)", params![a, conversation, after_ms, until_ms, now])?;
        let f = tx.query_row(&format!("SELECT {FOLLOWUP_COLUMNS} FROM followups WHERE id=?1"), [tx.last_insert_rowid()], followup_row)?;
        tx.commit()?;
        Ok(f)
    }
    /// Set on a draft: it waits for that message to go (followups_settle), then for a reply to it.
    pub fn followup_on_draft(&mut self, a: &str, draft: &str, until_ms: i64, now: i64) -> Result<FollowUp> {
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM followups WHERE a=?1 AND draft=?2 AND conversation IS NULL", params![a, draft])?;
        tx.execute("INSERT INTO followups(a,draft,after_ms,until_ms,at_ms) VALUES(?1,?2,?3,?4,?3)", params![a, draft, now, until_ms])?;
        let f = tx.query_row(&format!("SELECT {FOLLOWUP_COLUMNS} FROM followups WHERE id=?1"), [tx.last_insert_rowid()], followup_row)?;
        tx.commit()?;
        Ok(f)
    }
    pub fn followup_end(&mut self, a: &str, conversation: &str) -> Result<bool> {
        Ok(self.db.execute("DELETE FROM followups WHERE a=?1 AND conversation=?2", params![a, conversation])? > 0)
    }
    pub fn followup_end_draft(&mut self, a: &str, draft: &str) -> Result<bool> {
        Ok(self.db.execute("DELETE FROM followups WHERE a=?1 AND draft=?2 AND conversation IS NULL", params![a, draft])? > 0)
    }
    /// Whether any follow-up rows exist in the store (used to route FollowUps reads off the writer when empty).
    pub fn has_followups(&self) -> Result<bool> {
        Ok(self.db.prepare_cached("SELECT EXISTS(SELECT 1 FROM followups)")?.query_row([], |r| r.get(0))?)
    }
    pub fn followups(&self, a: Option<&str>) -> Result<Vec<FollowUp>> {
        Ok(self.db.prepare(&format!("SELECT {FOLLOWUP_COLUMNS} FROM followups WHERE (?1 IS NULL OR a=?1) AND state IN ('waiting','returned') ORDER BY until_ms,id"))?
            .query_map(params![a], followup_row)?.collect::<rusqlite::Result<_>>()?)
    }
    /// The earliest time a follow-up is due.
    pub fn next_followup(&self) -> Result<Option<i64>> {
        Ok(self.db.query_row("SELECT min(until_ms) FROM followups WHERE state='waiting'", [], |r| r.get(0))?)
    }
    /// The earliest time a follow-up is due after `after` (one that came due since the tick last
    /// looked).
    pub fn next_followup_after(&self, after: i64) -> Result<Option<i64>> {
        Ok(self.db.query_row("SELECT min(until_ms) FROM followups WHERE state='waiting' AND until_ms>?1", [after], |r| r.get(0))?)
    }
    /// A draft's follow-up moves onto the conversation its message went to, or goes at its time
    /// when the message never went; a reply from someone else ends one, waiting or returned; a
    /// returned row older than 30 days goes. Their (account, conversation), for the caller's
    /// change notice.
    pub fn followups_settle(&mut self, now: i64) -> Result<Vec<(String, String)>> {
        let accounts: Vec<String> = self.db.prepare_cached("SELECT DISTINCT a FROM followups")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        if accounts.is_empty() {
            return Ok(vec![]);
        }
        let mut own: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
        for a in accounts {
            own.insert(a.clone(), self.own_addresses(&a)?.into_iter().map(|v| v.trim().to_lowercase()).collect());
        }
        let mut changed: Vec<(String, String)> = vec![];
        let tx = self.db.transaction()?;
        let drafts: Vec<(i64, String, String, i64)> = tx.prepare("SELECT id,a,draft,until_ms FROM followups WHERE state='waiting' AND conversation IS NULL AND draft IS NOT NULL ORDER BY id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
        for (id, a, draft, until_ms) in drafts {
            let sent: Option<(String, i64)> = tx.query_row("SELECT thread,due FROM submission WHERE a=?1 AND state='accepted' AND thread IS NOT NULL AND json_extract(draft,'$.id')=?2 ORDER BY id DESC LIMIT 1", params![a, draft], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            if let Some((conversation, due)) = sent {
                tx.execute("DELETE FROM followups WHERE a=?1 AND conversation=?2", params![a, conversation])?;
                tx.execute("UPDATE followups SET conversation=?2,after_ms=?3 WHERE id=?1", params![id, conversation, due])?;
                if !changed.contains(&(a.clone(), conversation.clone())) {
                    changed.push((a, conversation));
                }
            } else if until_ms <= now
                && !tx.query_row("SELECT EXISTS(SELECT 1 FROM submission WHERE a=?1 AND json_extract(draft,'$.id')=?2 AND state IN ('held','scheduled','submitting','uncertain','unconfirmed'))", params![a, draft], |r| r.get::<_, bool>(0))? {
                tx.execute("DELETE FROM followups WHERE id=?1", [id])?;
            }
        }
        let rows: Vec<(i64, String, String, i64)> = tx.prepare("SELECT id,a,conversation,after_ms FROM followups WHERE state IN ('waiting','returned') AND conversation IS NOT NULL ORDER BY until_ms,id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
        for (id, a, conversation, after_ms) in rows {
            let replies: Vec<String> = tx.prepare("SELECT endpoint FROM entries WHERE a=?1 AND conversation=?2 AND date_ms>?3 AND endpoint IS NOT NULL")?
                .query_map(params![a, conversation, after_ms], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            if replies.iter().any(|e| !own.get(&a).is_some_and(|mine| mine.contains(&e.trim().to_lowercase()))) {
                tx.execute("DELETE FROM followups WHERE id=?1", [id])?;
                if !changed.contains(&(a.clone(), conversation.clone())) {
                    changed.push((a, conversation));
                }
            }
        }
        tx.execute("DELETE FROM followups WHERE state='returned' AND returned_ms<?1", [now - 30 * 24 * 60 * 60 * 1000])?;
        tx.commit()?;
        Ok(changed)
    }
    /// Follow-ups whose time has come with no reply.
    pub fn followups_due(&self, now: i64) -> Result<Vec<FollowUp>> {
        Ok(self.db.prepare(&format!("SELECT {FOLLOWUP_COLUMNS} FROM followups WHERE state='waiting' AND conversation IS NOT NULL AND until_ms<=?1 ORDER BY until_ms"))?
            .query_map([now], followup_row)?.collect::<rusqlite::Result<_>>()?)
    }
    /// Back in the inbox at `now`: placed at the top of the list as a snooze's return does.
    pub fn followup_returned(&mut self, a: &str, conversation: &str, now: i64) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute("UPDATE followups SET state='returned',returned_ms=?3 WHERE a=?1 AND conversation=?2 AND state='waiting'", params![a, conversation, now])?;
        tx.execute("INSERT OR REPLACE INTO snoozes(a,conversation,until_ms,at_ms,label,state,returned_ms) SELECT ?1,?2,?3,?3,'','returned',?3 WHERE NOT EXISTS(SELECT 1 FROM snoozes WHERE a=?1 AND conversation=?2 AND state='away')", params![a, conversation, now])?;
        tx.execute("INSERT OR IGNORE INTO projection_dirty(a,id) VALUES(?1,?2)", params![a, conversation])?;
        Self::publish(&tx, true)?;
        tx.commit()?;
        Ok(())
    }
}

const FOLLOWUP_COLUMNS: &str = "a,conversation,draft,after_ms,until_ms,at_ms,state,returned_ms";
fn followup_row(r: &rusqlite::Row) -> rusqlite::Result<FollowUp> {
    Ok(FollowUp { a: r.get(0)?, conversation: r.get(1)?, draft: r.get(2)?, after_ms: r.get(3)?, until_ms: r.get(4)?, at_ms: r.get(5)?, state: r.get(6)?, returned_ms: r.get(7)? })
}
