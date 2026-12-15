//! Drafts saved to the account (round 8): each local draft's copy on the server, what this app
//! last wrote there, and how saving it goes. The copy is also the draft's continuation
//! (draft_continues), so the cleanup that deletes a continued provider draft once it is sent,
//! or discarded past the undo window, deletes this copy the same way.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DraftRemote {
    pub a: String,
    /// The provider's draft (Gmail's draft ID; IMAP: the message's key) and its message.
    pub server: Option<String>,
    pub entry: Option<String>,
    /// The Message-ID of the last write tried (kept before it is sent, so a write whose
    /// answer was lost is known again by it).
    pub mid: Option<String>,
    /// Round 13: the revision marker of the last write tried (X-Inbox-Draft-Revision): the
    /// Message-ID stays for the draft's life; a change elsewhere is told by this. None for a
    /// draft last written by an older build (its Message-ID then tells, as before).
    pub marker: Option<String>,
    pub saved_rev: i64,
    pub saved_ms: Option<i64>,
    /// "pending" | "saving" | "saved" | "waiting" | "off" | "conflict" | "deleted" | "sent"
    pub state: String,
    pub remote_ms: Option<i64>,
    pub attempt: i64,
    pub next_ms: Option<i64>,
    pub reason: Option<String>,
    /// Keep this one: the next save overwrites a copy changed elsewhere.
    pub force: bool,
    /// On a conflict: the message the account's draft holds now, the other version (round 11).
    pub other: Option<String>,
}
impl Store {
    pub(crate) fn init_draft_remote(&self) -> Result<()> {
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS draft_remote(id TEXT PRIMARY KEY,a TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,server TEXT,entry TEXT,mid TEXT,saved_rev INTEGER NOT NULL DEFAULT 0,saved_ms INTEGER,state TEXT NOT NULL DEFAULT 'pending',remote_ms INTEGER,attempt INTEGER NOT NULL DEFAULT 0,next_ms INTEGER,reason TEXT,force INTEGER NOT NULL DEFAULT 0)")?;
        // Round 11: a conflict names the other version.
        if !self.db.prepare("SELECT 1 FROM pragma_table_info('draft_remote') WHERE name='other'")?.exists([])? {
            self.db.execute_batch("ALTER TABLE draft_remote ADD COLUMN other TEXT")?;
        }
        // Round 13: the save's revision marker.
        if !self.db.prepare("SELECT 1 FROM pragma_table_info('draft_remote') WHERE name='marker'")?.exists([])? {
            self.db.execute_batch("ALTER TABLE draft_remote ADD COLUMN marker TEXT")?;
        }
        Ok(())
    }
    pub fn draft_remote(&self, id: &str) -> Result<Option<DraftRemote>> {
        Ok(self.db.query_row("SELECT a,server,entry,mid,saved_rev,saved_ms,state,remote_ms,attempt,next_ms,reason,force,other,marker FROM draft_remote WHERE id=?1", [id], |r| Ok(DraftRemote { marker: r.get(13)?, a: r.get(0)?, server: r.get(1)?, entry: r.get(2)?, mid: r.get(3)?, saved_rev: r.get(4)?, saved_ms: r.get(5)?, state: r.get(6)?, remote_ms: r.get(7)?, attempt: r.get(8)?, next_ms: r.get(9)?, reason: r.get(10)?, force: r.get(11)?, other: r.get(12)? })).optional()?)
    }
    /// Changed elsewhere since our last write: when, and the other version's message.
    pub fn draft_conflict(&self, id: &str, at_ms: i64, other: Option<&str>) -> Result<()> {
        self.db.execute("UPDATE draft_remote SET state='conflict',reason=NULL,remote_ms=?2,other=?3,next_ms=NULL WHERE id=?1", params![id, at_ms, other])?;
        Ok(())
    }
    /// A write is about to be tried with this Message-ID.
    pub fn draft_save_begin(&self, id: &str, a: &str, mid: &str, marker: Option<&str>) -> Result<()> {
        self.db.execute("INSERT INTO draft_remote(id,a,mid,marker,state) VALUES(?1,?2,?3,?4,'saving') ON CONFLICT(id) DO UPDATE SET mid=excluded.mid,marker=excluded.marker,state='saving'", params![id, a, mid, marker])?;
        Ok(())
    }
    /// The server has revision `rev`: its copy is `server` holding `entry`. The copy it
    /// replaced, if another message, is gone from the server: gone here too.
    pub fn draft_saved(&mut self, id: &str, a: &str, server: &str, entry: &str, rev: i64, now: i64) -> Result<()> {
        let old: Option<String> = self.db.query_row("SELECT entry FROM draft_remote WHERE id=?1", [id], |r| r.get(0)).optional()?.flatten();
        let local = self.db.query_row("SELECT EXISTS(SELECT 1 FROM compose_draft WHERE id=?1) OR EXISTS(SELECT 1 FROM discarded_draft WHERE id=?1)", [id], |r| r.get::<_, bool>(0))?;
        self.db.execute("UPDATE draft_remote SET server=?2,entry=?3,saved_rev=?4,saved_ms=?5,state='saved',attempt=0,next_ms=NULL,reason=NULL,remote_ms=NULL,force=0 WHERE id=?1", params![id, server, entry, rev, now])?;
        if local {
            // The continuation is our copy now; the look of a provider draft it began as stays.
            self.db.execute("INSERT INTO draft_continues(id,a,entry) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET a=excluded.a,entry=excluded.entry", params![id, a, entry])?;
        } else {
            // Sent or discarded while this write was on its way: the copy goes now.
            self.db.execute("INSERT OR REPLACE INTO draft_cleanup VALUES(?1,?2,?3,NULL)", params![a, entry, now])?;
        }
        if let Some(old) = old.filter(|o| o != entry) {
            self.ingest_target(a, vec![inbox_source::Change::RemoveEntry(old)])?;
        }
        Ok(())
    }
    pub fn draft_state(&self, id: &str, state: &str, reason: Option<&str>, remote_ms: Option<i64>, next_ms: Option<i64>) -> Result<()> {
        self.db.execute("UPDATE draft_remote SET state=?2,reason=?3,remote_ms=coalesce(?4,remote_ms),next_ms=?5,attempt=CASE WHEN ?2='waiting' THEN attempt+1 ELSE attempt END WHERE id=?1", params![id, state, reason, remote_ms, next_ms])?;
        Ok(())
    }
    /// "Keep this one": the next save overwrites the copy changed elsewhere.
    pub fn draft_keep_local(&self, id: &str) -> Result<bool> {
        Ok(self.db.execute("UPDATE draft_remote SET force=1,state='pending' WHERE id=?1 AND state IN ('conflict','deleted')", [id])? == 1)
    }
    /// Local drafts newer than their server copy (or with none), not stopped by a conflict, a
    /// deletion elsewhere or a server that can't take them: saved again at launch.
    pub fn drafts_to_save(&self) -> Result<Vec<(String, String)>> {
        Ok(self.db.prepare("SELECT d.id,d.a FROM compose_draft d LEFT JOIN draft_remote r ON r.id=d.id WHERE d.revision>coalesce(r.saved_rev,0) AND coalesce(r.state,'pending') NOT IN ('conflict','deleted','off','sent')")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    }
    /// The provider draft a local draft continues (a draft begun on the server), if any.
    pub fn continued_entry(&self, id: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT entry FROM draft_continues WHERE id=?1", [id], |r| r.get(0)).optional()?)
    }
    /// Sent elsewhere (it is in the account's Sent): the local draft goes, no undo.
    pub fn draft_sent_elsewhere(&self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM compose_draft WHERE id=?1", [id])?;
        self.db.execute("DELETE FROM draft_continues WHERE id=?1", [id])?;
        self.db.execute("UPDATE draft_remote SET state='sent' WHERE id=?1", [id])?;
        Ok(())
    }
}
