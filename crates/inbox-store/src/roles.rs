//! Mailbox roles a person assigns where the server names none (IMAP without SPECIAL-USE):
//! which folder is Sent, Drafts, Archive, Trash or Junk. An assignment wins over the server's
//! own role and survives rediscovery; clearing it lets the server's role return.
use crate::{Error, Result, Store};
use rusqlite::{OptionalExtension, Transaction, params};

pub const ASSIGNABLE: [&str; 5] = ["sent", "drafts", "archive", "trash", "junk"];

pub(crate) fn apply(tx: &Transaction<'_>, a: &str) -> Result<()> {
    tx.execute("CREATE TABLE IF NOT EXISTS role_override(a TEXT,role TEXT,box TEXT NOT NULL,PRIMARY KEY(a,role)) WITHOUT ROWID", [])?;
    tx.execute(
        "UPDATE collections SET role='custom' WHERE a=?1 AND role IN (SELECT role FROM role_override WHERE a=?1) AND id NOT IN (SELECT box FROM role_override WHERE a=?1)",
        [a],
    )?;
    tx.execute(
        "UPDATE collections SET role=(SELECT o.role FROM role_override o WHERE o.a=collections.a AND o.box=collections.id) WHERE a=?1 AND role!='inbox' AND id IN (SELECT box FROM role_override WHERE a=?1)",
        [a],
    )?;
    Ok(())
}

/// The account's assignments, as (role, folder).
pub(crate) fn assigned(tx: &Transaction<'_>, a: &str) -> Result<Vec<(String, String)>> {
    if !tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='role_override')", [], |r| r.get::<_, bool>(0))? {
        return Ok(vec![]);
    }
    Ok(tx.prepare("SELECT role,box FROM role_override WHERE a=?1")?.query_map([a], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
}

/// The role a folder's name suggests, in common languages ("Sent Items", "Gelöschte Elemente").
pub fn suggest(name: &str) -> Option<&'static str> {
    let leaf = name.rsplit(['/', '.']).next().unwrap_or(name).trim().to_lowercase();
    let any = |v: &[&str]| v.contains(&leaf.as_str());
    if any(&["sent", "sent items", "sent messages", "sent mail", "gesendet", "gesendete elemente", "gesendete objekte", "envoyés", "éléments envoyés", "messages envoyés", "enviados", "elementos enviados", "inviati", "posta inviata", "verzonden", "verzonden items", "skickat", "sendt", "lähetetyt", "wysłane", "отправленные", "送信済み", "已发送", "보낸편지함"]) {
        Some("sent")
    } else if any(&["drafts", "draft", "entwürfe", "brouillons", "borradores", "bozze", "concepten", "utkast", "kladder", "luonnokset", "wersje robocze", "черновики", "下書き", "草稿", "임시보관함"]) {
        Some("drafts")
    } else if any(&["archive", "archives", "archiv", "archivio", "archivo", "archief", "arkiv", "arkisto", "archiwum", "архив", "アーカイブ", "归档", "보관함"]) {
        Some("archive")
    } else if any(&["trash", "deleted items", "deleted messages", "deleted", "bin", "papierkorb", "gelöschte elemente", "gelöschte objekte", "corbeille", "éléments supprimés", "papelera", "elementos eliminados", "cestino", "posta eliminata", "prullenbak", "verwijderde items", "papperskorgen", "papirkurv", "roskakori", "kosz", "корзина", "ゴミ箱", "已删除", "휴지통"]) {
        Some("trash")
    } else if any(&["junk", "spam", "junk e-mail", "junk email", "junk mail", "bulk mail", "courrier indésirable", "pourriel", "correo no deseado", "posta indesiderata", "ongewenste e-mail", "skräppost", "uønsket e-post", "roskaposti", "спам", "迷惑メール", "垃圾邮件", "스팸편지함"]) {
        Some("junk")
    } else {
        None
    }
}

impl Store {
    /// Assign `role` to one of an IMAP account's folders (None clears the assignment). One
    /// folder per role and one role per folder; the inbox keeps its role.
    pub fn set_mailbox_role(&mut self, a: &str, role: &str, mailbox: Option<&str>) -> Result<()> {
        if !ASSIGNABLE.contains(&role) {
            return Err(Error::Invalid("unknown role"));
        }
        let tx = self.db.transaction()?;
        let kind: String = tx.query_row("SELECT kind FROM accounts WHERE id=?1", [a], |r| r.get(0))?;
        if kind != "imap" {
            return Err(Error::Invalid("this provider names its own mailboxes"));
        }
        apply(&tx, a)?;
        if let Some(b) = mailbox {
            let current: Option<String> = tx
                .query_row("SELECT role FROM collections WHERE a=?1 AND id=?2", [a, b], |r| r.get(0))
                .optional()?;
            match current.as_deref() {
                None => return Err(Error::Invalid("no such mailbox")),
                Some("inbox") => return Err(Error::Invalid("the inbox keeps its role")),
                _ => {}
            }
            // The folder this role leaves, and the role this folder leaves, go back to plain.
            tx.execute("UPDATE collections SET role='custom' WHERE a=?1 AND id IN (SELECT box FROM role_override WHERE a=?1 AND role=?2)", params![a, role])?;
            tx.execute("UPDATE collections SET role='custom' WHERE a=?1 AND id=?2", params![a, b])?;
            tx.execute("DELETE FROM role_override WHERE a=?1 AND (role=?2 OR box=?3)", params![a, role, b])?;
            tx.execute("INSERT INTO role_override VALUES(?1,?2,?3)", params![a, role, b])?;
        } else {
            tx.execute("UPDATE collections SET role='custom' WHERE a=?1 AND id IN (SELECT box FROM role_override WHERE a=?1 AND role=?2)", params![a, role])?;
            tx.execute("DELETE FROM role_override WHERE a=?1 AND role=?2", params![a, role])?;
        }
        apply(&tx, a)?;
        Self::publish(&tx, true)?;
        tx.commit()?;
        Ok(())
    }
    /// Folders whose role a person assigned, as (account, folder).
    pub fn assigned_roles(&self) -> Result<Vec<(String, String)>> {
        if !self.db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='role_override')", [], |r| r.get::<_, bool>(0))? {
            return Ok(vec![]);
        }
        Ok(self
            .db
            .prepare("SELECT a,box FROM role_override")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }
}
