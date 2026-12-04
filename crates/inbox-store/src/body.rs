use crate::{Error, Result, Store};
use inbox_source::Part;
use rusqlite::{OptionalExtension, Transaction, params};
pub use inbox_api::mail::{HtmlBody, InlineImage};
pub type CachedPart = (String, Vec<u8>, Option<String>);
impl Store {
    pub(crate) fn init_body(&self) -> Result<()> {
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS part_cut(a TEXT,entry TEXT,part TEXT,PRIMARY KEY(a,entry,part),FOREIGN KEY(a,entry,part) REFERENCES parts(a,entry,id) ON UPDATE CASCADE ON DELETE CASCADE) WITHOUT ROWID;")?;
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS part_size_estimate(a TEXT,entry TEXT,part TEXT,PRIMARY KEY(a,entry,part),FOREIGN KEY(a,entry,part) REFERENCES parts(a,entry,id) ON UPDATE CASCADE ON DELETE CASCADE) WITHOUT ROWID;")?;
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS mime_descriptor(a TEXT,entry TEXT,part TEXT,charset TEXT,cid TEXT,PRIMARY KEY(a,entry,part),FOREIGN KEY(a,entry,part) REFERENCES parts(a,entry,id) ON UPDATE CASCADE ON DELETE CASCADE) WITHOUT ROWID;")?;
        Ok(())
    }
    pub fn legacy_html(&self, a: &str, m: &str) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM parts p WHERE a=?1 AND entry=?2 AND mime='text/html' AND filename IS NULL AND original IS NOT NULL AND NOT EXISTS(SELECT 1 FROM mime_descriptor d WHERE(d.a,d.entry,d.part)=(p.a,p.entry,p.id)))",params![a,m],|r|r.get(0))?)
    }
    pub fn inline_candidates(&self, a: &str, m: &str) -> Result<Vec<(String, String, u64)>> {
        Ok(self.db.prepare("SELECT p.id,d.cid,p.size FROM mime_descriptor d JOIN parts p ON(p.a,p.entry,p.id)=(d.a,d.entry,d.part) WHERE d.a=?1 AND d.entry=?2 AND d.cid IS NOT NULL ORDER BY p.id LIMIT 512")?.query_map(params![a,m],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn html_bundle(
        &self,
        a: &str,
        thread: &str,
        m: &str,
        images: bool,
    ) -> Result<Option<HtmlBody>> {
        let row=self.db.query_row("SELECT p.original,p.id,d.charset,d.part IS NULL FROM parts p JOIN entries e ON(e.a,e.id)=(p.a,p.entry) LEFT JOIN mime_descriptor d ON(d.a,d.entry,d.part)=(p.a,p.entry,p.id) WHERE p.a=?1 AND e.conversation=?2 AND p.entry=?3 AND p.filename IS NULL AND p.mime='text/html' AND p.original IS NOT NULL ORDER BY p.id LIMIT 1",params![a,thread,m],|r|Ok((r.get::<_,Vec<u8>>(0)?,r.get::<_,String>(1)?,r.get::<_,Option<String>>(2)?,r.get::<_,bool>(3)?))).optional()?;
        let Some((raw, key, charset, legacy_metadata)) = row else {
            return Ok(None);
        };
        if raw.len() > 8 * 1024 * 1024 {
            return Err(Error::Invalid("HTML exceeds reader limit"));
        }
        let label = charset.as_deref().or_else(|| key.split(':').nth(3));
        let html = if key.starts_with("gpart:") {
            inbox_mail::html_body::gmail_decode(&raw, label)
        } else {
            inbox_mail::html_body::decode(&raw, label)
        };
        if html.len() > 8 * 1024 * 1024 {
            return Err(Error::Invalid("decoded HTML exceeds reader limit"));
        }
        let mut inline_images = vec![];
        if images {
            let mut size = html.len();
            let mut stmt=self.db.prepare_cached("SELECT d.cid,p.mime,p.original FROM mime_descriptor d JOIN parts p ON(d.a,d.entry,d.part)=(p.a,p.entry,p.id) WHERE d.a=?1 AND d.entry=?2 AND d.cid IS NOT NULL AND p.original IS NOT NULL LIMIT 32")?;
            let mut rows = stmt.query(params![a, m])?;
            let mut refs: Option<std::collections::BTreeSet<String>> = None;
            while let Some(r) = rows.next()? {
                let id: String = r.get(0)?;
                let refs = refs.get_or_insert_with(|| inbox_mail::html_body::references(&html));
                if !refs.contains(&id) {
                    continue;
                }
                let bytes = r
                    .get_ref(2)?
                    .as_blob()
                    .map_err(|_| Error::Invalid("invalid image"))?;
                if bytes.len() > 8 * 1024 * 1024 || bytes.len() + size > 16 * 1024 * 1024 {
                    continue;
                }
                size += bytes.len();
                inline_images.push(InlineImage {
                    content_id: id,
                    mime: r.get(1)?,
                    bytes: bytes.to_vec(),
                });
            }
        }
        Ok(Some(HtmlBody {
            html,
            inline_images,
            legacy_metadata,
        }))
    }
    /// A successful bounded hydrate can still contain a clipped text part or omit a referenced
    /// inline part. Such a delivery must take the notification timeout, not the ready path.
    pub fn arrival_body_complete(&self, a: &str, thread: &str, m: &str) -> Result<bool> {
        let incomplete: bool = self.db.prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM part_cut WHERE a=?1 AND entry=?2)
                 OR EXISTS(SELECT 1 FROM entry_problem WHERE a=?1 AND entry=?2)
                 OR EXISTS(SELECT 1 FROM parts WHERE a=?1 AND entry=?2 AND downloadable AND filename IS NULL AND original IS NULL)"
        )?.query_row([a, m], |r| r.get(0))?;
        if incomplete {
            return Ok(false);
        }
        let mut stmt = self.db.prepare_cached(
            "SELECT d.cid FROM mime_descriptor d JOIN parts p ON (p.a,p.entry,p.id)=(d.a,d.entry,d.part)
             WHERE d.a=?1 AND d.entry=?2 AND d.cid IS NOT NULL AND p.original IS NULL"
        )?;
        let missing = stmt.query_map([a, m], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        if missing.is_empty() {
            return Ok(true);
        }
        let Some(body) = self.html_bundle(a, thread, m, false)? else { return Ok(true) };
        let references = inbox_mail::html_body::references(&body.html);
        Ok(!missing.iter().any(|cid| references.contains(cid)))
    }
    pub fn cache_message_parts(
        &mut self,
        a: &str,
        m: &str,
        metadata: Option<Vec<Part>>,
        parts: Vec<CachedPart>,
    ) -> Result<bool> {
        let tx = self.db.transaction()?;
        if let Some(meta) = metadata {
            tx.execute("DELETE FROM parts WHERE a=?1 AND entry=?2", params![a, m])?;
            for p in meta {
                tx.execute(
                    "INSERT INTO parts VALUES(?1,?2,?3,?4,?5,?6,?7,NULL,NULL)",
                    params![
                        a,
                        m,
                        p.key,
                        p.media_type,
                        p.filename,
                        p.bytes,
                        p.downloadable
                    ],
                )?;
                descriptor(&tx, a, m, &p)?;
            }
        }
        let used: usize = parts
            .iter()
            .map(|(_, b, t)| b.len() + t.as_ref().map_or(0, String::len))
            .sum();
        let cached:usize=tx.query_row("SELECT bytes FROM body_cache_bytes WHERE singleton=1",[],|r|r.get(0))?;
        if used > 16 * 1024 * 1024 || cached.saturating_add(used) > 512 * 1024 * 1024 {
            return Ok(false);
        }
        for (p, b, t) in parts {
            if b.len() > 8 * 1024 * 1024 {
                return Err(Error::Invalid("body too large"));
            }
            let n=tx.execute("UPDATE parts SET original=?4,readable=?5 WHERE a=?1 AND entry=?2 AND id=?3 AND (size=?6 OR EXISTS(SELECT 1 FROM imap_accounts WHERE a=?1)) AND ((?5 IS NOT NULL AND downloadable AND filename IS NULL) OR (?5 IS NULL AND EXISTS(SELECT 1 FROM mime_descriptor d WHERE d.a=?1 AND d.entry=?2 AND d.part=?3 AND cid IS NOT NULL)))",params![a,m,p,b,t,b.len()])?;
            if n != 1 {
                return Err(Error::Invalid("body binding changed"));
            }
            if let Some(t) = t {
                let preview = t.split_whitespace().take(48).collect::<Vec<_>>().join(" ");
                tx.execute(
                    "UPDATE entries SET preview=?3 WHERE a=?1 AND id=?2 AND preview=''",
                    params![a, m, preview.chars().take(220).collect::<String>()],
                )?;
            }
        }
        // schema.org facts, once a message (its HTML is fixed once here).
        if !tx.query_row("SELECT EXISTS(SELECT 1 FROM markup_scan WHERE a=?1 AND entry=?2)", params![a, m], |r| r.get::<_, bool>(0))? {
            crate::markup::scan(&tx, a, m)?;
        }
        if self.indexed {
            Self::publish(&tx, true)?
        }
        tx.commit()?;
        Ok(true)
    }
}
pub(super) fn descriptor(tx: &Transaction, a: &str, m: &str, p: &Part) -> Result<()> {
    if p.charset.is_some() || p.cid.is_some() || p.media_type == "text/html" {
        tx.execute(
            "INSERT OR REPLACE INTO mime_descriptor VALUES(?1,?2,?3,?4,?5)",
            params![a, m, p.key, p.charset, p.cid],
        )?;
    }
    Ok(())
}
