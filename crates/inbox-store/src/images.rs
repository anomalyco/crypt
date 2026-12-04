//! Senders whose remote images always show: an address ("ann@x.com") or a whole domain
//! ("@x.com"), when it was added and from which account. Settings lists and removes them; the
//! reader asks per message (Header.images_allowed).
use crate::{Error, Result, Store};
use rusqlite::{OptionalExtension, params};
pub use inbox_api::mail::ImageSender;

/// "Ann <ANN@x.com>" or "ann@x.com" -> "ann@x.com"; "@X.com" or "x.com" -> "@x.com".
pub fn normalize(v: &str) -> Option<String> {
    let v = v.trim();
    let v = v.rsplit_once('<').map_or(v, |(_, r)| r.trim_end_matches('>')).trim().to_lowercase();
    if v.is_empty() || v.len() > 320 || v.contains(char::is_whitespace) {
        return None;
    }
    match v.split_once('@') {
        Some(("", d)) if d.contains('.') => Some(format!("@{d}")),
        Some((l, d)) if !l.is_empty() && d.contains('.') => Some(v),
        None if v.contains('.') => Some(format!("@{v}")),
        _ => None,
    }
}
/// A recent HTML message eligible for background remote-image prefetching.
#[derive(Clone, Debug)]
pub struct PrefetchCandidate {
    pub account: String,
    pub conversation: String,
    pub entry: String,
    pub date_ms: i64,
    pub author: String,
    pub endpoint: Option<String>,
    pub preview: String,
}

impl Store {
    pub(crate) fn init_image_senders(&self) -> Result<()> {
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS image_sender(sender TEXT PRIMARY KEY,account TEXT,added_ms INTEGER NOT NULL) WITHOUT ROWID;")?;
        Ok(())
    }
    /// Recent inbox HTML messages whose bodies are already stored locally, excluding Spam, Trash,
    /// Drafts, and messages locally moved to Spam/Trash. Ordered unread-first, newest-first so
    /// newly arrived mail in visible splits warms first.
    pub fn image_prefetch_candidates(&self, cutoff_ms: i64, limit: usize) -> Result<Vec<PrefetchCandidate>> {
        self.prefetch_candidates("e.date_ms>=?1", params![cutoff_ms, limit as i64])
    }

    /// The same eligibility rules, by indexed message key instead of the background scan's
    /// recency window. A burst of newer messages must not displace the one that just arrived.
    pub fn arrival_image_candidate(&self, a: &str, entry: &str) -> Result<Vec<PrefetchCandidate>> {
        self.prefetch_candidates("e.a=?1 AND e.id=?3", params![a, 1, entry])
    }

    fn prefetch_candidates(&self, selector: &str, args: impl rusqlite::Params) -> Result<Vec<PrefetchCandidate>> {
        let sql = format!("SELECT e.a,e.conversation,e.id,e.date_ms,e.author,e.endpoint,e.preview
                 FROM entries e
                 WHERE {selector}
                   AND EXISTS(SELECT 1 FROM parts p WHERE p.a=e.a AND p.entry=e.id AND p.mime='text/html' AND p.filename IS NULL AND p.original IS NOT NULL)
                   AND EXISTS(SELECT 1 FROM memberships m JOIN collections b ON (b.a,b.id)=(m.a,m.box) WHERE (m.a,m.entry)=(e.a,e.id) AND b.role='inbox')
                   AND NOT EXISTS(SELECT 1 FROM memberships m JOIN collections b ON (b.a,b.id)=(m.a,m.box) WHERE (m.a,m.entry)=(e.a,e.id) AND b.role IN ('junk','trash','drafts'))
                   AND NOT EXISTS(SELECT 1 FROM collections b WHERE b.a=e.a AND b.role IN ('junk','trash') AND (SELECT p.desired FROM write_job j JOIN write_group g ON g.id=j.op JOIN write_patch p ON p.j=j.j WHERE j.entry=e.id AND g.a=e.a AND p.field='box:'||b.id AND j.state IN ('queued','handed','sending','uncertain','waiting','accepted') ORDER BY j.j DESC LIMIT 1))
                 ORDER BY e.unread DESC,e.date_ms DESC,e.id DESC
                 LIMIT ?2");
        Ok(self.db.prepare_cached(&sql)?
            .query_map(args, |r| {
                Ok(PrefetchCandidate {
                    account: r.get(0)?,
                    conversation: r.get(1)?,
                    entry: r.get(2)?,
                    date_ms: r.get(3)?,
                    author: r.get(4)?,
                    endpoint: r.get(5)?,
                    preview: r.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn image_senders(&self) -> Result<Vec<ImageSender>> {
        Ok(self
            .db
            .prepare("SELECT sender,account,added_ms FROM image_sender ORDER BY added_ms DESC,sender")?
            .query_map([], |r| Ok(ImageSender { sender: r.get(0)?, account: r.get(1)?, added_ms: r.get(2)? }))?
            .collect::<rusqlite::Result<_>>()?)
    }
    /// Add (or put back, with its old time, to undo a removal).
    pub fn allow_images(&self, sender: &str, account: Option<&str>, added_ms: i64) -> Result<ImageSender> {
        let s = normalize(sender).ok_or(Error::Invalid("not an address or domain"))?;
        self.db.execute(
            "INSERT INTO image_sender VALUES(?1,?2,?3) ON CONFLICT(sender) DO UPDATE SET account=excluded.account,added_ms=excluded.added_ms",
            params![s, account, added_ms],
        )?;
        Ok(ImageSender { sender: s, account: account.map(str::to_owned), added_ms })
    }
    /// Remove; answers what was removed so it can be put back.
    pub fn forbid_images(&self, sender: &str) -> Result<Option<ImageSender>> {
        let s = normalize(sender).ok_or(Error::Invalid("not an address or domain"))?;
        let old = self
            .db
            .query_row("SELECT sender,account,added_ms FROM image_sender WHERE sender=?1", [&s], |r| Ok(ImageSender { sender: r.get(0)?, account: r.get(1)?, added_ms: r.get(2)? }))
            .optional()?;
        self.db.execute("DELETE FROM image_sender WHERE sender=?1", [&s])?;
        Ok(old)
    }
    /// Whether a sender's address (or its domain) is on the list.
    pub fn images_allowed(&self, address: Option<&str>) -> Result<bool> {
        let Some(a) = address.and_then(normalize).filter(|v| !v.starts_with('@')) else { return Ok(false) };
        let domain = format!("@{}", a.rsplit_once('@').map_or("", |(_, d)| d));
        Ok(self.db.prepare_cached("SELECT EXISTS(SELECT 1 FROM image_sender WHERE sender IN (?1,?2))")?.query_row([&a, &domain], |r| r.get(0))?)
    }
}
