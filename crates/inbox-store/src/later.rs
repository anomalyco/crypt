//! Snooze and send later (round 11), kept in the store so they last across restarts.
//!
//! Snooze: a conversation leaves the inbox until a time (on the account: moved to a label or
//! folder of the app's own, SNOOZE_LABEL) and comes back to the inbox, unread, at the top. The
//! time is known only here: the app returns it when it is running at that time, else at its next
//! start. Moved back to the inbox elsewhere before the time: the snooze ends there.
//!
//! Send later: a frozen message held in the outbox in state 'scheduled' until its time, then put
//! through the ordinary send ('held', due now) by one compare-and-set, so it is never sent twice.
//! A build without this round never sends a 'scheduled' message.
use super::*;
pub use inbox_api::mail::{SNOOZE_LABEL, Snooze};


impl Store {
    pub(crate) fn init_later(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS snoozes(a TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,conversation TEXT NOT NULL,until_ms INTEGER NOT NULL,at_ms INTEGER NOT NULL,label TEXT NOT NULL,state TEXT NOT NULL DEFAULT 'away',returned_ms INTEGER,op INTEGER,relocation TEXT,PRIMARY KEY(a,conversation));
             CREATE INDEX IF NOT EXISTS snoozes_due ON snoozes(state,until_ms);",
        )?;
        // Only the move that put this reminder away may undo it. Older reminders still
        // return normally; don't guess their write group from a time or folder name.
        if !self.db.prepare("SELECT 1 FROM pragma_table_info('snoozes') WHERE name='op'")?.exists([])? {
            self.db.execute_batch("ALTER TABLE snoozes ADD COLUMN op INTEGER")?;
        }
        // An IMAP folder can disappear between discovery and fetching its new name.
        if !self.db.prepare("SELECT 1 FROM pragma_table_info('snoozes') WHERE name='relocation'")?.exists([])? {
            self.db.execute_batch("ALTER TABLE snoozes ADD COLUMN relocation TEXT")?;
        }
        Ok(())
    }
    /// The submission's schedule columns (after init_submissions made the table).
    pub(crate) fn init_schedule(&self) -> Result<()> {
        for (col, ty) in [("scheduled_ms", "INTEGER"), ("released_ms", "INTEGER")] {
            if !self.db.prepare("SELECT 1 FROM pragma_table_info('submission') WHERE name=?1")?.exists([col])? {
                self.db.execute_batch(&format!("ALTER TABLE submission ADD COLUMN {col} {ty}"))?;
            }
        }
        Ok(())
    }
    pub fn snoozes(&self, a: Option<&str>) -> Result<Vec<Snooze>> {
        Ok(self.db.prepare("SELECT a,conversation,until_ms,at_ms,label,state,returned_ms FROM snoozes WHERE (?1 IS NULL OR a=?1) AND state='away' ORDER BY until_ms")?
            .query_map(params![a], |r| Ok(Snooze { a: r.get(0)?, conversation: r.get(1)?, until_ms: r.get(2)?, at_ms: r.get(3)?, label: r.get(4)?, state: r.get(5)?, returned_ms: r.get(6)? }))?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn snooze_of(&self, a: &str, conversation: &str) -> Result<Option<Snooze>> {
        Ok(self.snoozes(Some(a))?.into_iter().find(|s| s.conversation == conversation))
    }
    /// Retry overdue reminders a minute after the last attempt, without delaying any
    /// that become due in the meantime. Both lookups use snoozes_due.
    pub fn next_snooze(&self, looked: i64) -> Result<Option<i64>> {
        let soonest: Option<i64> = self.db.query_row("SELECT min(until_ms) FROM snoozes WHERE state='away'", [], |r| r.get(0))?;
        if soonest.is_none_or(|t| t > looked) {
            return Ok(soonest);
        }
        let next: Option<i64> = self.db.query_row("SELECT min(until_ms) FROM snoozes WHERE state='away' AND until_ms>?1", [looked], |r| r.get(0))?;
        let retry = looked.saturating_add(60_000);
        Ok(Some(next.map_or(retry, |t| t.min(retry))))
    }
    /// Before forgetting a missing IMAP folder, retain each snoozed message's identity.
    /// A name change alone is not proof of a rename. Missing metadata on even one item
    /// prevents returning part of a conversation or acting on a different copy.
    pub(super) fn remember_snooze_folder(&self, a: &str, old: &str, candidate: Option<&str>) -> Result<()> {
        self.db.execute(
            "UPDATE snoozes AS z SET relocation=json_object('folder',?3,'messages',json((
                SELECT json_group_array(json_array(substr(e.id,length(z.label)+1),h.mid,e.size_estimate,e.date_ms))
                FROM write_job j
                LEFT JOIN entries e ON (e.a,e.id,e.conversation)=(z.a,j.entry,z.conversation)
                    AND j.state='applied' AND j.verb='move' AND j.dest=z.label
                    AND substr(e.id,1,length(z.label)+1)=z.label||':'
                LEFT JOIN compose_headers h ON (h.a,h.entry)=(e.a,e.id)
                WHERE j.op=z.op)))
             WHERE z.a=?1 AND z.label=?2 AND z.state='away' AND z.relocation IS NULL",
            params![a, old, candidate],
        )?;
        Ok(())
    }
    /// A newly named folder must have the same UIDVALIDITY, UIDs, Message-IDs, lengths
    /// and internal dates. Only move the exact copies put away, never a new reply.
    pub fn imap_snooze_targets(&self, z: &Snooze) -> Result<Vec<String>> {
        let proof: Option<String> = self.db.query_row(
            "SELECT relocation FROM snoozes WHERE a=?1 AND conversation=?2 AND state='away'",
            params![z.a,z.conversation], |r| r.get(0),
        )?;
        let Some(proof) = proof else {
            return self.scoped_targets(&z.label, &z.a, &z.conversation);
        };
        let (folder, expected): (String, usize) = self.db.query_row(
            "SELECT coalesce(json_extract(?1,'$.folder'),?2),json_array_length(?1,'$.messages')",
            [&proof, &z.label], |r| Ok((r.get(0)?,r.get(1)?)),
        )?;
        let mut stmt = self.db.prepare(
            "SELECT e.id FROM json_each(?1,'$.messages') p
             JOIN entries e ON (e.a,e.id)=(?2,?3||json_extract(p.value,'$[0]'))
             JOIN compose_headers h ON (h.a,h.entry)=(e.a,e.id)
             JOIN collections c ON c.a=e.a AND c.id=?3 AND c.role='custom'
             WHERE e.conversation=?4 AND h.mid!='' AND h.mid=json_extract(p.value,'$[1]')
               AND e.size_estimate=json_extract(p.value,'$[2]') AND e.date_ms=json_extract(p.value,'$[3]')")?;
        let ids = stmt.query_map(params![proof,z.a,folder,z.conversation], |r| r.get::<_,String>(0))?
            .collect::<rusqlite::Result<std::collections::BTreeSet<_>>>()?;
        if ids.is_empty() || ids.len() != expected {
            return Ok(vec![]);
        }
        let mut current = self.scoped_targets(&folder, &z.a, &z.conversation)?;
        current.retain(|id| ids.contains(id));
        Ok(if current.len() == expected { current } else { vec![] })
    }
    /// Snoozes moved back to the inbox elsewhere before their time (a message of the conversation
    /// is in the account's inbox again): ended without a write. Their (account, conversation).
    pub fn snoozes_ended_elsewhere(&self) -> Result<Vec<(String, String)>> {
        let gone: Vec<(String, String)> = self.db.prepare("SELECT z.a,z.conversation FROM snoozes z WHERE z.state='away' AND EXISTS(SELECT 1 FROM entries e JOIN memberships m ON (m.a,m.entry)=(e.a,e.id) JOIN collections b ON (b.a,b.id)=(m.a,m.box) WHERE e.a=z.a AND e.conversation=z.conversation AND b.role='inbox') AND NOT EXISTS(SELECT 1 FROM write_job j JOIN write_group g ON g.id=j.op WHERE g.a=z.a AND j.thread=z.conversation AND j.state IN ('queued','sending','uncertain','waiting'))")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        for (a, c) in &gone {
            self.db.execute("DELETE FROM snoozes WHERE a=?1 AND conversation=?2 AND state='away'", params![a, c])?;
        }
        Ok(gone)
    }
    /// Back in the inbox at `now`: placed at the top of the inbox (its list date is now).
    pub fn snooze_returned(&mut self, a: &str, conversation: &str, now: i64) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute("UPDATE snoozes SET state='returned',returned_ms=?3,relocation=NULL WHERE a=?1 AND conversation=?2", params![a, conversation, now])?;
        tx.execute("INSERT OR IGNORE INTO projection_dirty(a,id) VALUES(?1,?2)", params![a, conversation])?;
        Self::publish(&tx, true)?;
        tx.commit()?;
        Ok(())
    }
    pub fn snooze_cancel(&self, a: &str, conversation: &str) -> Result<bool> {
        Ok(self.db.execute("DELETE FROM snoozes WHERE a=?1 AND conversation=?2 AND state='away'", params![a, conversation])? == 1)
    }
    /// Put a held message in the outbox until `at_ms` (send later).
    pub fn schedule_submission(&mut self, id: i64, at_ms: i64) -> Result<()> {
        let tx = self.db.transaction()?;
        if tx.execute("UPDATE submission SET state='scheduled',due=?2,scheduled_ms=?2 WHERE id=?1 AND state IN ('held','scheduled')", params![id, at_ms])? != 1 {
            return Err(Error::Invalid("not waiting to be sent"));
        }
        Self::publish(&tx, true)?;
        tx.commit()?;
        Ok(())
    }
    /// Scheduled messages whose time has come.
    pub fn scheduled_due(&self, now: i64) -> Result<Vec<i64>> {
        Ok(self.db.prepare("SELECT id FROM submission WHERE state='scheduled' AND due<=?1 ORDER BY due,id")?.query_map([now], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn next_scheduled(&self) -> Result<Option<i64>> {
        Ok(self.db.query_row("SELECT min(due) FROM submission WHERE state='scheduled'", [], |r| r.get(0))?)
    }
    /// Its time came: into the ordinary send now. False when another turn already did it (the
    /// compare-and-set that keeps it from being sent twice).
    pub fn release_scheduled(&mut self, id: i64, now: i64) -> Result<bool> {
        let tx = self.db.transaction()?;
        let n = tx.execute("UPDATE submission SET state='held',due=?2,released_ms=?2 WHERE id=?1 AND state='scheduled'", params![id, now])?;
        if n == 1 {
            Self::publish(&tx, true)?;
        }
        tx.commit()?;
        Ok(n == 1)
    }
    /// (scheduled for, released at) of a submission.
    pub fn schedule_of(&self, id: i64) -> Result<(Option<i64>, Option<i64>)> {
        Ok(self.db.query_row("SELECT scheduled_ms,released_ms FROM submission WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?)
    }
}
