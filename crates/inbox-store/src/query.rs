use crate::{Error, Result, Store};
use rusqlite::params;

#[derive(Debug, PartialEq, Eq)]
pub struct Row {
    pub account: String,
    pub id: String,
    pub last_ms: i64,
    pub title: String,
}
fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    Ok(Row {
        account: r.get(0)?,
        id: r.get(1)?,
        last_ms: r.get(2)?,
        title: r.get(3)?,
    })
}
pub struct BodyView {
    pub part: String,
    pub mime: String,
    pub filename: Option<String>,
    pub bytes: u64,
    pub original: Option<Vec<u8>>,
    pub readable: Option<String>,
}
pub struct ReaderEntry {
    pub id: String,
    pub date_ms: i64,
    pub author: String,
    pub preview: String,
    pub parts: Vec<BodyView>,
}

impl Store {
    pub fn stats(&self) -> Result<(usize, usize)> {
        Ok(self.db.query_row(
            "WITH visible AS (SELECT id FROM accounts WHERE kind!='synthetic' OR NOT EXISTS(SELECT 1 FROM accounts WHERE kind!='synthetic')) SELECT (SELECT count(*) FROM visible),(SELECT count(*) FROM conversations WHERE a IN visible)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }
    /// Scope is a local collection ID; keyset order is stable across process restarts.
    pub fn list(&self, scope: &str, after: Option<&Row>, limit: usize) -> Result<Vec<Row>> {
        let indexed: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE kind!='synthetic') AND EXISTS(SELECT 1 FROM sqlite_master WHERE name='scope_slot')",
            [],
            |r| r.get(0),
        )?;
        let sc = self.list_scope(scope, inbox_api::LocalClock::now().now_ms)?;
        let mut q = if indexed {
            let fits = crate::projection::scope_predicate(scope, "x", 1);
            self.db.prepare(&format!("SELECT c.a,c.id,c.last_ms,c.title FROM scope_slot x JOIN conversations c ON (c.a,c.id)=(x.a,x.id) WHERE {fits} AND x.date>=?6 AND c.last_ms>=?6 AND c.a IN(SELECT id FROM accounts WHERE kind!='synthetic') AND (?2 IS NULL OR c.last_ms<?2 OR (c.last_ms=?2 AND (c.a,c.id)>(?3,?4))) ORDER BY c.last_ms DESC,c.a,c.id LIMIT ?5"))?
        } else {
            self.db.prepare("SELECT DISTINCT c.a,c.id,c.last_ms,c.title FROM collections b
            JOIN entries e ON e.a=b.a JOIN conversations c ON (c.a,c.id)=(e.a,e.conversation)
            WHERE b.id=?1 AND c.last_ms>=?6 AND (c.a IN (SELECT id FROM accounts WHERE kind!='synthetic') OR NOT EXISTS(SELECT 1 FROM accounts WHERE kind!='synthetic')) AND (
              (b.role='all' AND (SELECT filing FROM accounts WHERE id=b.a)='labels' AND NOT EXISTS(SELECT 1 FROM effective m JOIN collections t ON (t.a,t.id)=(m.a,m.box)
                WHERE (m.a,m.entry)=(e.a,e.id) AND t.role='trash'))
              OR EXISTS(SELECT 1 FROM effective m WHERE (m.a,m.entry,m.box)=(e.a,e.id,b.id)))
            AND (?2 IS NULL OR c.last_ms<?2 OR (c.last_ms=?2 AND (c.a,c.id)>(?3,?4)))
            ORDER BY c.last_ms DESC,c.a,c.id LIMIT ?5")?
        };
        Ok(q.query_map(
            params![
                scope,
                after.map(|r| r.last_ms),
                after.map(|r| &r.account),
                after.map(|r| &r.id),
                limit.min(100),
                sc.since
            ],
            row,
        )?
        .collect::<rusqlite::Result<_>>()?)
    }
    pub fn search(&self, text: &str, limit: usize) -> Result<Vec<Row>> {
        if text.len() > 1024 {
            return Err(Error::Invalid("search query too long"));
        }
        let terms: Vec<_> = text
            .split_whitespace()
            .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
            .collect();
        if terms.is_empty() {
            return Err(Error::Invalid("empty search query"));
        }
        // The mail search (search.rs), outside spam and trash, newest matches first.
        let _ = terms;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let p = crate::search::parse(&format!("{text} "), now, 0);
        let page = self.search_page(&p, "@live", 0, limit.min(100), now)?;
        let mut out = vec![];
        for h in page.hits {
            out.push(self.db.query_row("SELECT a,id,last_ms,title FROM conversations WHERE a=?1 AND id=?2", [&h.account, &h.conversation], row)?);
        }
        Ok(out)
    }
    /// Header-ordered reader page. Unfetched originals remain None, not empty or derived bytes.
    pub fn reader(
        &self,
        account: &str,
        conversation: &str,
        after: Option<(i64, &str)>,
        limit: usize,
    ) -> Result<Vec<ReaderEntry>> {
        let mut q = self.db.prepare(
            "SELECT id,date_ms,author,preview FROM entries WHERE a=?1 AND conversation=?2
            AND (?3 IS NULL OR (date_ms,id)>(?3,?4)) ORDER BY date_ms,id LIMIT ?5",
        )?;
        let mut page = q
            .query_map(
                params![
                    account,
                    conversation,
                    after.map(|x| x.0),
                    after.map(|x| x.1),
                    limit.min(32)
                ],
                |r| {
                    Ok(ReaderEntry {
                        id: r.get(0)?,
                        date_ms: r.get(1)?,
                        author: r.get(2)?,
                        preview: r.get(3)?,
                        parts: vec![],
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut parts=self.db.prepare("SELECT id,mime,filename,size,original,readable FROM parts WHERE a=?1 AND entry=?2 ORDER BY id LIMIT 512")?;
        for e in &mut page {
            e.parts = parts
                .query_map([account, &e.id], |r| {
                    Ok(BodyView {
                        part: r.get(0)?,
                        mime: r.get(1)?,
                        filename: r.get(2)?,
                        bytes: r.get(3)?,
                        original: r.get(4)?,
                        readable: r.get(5)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
        }
        Ok(page)
    }
}
