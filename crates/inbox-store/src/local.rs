//! Local-only journal: durable before/after patches, distinct from the provider outbox.
use crate::{Error, Result, Store};
use rusqlite::{OptionalExtension, Transaction, params};
pub use inbox_api::mail::Edit;
impl Store {
    pub fn init_local_journal(&self) -> Result<()> {
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS local_actions(id INTEGER PRIMARY KEY, undone INTEGER NOT NULL DEFAULT 0);
     CREATE TABLE IF NOT EXISTS local_fields(op INTEGER REFERENCES local_actions,a TEXT,entry TEXT,field TEXT,before_value INTEGER NOT NULL,after_value INTEGER NOT NULL,
        PRIMARY KEY(op,a,entry,field)); CREATE INDEX IF NOT EXISTS local_history ON local_fields(a,entry,field,op);")?;
        Ok(())
    }
    pub fn local_edit(
        &mut self,
        targets: &[(String, String)],
        scope: &str,
        edit: Edit,
    ) -> Result<Option<i64>> {
        let tx = self.db.transaction()?;
        tx.execute("INSERT INTO local_actions DEFAULT VALUES", [])?;
        let op = tx.last_insert_rowid();
        for (a, id) in targets {
            let (kind, filing): (String, String) =
                tx.query_row("SELECT kind,filing FROM accounts WHERE id=?1", [a], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?;
            if kind != "synthetic" {
                return Err(Error::Invalid("read-only account"));
            }
            match edit {
                Edit::Read(v) => patch(&tx, op, a, id, "unread", !v)?,
                Edit::Star(v) => patch(&tx, op, a, id, "starred", v)?,
                Edit::Archive | Edit::Trash => {
                    let boxes=tx.prepare("SELECT b.id,b.role FROM effective m JOIN collections b ON (b.a,b.id)=(m.a,m.box) WHERE m.a=?1 AND m.entry=?2")?
             .query_map([a,id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
                    let trash = matches!(edit, Edit::Trash);
                    let dest_role = if trash { "trash" } else { "archive" };
                    let dest: Option<String> = if trash || filing == "folders" {
                        Some(tx.query_row("SELECT min(id) FROM collections WHERE a=?1 AND role=?2 HAVING count(*)=1",[a.as_str(),dest_role],|r|r.get(0)).optional()?.ok_or(Error::Invalid("no filing destination"))?)
                    } else {
                        None
                    };
                    for (b, role) in boxes {
                        if Some(&b) != dest.as_ref()
                            && (trash
                                || (filing == "folders" && (scope == b || scope.starts_with('@')))
                                || role == "inbox")
                        {
                            patch(&tx, op, a, id, &format!("box:{b}"), false)?;
                        }
                    }
                    if let Some(b) = dest {
                        patch(&tx, op, a, id, &format!("box:{b}"), true)?;
                    }
                }
            }
        }
        if !tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM local_fields WHERE op=?1)",
            [op],
            |r| r.get::<_, bool>(0),
        )? {
            return Ok(None);
        }
        if self.indexed {
            Self::publish(&tx, false)?;
        }
        tx.commit()?;
        Ok(Some(op))
    }
    pub fn local_undo(&mut self, op: i64) -> Result<Vec<(String, String)>> {
        let tx = self.db.transaction()?;
        if tx.execute(
            "UPDATE local_actions SET undone=1 WHERE id=?1 AND NOT undone",
            [op],
        )? != 1
        {
            return Err(Error::Invalid("unknown or already undone action"));
        }
        let fields = tx
            .prepare("SELECT a,entry,field,before_value,after_value FROM local_fields WHERE op=?1")?
            .query_map([op], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, bool>(4)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut threads = std::collections::BTreeSet::new();
        for (a, e, f, before, after) in fields {
            let later:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM local_fields f JOIN local_actions l ON l.id=f.op WHERE f.a=?1 AND f.entry=?2 AND f.field=?3 AND f.op>?4 AND NOT l.undone)",params![a,e,f,op],|r|r.get(0))?;
            if later || value(&tx, &a, &e, &f)? != after {
                return Err(Error::Invalid("newer change prevents undo"));
            }
            let c = tx.query_row(
                "SELECT conversation FROM entries WHERE a=?1 AND id=?2",
                [&a, &e],
                |r| r.get(0),
            )?;
            assign(&tx, &a, &e, &f, before)?;
            threads.insert((a, c));
        }
        if self.indexed {
            Self::publish(&tx, false)?;
        }
        tx.commit()?;
        Ok(threads.into_iter().collect())
    }
}
fn value(tx: &Transaction<'_>, a: &str, e: &str, f: &str) -> Result<bool> {
    if let Some(b) = f.strip_prefix("box:") {
        Ok(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM memberships WHERE a=?1 AND entry=?2 AND box=?3)",
            [a, e, b],
            |r| r.get(0),
        )?)
    } else {
        let q = match f {
            "unread" => "SELECT unread FROM entries WHERE a=?1 AND id=?2",
            "starred" => "SELECT starred FROM entries WHERE a=?1 AND id=?2",
            _ => return Err(Error::Invalid("unknown field")),
        };
        Ok(tx.query_row(q, [a, e], |r| r.get(0))?)
    }
}
fn assign(tx: &Transaction<'_>, a: &str, e: &str, f: &str, v: bool) -> Result<()> {
    if let Some(b) = f.strip_prefix("box:") {
        if v {
            tx.execute(
                "INSERT OR IGNORE INTO memberships VALUES(?1,?2,?3)",
                [a, e, b],
            )?;
        } else {
            tx.execute(
                "DELETE FROM memberships WHERE a=?1 AND entry=?2 AND box=?3",
                [a, e, b],
            )?;
        }
    } else {
        let q = match f {
            "unread" => "UPDATE entries SET unread=?3 WHERE a=?1 AND id=?2",
            "starred" => "UPDATE entries SET starred=?3 WHERE a=?1 AND id=?2",
            _ => return Err(Error::Invalid("unknown field")),
        };
        tx.execute(q, params![a, e, v])?;
    }
    Ok(())
}
fn patch(tx: &Transaction<'_>, op: i64, a: &str, e: &str, f: &str, v: bool) -> Result<()> {
    let before = value(tx, a, e, f)?;
    if before != v {
        tx.execute(
            "INSERT INTO local_fields VALUES(?1,?2,?3,?4,?5,?6)",
            params![op, a, e, f, before, v],
        )?;
        assign(tx, a, e, f, v)?;
    }
    Ok(())
}
