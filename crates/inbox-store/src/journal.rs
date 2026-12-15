use crate::{Error, Result, Store};
use inbox_source as s;
use rusqlite::{OptionalExtension, params};

impl Store {
    /// Freeze precisely the current Inbox occurrences. Keep unrelated labels and messages.
    pub fn archive(&mut self, conversation: &str) -> Result<i64> {
        let tx = self.db.transaction()?;
        let mut q=tx.prepare("SELECT c.a,a.filing,a.archivable FROM conversations c JOIN accounts a ON a.id=c.a WHERE c.id=?1 LIMIT 2")?;
        let accounts = q
            .query_map([conversation], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, bool>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(q);
        let [(a, filing, true)] = accounts.as_slice() else {
            return Err(Error::Invalid(
                "missing, ambiguous or unarchivable conversation",
            ));
        };
        tx.execute(
            "INSERT INTO ops(a,conversation,verb,state) VALUES(?1,?2,'archive','queued')",
            [a.as_str(), conversation],
        )?;
        let op = tx.last_insert_rowid();
        let n = tx.execute(
            "INSERT INTO patches SELECT m.a,?3,m.entry,m.box,1,0 FROM effective m
            JOIN entries e ON (e.a,e.id)=(m.a,m.entry) JOIN collections b ON (b.a,b.id)=(m.a,m.box)
            WHERE e.a=?1 AND e.conversation=?2 AND b.role='inbox'",
            params![a, conversation, op],
        )?;
        if n == 0 {
            return Err(Error::Invalid("conversation has no eligible Inbox members"));
        }
        if filing == "folders" {
            let dest:String=tx.query_row("SELECT min(id) FROM collections WHERE a=?1 AND role='archive' HAVING count(*)=1",[a],|r|r.get(0))
                .optional()?.ok_or(Error::Invalid("no unique archive mapping"))?;
            tx.execute("INSERT INTO patches SELECT DISTINCT p.a,p.op,p.entry,?2,0,1 FROM patches p WHERE p.op=?1
                AND NOT EXISTS(SELECT 1 FROM effective m WHERE (m.a,m.entry,m.box)=(p.a,p.entry,?2))",params![op,dest])?;
        } else if filing != "labels" {
            return Err(Error::Invalid("unsupported archive policy"));
        }
        tx.commit()?;
        Ok(op)
    }

    pub fn op_state(&self, id: i64) -> Result<String> {
        self.db
            .query_row("SELECT state FROM ops WHERE id=?1", [id], |r| r.get(0))
            .optional()?
            .ok_or(Error::Invalid("unknown operation"))
    }
    /// A queued undo cancels the patch. A posted undo queues a guarded inverse.
    pub fn undo(&mut self, id: i64) -> Result<Option<i64>> {
        let tx = self.db.transaction()?;
        let state: String = tx
            .query_row("SELECT state FROM ops WHERE id=?1", [id], |r| r.get(0))
            .optional()?
            .ok_or(Error::Invalid("unknown operation"))?;
        if state == "queued" {
            tx.execute("UPDATE ops SET state='canceled' WHERE id=?1", [id])?;
            tx.commit()?;
            return Ok(None);
        }
        if state != "applied" {
            return Err(Error::Invalid("operation is not undoable"));
        }
        let conflict:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM patches p WHERE p.op=?1 AND
            (NOT EXISTS(SELECT 1 FROM entries e WHERE (e.a,e.id)=(p.a,p.entry))
             OR p.desired!=EXISTS(SELECT 1 FROM effective m WHERE (m.a,m.entry,m.box)=(p.a,p.entry,p.box))
             OR EXISTS(SELECT 1 FROM patches n JOIN ops o ON o.id=n.op WHERE (n.a,n.entry,n.box)=(p.a,p.entry,p.box)
               AND n.op>p.op AND o.state!='canceled')))",[id],|r|r.get(0))?;
        if conflict {
            return Err(Error::Invalid("newer placement prevents undo"));
        }
        tx.execute("INSERT INTO ops(a,conversation,verb,state,inverse_of) SELECT a,conversation,
            CASE verb WHEN 'archive' THEN 'restore' ELSE 'archive' END,'queued',id FROM ops WHERE id=?1",[id])?;
        let inverse = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO patches SELECT a,?2,entry,box,desired,prior FROM patches WHERE op=?1",
            params![id, inverse],
        )?;
        tx.commit()?;
        Ok(Some(inverse))
    }
    pub fn next_op(&self, a: &str) -> Result<Option<(i64, s::BoundOperation)>> {
        let Some((id, verb)) = self
            .db
            .query_row(
                "SELECT id,verb FROM ops WHERE a=?1 AND state='queued' ORDER BY id LIMIT 1",
                [a],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?
        else {
            return Ok(None);
        };
        let mut q = self
            .db
            .prepare("SELECT DISTINCT entry FROM patches WHERE op=?1 ORDER BY entry")?;
        let targets = q
            .query_map([id], |r| {
                Ok(s::Target {
                    key: r.get(0)?,
                    revision: None,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut patches = self.db.prepare(
            "SELECT entry,box,prior,desired FROM patches WHERE op=?1 ORDER BY entry,box",
        )?;
        let memberships = patches
            .query_map([id], |r| {
                Ok(s::MembershipChange {
                    entry: r.get(0)?,
                    collection: r.get(1)?,
                    before: r.get(2)?,
                    desired: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some((
            id,
            s::BoundOperation {
                id: id.to_string(),
                action: if verb == "archive" {
                    s::Action::Archive
                } else {
                    s::Action::Restore
                },
                targets,
                memberships,
            },
        )))
    }
    /// Synthetic writes have no external side effects: update base and ack together, safe to replay after a crash.
    pub fn settle(&mut self, account: &str, id: i64, report: s::ApplyReport) -> Result<()> {
        let tx = self.db.transaction()?;
        let queued: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM ops WHERE a=?1 AND id=?2 AND state='queued')",
            params![account, id],
            |r| r.get(0),
        )?;
        if !queued {
            return Err(Error::Invalid("not a queued operation for this account"));
        }
        let mut q = tx.prepare("SELECT DISTINCT entry FROM patches WHERE op=?1 ORDER BY entry")?;
        let expected = q
            .query_map([id], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(q);
        let mut received = Vec::new();
        for t in report.targets {
            if !matches!(t.outcome, s::Outcome::Changed | s::Outcome::Unchanged)
                || t.replacement.is_some()
            {
                return Err(Error::Invalid("unsettled target"));
            }
            received.push(t.key);
        }
        received.sort();
        if received != expected {
            return Err(Error::Invalid("incomplete receipt"));
        }
        tx.execute("DELETE FROM memberships WHERE (a,entry,box) IN (SELECT a,entry,box FROM patches WHERE op=?1 AND desired=0)",[id])?;
        tx.execute("INSERT OR IGNORE INTO memberships SELECT a,entry,box FROM patches WHERE op=?1 AND desired=1",[id])?;
        tx.execute("UPDATE ops SET state='applied' WHERE id=?1", [id])?;
        tx.commit()?;
        Ok(())
    }
}
