//! Messages that could not be read (round 12): kept as entries with a reason (entry_problem),
//! read again on a schedule until they can be, or until they are gone from the account.
use super::*;
pub use inbox_api::mail::Problem;

/// After a failed read: 1 min, 10 min, 1 h, 6 h, then once a day.
pub fn backoff_ms(tries: i64) -> i64 {
    match tries {
        ..=0 => 60_000,
        1 => 600_000,
        2 => 3_600_000,
        3 => 21_600_000,
        _ => 86_400_000,
    }
}
pub(crate) const PROBLEM_TABLE: &str = "CREATE TABLE IF NOT EXISTS entry_problem(a TEXT,entry TEXT,reason TEXT NOT NULL,tries INTEGER NOT NULL DEFAULT 0,next_ms INTEGER,PRIMARY KEY(a,entry),FOREIGN KEY(a,entry) REFERENCES entries(a,id) ON DELETE CASCADE) WITHOUT ROWID";
impl Store {
    pub(crate) fn init_problems(&self) -> Result<()> {
        self.db.execute_batch(PROBLEM_TABLE)?;
        for (col, ty) in [("tries", "INTEGER NOT NULL DEFAULT 0"), ("next_ms", "INTEGER")] {
            if !self.db.prepare("SELECT 1 FROM pragma_table_info('entry_problem') WHERE name=?1")?.exists([col])? {
                self.db.execute_batch(&format!("ALTER TABLE entry_problem ADD COLUMN {col} {ty}"))?;
            }
        }
        self.db.execute_batch("CREATE INDEX IF NOT EXISTS entry_problem_due ON entry_problem(next_ms) WHERE next_ms IS NOT NULL")?;
        Ok(())
    }
    /// Messages recorded as not readable (one account, or all), with their schedule.
    pub fn problems(&self, a: Option<&str>) -> Result<Vec<Problem>> {
        if !self.has_problem_table()? {
            return Ok(vec![]);
        }
        Ok(self.db.prepare("SELECT a,entry,reason,tries,next_ms FROM entry_problem WHERE (?1 IS NULL OR a=?1) ORDER BY a,entry")?
            .query_map(params![a], |r| Ok(Problem { a: r.get(0)?, entry: r.get(1)?, reason: r.get(2)?, tries: r.get(3)?, next_ms: r.get(4)? }))?
            .collect::<rusqlite::Result<_>>()?)
    }
    fn has_problem_table(&self) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('entry_problem') WHERE name='next_ms')", [], |r| r.get(0))?)
    }
    /// Those due to be read again at `now`, oldest first, at most `limit`.
    pub fn problems_due(&self, now: i64, limit: usize) -> Result<Vec<Problem>> {
        if !self.has_problem_table()? {
            return Ok(vec![]);
        }
        Ok(self.db.prepare("SELECT a,entry,reason,tries,next_ms FROM entry_problem WHERE next_ms IS NOT NULL AND next_ms<=?1 ORDER BY next_ms LIMIT ?2")?
            .query_map(params![now, limit as i64], |r| Ok(Problem { a: r.get(0)?, entry: r.get(1)?, reason: r.get(2)?, tries: r.get(3)?, next_ms: r.get(4)? }))?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn next_problem_due(&self) -> Result<Option<i64>> {
        if !self.has_problem_table()? {
            return Ok(None);
        }
        Ok(self.db.query_row("SELECT min(next_ms) FROM entry_problem WHERE next_ms IS NOT NULL", [], |r| r.get(0))?)
    }
    /// Read again and still unreadable: the next try later (backoff_ms), the reason as now given.
    pub fn problem_retry_failed(&self, a: &str, entry: &str, reason: &str, now: i64) -> Result<()> {
        self.db.execute("UPDATE entry_problem SET tries=tries+1,reason=?3,next_ms=?4+CASE WHEN tries<=0 THEN 600000 WHEN tries=1 THEN 3600000 WHEN tries=2 THEN 21600000 ELSE 86400000 END WHERE a=?1 AND entry=?2 AND next_ms IS NOT NULL", params![a, entry, reason, now])?;
        Ok(())
    }
    /// Not tried now (the account offline or busy): a little later, the count unchanged.
    pub fn problem_postpone(&self, a: &str, entry: &str, now: i64) -> Result<()> {
        self.db.execute("UPDATE entry_problem SET next_ms=?3 WHERE a=?1 AND entry=?2 AND next_ms IS NOT NULL", params![a, entry, now + 300_000])?;
        Ok(())
    }
    /// Every unreadable message (of one account, or all) due now (tooling and "Try again").
    pub fn problems_retry_now(&self, a: Option<&str>, now: i64) -> Result<usize> {
        if !self.has_problem_table()? {
            return Ok(0);
        }
        Ok(self.db.execute("UPDATE entry_problem SET next_ms=?2 WHERE next_ms IS NOT NULL AND (?1 IS NULL OR a=?1)", params![a, now])?)
    }
}
