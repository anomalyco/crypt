//! What is new since an account was first caught up: messages that arrived while the app was
//! watching, for notifications and an "n new" pill. Older mail filled in by backfill is never
//! an arrival.
use crate::{Result, Store};
use rusqlite::{Transaction, params};

/// Arrival rows kept per account (the oldest go first).
const KEEP: i64 = 1000;
/// Grace for a message whose arrival time is a little before the account was caught up.
const GRACE_MS: i64 = 10 * 60 * 1000;
pub struct ArrivalRow {
    pub seq: i64,
    pub account: String,
    pub entry: String,
    pub conversation: String,
    pub at_ms: i64,
    pub date_ms: i64,
    pub author: String,
    pub endpoint: Option<String>,
    pub subject: String,
    pub preview: String,
    pub category: String,
    pub watched: bool,
}
impl Store {
    pub(crate) fn init_arrivals(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS arrival(seq INTEGER PRIMARY KEY AUTOINCREMENT,a TEXT NOT NULL,entry TEXT NOT NULL,conversation TEXT NOT NULL,at_ms INTEGER NOT NULL,FOREIGN KEY(a,entry) REFERENCES entries(a,id) ON DELETE CASCADE);
             CREATE INDEX IF NOT EXISTS arrival_entry ON arrival(a,entry);
             CREATE TABLE IF NOT EXISTS arrival_base(a TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,since_ms INTEGER NOT NULL);",
        )?;
        Ok(())
    }
    /// The account is caught up for the first time: from now on new messages are arrivals.
    pub fn arrivals_from(&self, a: &str, now_ms: i64) -> Result<()> {
        self.db.execute("INSERT OR IGNORE INTO arrival_base VALUES(?1,?2)", params![a, now_ms])?;
        Ok(())
    }
    pub fn newest_arrival(&self) -> Result<i64> {
        Ok(self.db.prepare_cached("SELECT coalesce(max(seq),0) FROM arrival")?.query_row([], |r| r.get(0))?)
    }
    /// Arrivals after `after` (a seq), oldest first, at most `limit`: in an inbox, unread,
    /// still here. In an inbox as it's to be too: what the screener holds and a rule, a block or
    /// the person took isn't new mail while the provider has yet to confirm it. The caller drops
    /// the person's own messages.
    pub fn arrivals(&self, after: i64, limit: usize) -> Result<(Vec<ArrivalRow>, i64)> {
        self.inbox_arrivals(after, limit, true)
    }
    /// The downloader also prepares inbox messages that were already marked read on delivery.
    pub fn inbox_arrivals(&self, after: i64, limit: usize, unread_only: bool) -> Result<(Vec<ArrivalRow>, i64)> {
        let last = self.newest_arrival()?;
        let (has_watched, projected): (bool, bool) = self
            .db
            .prepare_cached("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='watched_conversation'),
                                    EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='scope_slot')")?
            .query_row([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        // Match the list even when this conversation is far down it. The downloader
        // can ask before the projection has been enabled or refreshed.
        let category = if projected {
            "coalesce((SELECT kind FROM scope_slot WHERE (scope,a,id)=('@live',e.a,e.conversation)),c.category)"
        } else {
            "c.category"
        };
        let watched_expr = if has_watched {
            "EXISTS(SELECT 1 FROM watched_conversation wc WHERE (wc.a,wc.conversation)=(e.a,e.conversation))"
        } else {
            "0"
        };
        // Marking read locally takes effect before the provider acknowledges it.
        let pending_read = crate::projection::write_latest_expr("e.a", "e.id", "'unread'");
        let rows = self
            .db
            .prepare(&format!(
                "SELECT v.seq,v.a,v.entry,v.conversation,v.at_ms,e.date_ms,e.author,e.endpoint,c.title,e.preview,{watched_expr},{category} FROM arrival v
                 JOIN entries e ON (e.a,e.id)=(v.a,v.entry) JOIN conversations c ON (c.a,c.id)=(e.a,e.conversation)
                 WHERE v.seq>?1 AND (NOT ?3 OR (e.unread AND coalesce({pending_read},1)))
                   AND (
                     {watched_expr}
                     OR (
                       EXISTS(SELECT 1 FROM memberships m JOIN collections b ON (b.a,b.id)=(m.a,m.box) WHERE (m.a,m.entry)=(e.a,e.id) AND b.role='inbox')
                       AND {}
                     )
                   )
                   AND NOT EXISTS(SELECT 1 FROM memberships m JOIN collections b ON (b.a,b.id)=(m.a,m.box) WHERE (m.a,m.entry)=(e.a,e.id) AND b.role IN ('junk','trash'))
                   AND NOT EXISTS(SELECT 1 FROM collections b WHERE b.a=e.a AND b.role IN ('junk','trash') AND (SELECT p.desired FROM write_job j JOIN write_group g ON g.id=j.op JOIN write_patch p ON p.j=j.j WHERE j.entry=e.id AND g.a=e.a AND p.field='box:'||b.id AND j.state IN ('queued','handed','sending','uncertain','waiting','accepted') ORDER BY j.j DESC LIMIT 1))
                 ORDER BY v.seq LIMIT ?2",
                crate::screener::IN_INBOX
            ))?
            .query_map(params![after, limit as i64, unread_only], |r| {
                Ok(ArrivalRow {
                    seq: r.get(0)?,
                    account: r.get(1)?,
                    entry: r.get(2)?,
                    conversation: r.get(3)?,
                    at_ms: r.get(4)?,
                    date_ms: r.get(5)?,
                    author: r.get(6)?,
                    endpoint: r.get(7)?,
                    subject: r.get(8)?,
                    preview: r.get(9)?,
                    watched: r.get(10)?,
                    category: r.get(11)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok((rows, last))
    }
}
/// A message just stored for the first time: an arrival when its account is caught up and the
/// message is recent (by its arrival time, not its Date header).
pub(crate) fn note(tx: &Transaction<'_>, a: &str, entry: &str, conversation: &str, date_ms: i64) -> Result<()> {
    if !tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='arrival_base')", [], |r| r.get::<_, bool>(0))? {
        return Ok(());
    }
    let now: i64 = tx.query_row("SELECT CAST(unixepoch('subsec')*1000 AS INTEGER)", [], |r| r.get(0))?;
    if tx.execute(
        "INSERT INTO arrival(a,entry,conversation,at_ms) SELECT ?1,?2,?3,?4 WHERE EXISTS(SELECT 1 FROM arrival_base WHERE a=?1 AND ?5>=since_ms-?6)",
        params![a, entry, conversation, now, date_ms, GRACE_MS],
    )? == 1
    {
        tx.execute("DELETE FROM arrival WHERE a=?1 AND seq<=(SELECT seq FROM arrival WHERE a=?1 ORDER BY seq DESC LIMIT 1 OFFSET ?2)", params![a, KEEP])?;
    }
    Ok(())
}
