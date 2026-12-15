//! Gmail labels made, renamed and deleted from the app, kept so each can be undone: the journal
//! (label_undo, precious) holds a label's names and, for a delete, the messages that had it.
use crate::{Error, Result, Store};
use rusqlite::{OptionalExtension, params};

/// One undoable label change: kind "create" | "rename" | "delete", the label, its name before
/// and after, and for a delete the messages that had it.
#[derive(Clone, Debug)]
pub struct LabelChange {
    pub id: i64,
    pub group: i64,
    pub account: String,
    pub kind: String,
    pub label: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub members: Vec<String>,
}
impl Store {
    pub fn init_labels(&self) -> Result<()> {
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS label_undo(id INTEGER PRIMARY KEY,grp INTEGER NOT NULL,a TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,kind TEXT NOT NULL,label TEXT NOT NULL,before TEXT,after TEXT,members TEXT NOT NULL DEFAULT '[]',at_ms INTEGER NOT NULL,undone INTEGER NOT NULL DEFAULT 0)")?;
        Ok(())
    }
    /// A label's name, if it is one of this account's own (custom) labels.
    pub fn label_name(&self, a: &str, label: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT name FROM collections WHERE a=?1 AND id=?2 AND role='custom'", [a, label], |r| r.get(0)).optional()?)
    }
    /// The labels nested under a name ("A" -> "A/x", "A/x/y"), with their names.
    pub fn nested_labels(&self, a: &str, name: &str) -> Result<Vec<(String, String)>> {
        Ok(self.db.prepare("SELECT id,name FROM collections WHERE a=?1 AND role='custom' AND substr(name,1,length(?2)+1)=?2||'/' ORDER BY name")?.query_map([a, name], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    }
    /// What deleting a label does: (conversations with it, messages with it, conversations it
    /// leaves in no mailbox but All Mail).
    pub fn label_impact(&self, a: &str, label: &str) -> Result<(usize, usize, usize)> {
        // The label's messages as the person sees them: the server's, with label changes still
        // to send applied (the newest per message): queued adds count, queued removes don't.
        const MEMBERS: &str = "WITH p AS (SELECT j.entry,wp.desired,j.j FROM write_group g JOIN write_job j ON j.op=g.id JOIN write_patch wp ON wp.j=j.j WHERE g.a=?1 AND wp.field='box:'||?2 AND j.state NOT IN ('applied','satisfied','conflict','rejected','gone','canceled')), \
            last AS (SELECT entry,desired FROM p WHERE j=(SELECT max(j) FROM p q WHERE q.entry=p.entry)), \
            m(entry) AS (SELECT entry FROM memberships WHERE a=?1 AND box=?2 AND entry NOT IN (SELECT entry FROM last WHERE desired=0) UNION SELECT entry FROM last WHERE desired=1) ";
        let (c, m): (i64, i64) = self.db.query_row(&format!("{MEMBERS}SELECT count(DISTINCT e.conversation),count(*) FROM m JOIN entries e ON (e.a,e.id)=(?1,m.entry)"), [a, label], |r| Ok((r.get(0)?, r.get(1)?)))?;
        // Places that count as a mailbox: the Inbox and the person's own labels (not read,
        // starred, important or Gmail's categories, which aren't places).
        let alone: i64 = self.db.query_row(&format!("{MEMBERS}SELECT count(*) FROM (SELECT DISTINCT e.conversation c FROM m JOIN entries e ON (e.a,e.id)=(?1,m.entry)) t WHERE NOT EXISTS(SELECT 1 FROM entries e2 JOIN memberships m2 ON (m2.a,m2.entry)=(e2.a,e2.id) JOIN collections b ON (b.a,b.id)=(m2.a,m2.box) WHERE e2.a=?1 AND e2.conversation=t.c AND m2.box!=?2 AND (b.role IN ('inbox','sent','drafts','trash','junk') OR b.role='custom'))"), [a, label], |r| r.get(0))?;
        Ok((c as usize, m as usize, alone as usize))
    }
    #[allow(clippy::too_many_arguments, reason = "one row's columns, written as given")]
    fn journal(&self, grp: Option<i64>, a: &str, kind: &str, label: &str, before: Option<&str>, after: Option<&str>, members: &[String], now: i64) -> Result<i64> {
        self.db.execute("INSERT INTO label_undo(grp,a,kind,label,before,after,members,at_ms) VALUES(coalesce(?1,0),?2,?3,?4,?5,?6,?7,?8)", params![grp, a, kind, label, before, after, serde_json::to_string(members).map_err(|_| Error::Invalid("members"))?, now])?;
        let id = self.db.last_insert_rowid();
        if grp.is_none() {
            self.db.execute("UPDATE label_undo SET grp=id WHERE id=?1", [id])?;
        }
        Ok(id)
    }
    /// A label the provider made: listed now (the next sync confirms it).
    pub fn label_created(&mut self, a: &str, label: &str, name: &str, grp: Option<i64>, now: i64) -> Result<i64> {
        self.db.execute("INSERT INTO collections VALUES(?1,?2,?3,'custom') ON CONFLICT(a,id) DO UPDATE SET name=excluded.name", [a, label, name])?;
        self.db.execute("DELETE FROM retired_google_label WHERE a=?1 AND id=?2", [a, label])?;
        let id = self.journal(grp, a, "create", label, None, Some(name), &[], now)?;
        self.bump()?;
        Ok(id)
    }
    pub fn label_renamed(&mut self, a: &str, label: &str, before: &str, after: &str, grp: Option<i64>, now: i64) -> Result<i64> {
        self.db.execute("UPDATE collections SET name=?3 WHERE a=?1 AND id=?2", [a, label, after])?;
        let id = self.journal(grp, a, "rename", label, Some(before), Some(after), &[], now)?;
        self.bump()?;
        Ok(id)
    }
    /// A label the provider deleted: its memberships go, the messages that had it are kept in
    /// the journal for undo.
    pub fn label_deleted(&mut self, a: &str, label: &str, name: &str, now: i64) -> Result<i64> {
        let members: Vec<String> = self.db.prepare("SELECT entry FROM memberships WHERE a=?1 AND box=?2 ORDER BY entry")?.query_map([a, label], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let tx = self.db.transaction()?;
        tx.execute("INSERT OR IGNORE INTO projection_dirty SELECT e.a,e.conversation FROM memberships m JOIN entries e ON (e.a,e.id)=(m.a,m.entry) WHERE m.a=?1 AND m.box=?2", [a, label])?;
        tx.execute("DELETE FROM memberships WHERE a=?1 AND box=?2", [a, label])?;
        tx.execute("INSERT OR IGNORE INTO retired_google_label VALUES(?1,?2)", [a, label])?;
        Self::publish(&tx, true)?;
        tx.commit()?;
        self.journal(None, a, "delete", label, Some(name), None, &members, now)
    }
    fn bump(&mut self) -> Result<()> {
        let tx = self.db.transaction()?;
        Self::publish(&tx, true)?;
        tx.commit()?;
        Ok(())
    }
    /// The changes made together (a rename with its nested labels), not yet undone.
    pub fn label_group(&self, grp: i64) -> Result<Vec<LabelChange>> {
        let v: Vec<LabelChange> = self.db.prepare("SELECT id,grp,a,kind,label,before,after,members FROM label_undo WHERE grp=?1 AND undone=0 ORDER BY id DESC")?.query_map([grp], |r| {
            Ok(LabelChange { id: r.get(0)?, group: r.get(1)?, account: r.get(2)?, kind: r.get(3)?, label: r.get(4)?, before: r.get(5)?, after: r.get(6)?, members: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default() })
        })?.collect::<rusqlite::Result<_>>()?;
        if v.is_empty() {
            return Err(Error::Invalid("no such label change"));
        }
        Ok(v)
    }
    pub fn label_undone(&self, grp: i64) -> Result<()> {
        self.db.execute("UPDATE label_undo SET undone=1 WHERE grp=?1", [grp])?;
        Ok(())
    }
}
