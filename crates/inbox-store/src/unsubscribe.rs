//! List-Unsubscribe facts (RFC 2369) and RFC 8058 one-click, parsed from the stored header.
use crate::{Result, Store};
use rusqlite::OptionalExtension;
pub use inbox_api::mail::{Unsubscribe, UnsubscribeMail};

/// The list an unsubscribe is for, the same across its messages: the mailto address, else the
/// https target's host.
pub fn list_key(u: &Unsubscribe) -> String {
    if let Some(m) = u.mailto.first() {
        return m.to.to_ascii_lowercase();
    }
    u.https.first().and_then(|h| h.split("://").nth(1)).and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or("").to_ascii_lowercase()
}
fn pct(v: &str) -> String {
    let b = v.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(x) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(x);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// Parse "<https://…>, <mailto:a@b?subject=…>" (angle brackets as RFC 2369 asks; bare URLs too).
pub fn parse(header: &str, post: bool) -> Option<Unsubscribe> {
    let mut u = Unsubscribe { https: vec![], mailto: vec![], one_click: false , done_ms: None, done_how: None };
    for raw in header.split(',') {
        let t = raw.trim().trim_start_matches('<').trim_end_matches('>').trim();
        if t.len() > 2048 || t.chars().any(char::is_whitespace) {
            continue;
        }
        let lower = t.to_ascii_lowercase();
        if lower.starts_with("https://") || lower.starts_with("http://127.0.0.1") || lower.starts_with("http://localhost") {
            u.https.push(t.to_string());
        } else if let Some(rest) = t.get(7..).filter(|_| lower.starts_with("mailto:")) {
            let (to, query) = rest.split_once('?').unwrap_or((rest, ""));
            let mut m = UnsubscribeMail { to: pct(to), subject: String::new(), body: String::new() };
            for pair in query.split('&') {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                match k.to_ascii_lowercase().as_str() {
                    "subject" => m.subject = pct(v),
                    "body" => m.body = pct(v),
                    _ => {}
                }
            }
            if m.to.contains('@') {
                u.mailto.push(m);
            }
        }
    }
    u.one_click = post && !u.https.is_empty();
    (!u.https.is_empty() || !u.mailto.is_empty()).then_some(u)
}
impl Store {
    pub fn unsubscribe(&self, a: &str, entry: &str) -> Result<Option<Unsubscribe>> {
        let row: Option<(Option<String>, bool)> = self
            .db
            .prepare_cached("SELECT unsub,unsub_post FROM compose_headers WHERE a=?1 AND entry=?2")?
            .query_row([a, entry], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some(mut u) = row.and_then(|(h, p)| h.and_then(|h| parse(&h, p))) else { return Ok(None) };
        let kept: bool = self.db.prepare_cached("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='unsubscribed')")?.query_row([], |r| r.get(0))?;
        if kept && let Some((sender, list)) = self.unsubscribe_target(a, entry, &u)?
            && let Some((at, how)) = self.db.prepare_cached("SELECT at_ms,how FROM unsubscribed WHERE a=?1 AND sender=?2 AND list=?3")?.query_row([a, &sender, &list], |r| Ok((r.get(0)?, r.get(1)?))).optional()? {
                u.done_ms = Some(at);
                u.done_how = Some(how);
            }
        Ok(Some(u))
    }
    pub fn init_unsubscribed(&self) -> Result<()> {
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS unsubscribed(a TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,sender TEXT NOT NULL,list TEXT NOT NULL,at_ms INTEGER NOT NULL,how TEXT NOT NULL,PRIMARY KEY(a,sender,list)) WITHOUT ROWID")?;
        Ok(())
    }
    /// A held message isn't a completed unsubscribe. Don't offer a second
    /// request while the first is waiting for a definite outcome.
    pub fn unsubscribe_pending(&self, a: &str, sender: &str, list: &str) -> Result<bool> {
        if !self.db.prepare_cached("SELECT 1 FROM pragma_table_info('submission') WHERE name='unsubscribe_sender'")?.exists([])? {
            return Ok(false);
        }
        Ok(self.db.prepare_cached("SELECT 1 FROM submission WHERE a=?1 AND unsubscribe_sender=?2
            AND unsubscribe_list=?3 AND state IN ('held','submitting','uncertain','unconfirmed')")?
            .exists([a, sender, list])?)
    }
    pub fn unsubscribe_target(&self, a: &str, entry: &str, u: &Unsubscribe) -> Result<Option<(String, String)>> {
        let sender = self.db.prepare_cached("SELECT lower(trim(endpoint)) FROM entries WHERE a=?1 AND id=?2")?
            .query_row([a, entry], |r| r.get::<_, Option<String>>(0)).optional()?.flatten();
        Ok(sender.map(|s| (s, list_key(u))))
    }
    /// A finished unsubscribe, remembered for the sender and list across relaunches.
    pub fn unsubscribed(&self, a: &str, entry: &str, how: &str, now: i64) -> Result<()> {
        let Some(u) = self.unsubscribe(a, entry)? else { return Ok(()) };
        let Some((sender, list)) = self.unsubscribe_target(a, entry, &u)? else { return Ok(()) };
        self.db.execute("INSERT OR REPLACE INTO unsubscribed VALUES(?1,?2,?3,?4,?5)", rusqlite::params![a, sender, list, now, how])?;
        Ok(())
    }
}
