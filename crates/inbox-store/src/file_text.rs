//! Local, per-part search. The index follows the downloaded attachment cache:
//! opening a profile queues existing files, but a search never downloads one.
//! Like mail_fts, file_fts keeps positions for phrases, not a copy of the text.

use crate::search::{Parsed, index_text};
use crate::{Result, Store};
use rusqlite::{OptionalExtension, params, types::Value};
use std::io::{Cursor, Read};
use std::path::Path;

/// One job at a time, decoded off the database writer. A new download gets a
/// new row id, even for the same part, so a late result cannot resurrect it.
pub struct Document {
    id: i64,
    file: String,
    size: u64,
    name: String,
    mime: String,
    events: Option<Vec<inbox_mail::invite::Invitation>>,
}

impl Store {
    pub(crate) fn init_file_search(&self) -> Result<()> {
        let backfill = !self.has_table("file_doc")?;
        let tx = self.db.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS file_fts USING fts5(sender,recipients,subject,body,
                 content='',contentless_delete=1,tokenize='unicode61 remove_diacritics 2',prefix='2 3');
             CREATE TABLE IF NOT EXISTS file_doc(
                 id INTEGER PRIMARY KEY AUTOINCREMENT,a TEXT NOT NULL,entry TEXT NOT NULL,part TEXT NOT NULL,
                 ready INTEGER NOT NULL DEFAULT 0,UNIQUE(a,entry,part),
                 FOREIGN KEY(a,entry,part) REFERENCES attachment_cache(a,entry,part) ON DELETE CASCADE);
             CREATE INDEX IF NOT EXISTS file_status ON file_doc(ready,id);
             CREATE TRIGGER IF NOT EXISTS file_doc_d AFTER DELETE ON file_doc
                 BEGIN DELETE FROM file_fts WHERE rowid=old.id; END;
             CREATE TRIGGER IF NOT EXISTS file_cache_i AFTER INSERT ON attachment_cache BEGIN
                 INSERT INTO file_doc(a,entry,part) VALUES(new.a,new.entry,new.part);
             END;
             CREATE TRIGGER IF NOT EXISTS file_cache_u AFTER UPDATE OF file,bytes ON attachment_cache BEGIN
                 DELETE FROM file_doc WHERE (a,entry,part)=(old.a,old.entry,old.part);
                 INSERT INTO file_doc(a,entry,part) VALUES(new.a,new.entry,new.part);
             END;",
        )?;
        if backfill {
            tx.execute("INSERT INTO file_doc(a,entry,part) SELECT a,entry,part FROM attachment_cache", [])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn next_document(&self) -> Result<Option<Document>> {
        Ok(self.db.prepare_cached(
            "SELECT d.id,c.file,c.bytes,coalesce(p.filename,''),coalesce(c.detected,p.mime,'')
             FROM file_doc d JOIN attachment_cache c USING(a,entry,part)
             LEFT JOIN parts p ON (p.a,p.entry,p.id)=(d.a,d.entry,d.part)
             WHERE d.ready=0 ORDER BY d.id DESC LIMIT 1",
        )?.query_row([], |r| Ok(Document {
            id: r.get(0)?, file: r.get(1)?, size: r.get::<_,i64>(2)?.max(0) as u64,
            name: r.get(3)?, mime: r.get(4)?, events: None,
        })).optional()?)
    }

    pub fn finish_document(&self, doc: Document, text: Option<String>) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        if tx.execute("UPDATE file_doc SET ready=?2 WHERE id=?1 AND ready=0", params![doc.id, if text.is_some() { 1 } else { 2 }])? == 0 {
            return Ok(());
        }
        if let Some(events) = doc.events {
            let (a, entry, part): (String, String, String) = tx.query_row(
                "SELECT a,entry,part FROM file_doc WHERE id=?1", [doc.id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
            self.write_events(&a, &entry, &part, &events)?;
        }
        if let Some(text) = text {
            // Keep the enclosing headers searchable with the same MATCH expression
            // as mail, so e.g. `from:hana "ship date"` works for a spreadsheet too.
            let subject = if self.has_table("compose_headers")? {
                "coalesce((SELECT subject FROM compose_headers WHERE (a,entry)=(e.a,e.id)),c.title)"
            } else { "c.title" };
            let meta = tx.query_row(&format!(
                "SELECT e.author||' '||coalesce(e.endpoint,''),
                    (SELECT group_concat(r.name||' '||coalesce(r.endpoint,''),' ') FROM recipients r WHERE (r.a,r.entry)=(e.a,e.id)),
                    {subject}
                 FROM file_doc d JOIN entries e ON (e.a,e.id)=(d.a,d.entry)
                 JOIN conversations c ON (c.a,c.id)=(e.a,e.conversation) WHERE d.id=?1"),
                [doc.id], |r| Ok((r.get::<_,String>(0)?,r.get::<_,Option<String>>(1)?,r.get::<_,String>(2)?)))?;
            tx.execute("INSERT INTO file_fts(rowid,sender,recipients,subject,body) VALUES(?1,?2,?3,?4,?5)",
                params![doc.id, index_text(&meta.0), index_text(&meta.1.unwrap_or_default()), index_text(&meta.2), text])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn indexed_files(&self) -> Result<bool> {
        Ok(self.has_table("file_doc")? && self.db.prepare_cached("SELECT 1 FROM file_doc WHERE ready=1 LIMIT 1")?.exists([])?)
    }

    /// The common input to conversation, message and Files queries. Existing
    /// scope, date, recipient and other predicates still run on the owning entry.
    /// A match in the mail lists all its files; a file-only hit lists just that part.
    pub(super) fn text_rows(&self, p: &Parsed, args: &mut Vec<Value>, expr: &str, rank: bool, parts: bool) -> Result<String> {
        args.push(Value::Text(expr.to_owned()));
        let bind = args.len();
        let score = if rank { "bm25(mail_fts,40.0,8.0,30.0,1.0)" } else { "0.0" };
        let mail = format!("SELECT rowid id,{score} r,NULL part FROM mail_fts WHERE mail_fts MATCH ?{bind}");
        let inside = !p.filters.inside.is_empty();
        if (!inside && p.terms.is_empty()) || !self.indexed_files()? {
            return Ok(if inside { format!("SELECT NULL id,0.0 r,NULL part WHERE ?{bind} IS NULL") } else { mail });
        }
        let score = if rank { "bm25(file_fts,40.0,8.0,30.0,1.0)" } else { "0.0" };
        // A sibling file on the message cannot satisfy filename: on a
        // content-only hit. An ordinary mail hit still uses entry_filters.
        let names = if p.filters.filename.is_empty() {
            String::new()
        } else {
            args.push(Value::Text(crate::submission::json(&p.filters.filename)?));
            let name = crate::attach::filename_sql("f", true);
            format!(" AND EXISTS(SELECT 1 FROM json_each(?{}) WHERE inbox_contains_folded({name},value))", args.len())
        };
        let files = format!("SELECT e.row_id id,{score} r,d.part FROM file_fts
            CROSS JOIN file_doc d ON d.id=file_fts.rowid
            CROSS JOIN entries e ON (e.a,e.id)=(d.a,d.entry)
            CROSS JOIN parts f ON (f.a,f.entry,f.id)=(d.a,d.entry,d.part)
            WHERE file_fts MATCH ?{bind} AND f.filename IS NOT NULL{names}");
        if inside { return Ok(files) }
        // Mail queries group by conversation (or test membership). The Files
        // browser needs exactly one row per part even if the email also matched.
        let skip = if parts { format!(" AND e.row_id NOT IN (SELECT rowid FROM mail_fts WHERE mail_fts MATCH ?{bind})") } else { String::new() };
        Ok(format!("{mail} UNION ALL {files}{skip}"))
    }

    pub fn matching_filename(&self, account: &str, conversation: &str, expr: &str, names: &[String]) -> Result<Option<String>> {
        let names = (!names.is_empty()).then(|| crate::submission::json(&names)).transpose()?;
        let name = crate::attach::filename_sql("p", true);
        Ok(self.db.prepare_cached(&format!(
            "SELECT {name} FROM entries e CROSS JOIN file_doc d ON (d.a,d.entry)=(e.a,e.id)
             CROSS JOIN parts p ON (p.a,p.entry,p.id)=(d.a,d.entry,d.part)
             WHERE e.a=?1 AND e.conversation=?2 AND p.filename IS NOT NULL AND d.ready=1
               AND (?4 IS NULL OR EXISTS(SELECT 1 FROM json_each(?4) WHERE inbox_contains_folded({name},value)))
               AND EXISTS(SELECT 1 FROM file_fts WHERE rowid=d.id AND file_fts MATCH ?3)
             ORDER BY e.date_ms DESC,d.part LIMIT 1",
        ))?.query_row(params![account,conversation,expr,names], |r| r.get(0)).optional()?)
    }
}

// Limits apply to actual bytes read, not just the archive's declared sizes.
// A small input with a very large expansion cannot take over the indexer.
pub(crate) const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_XML: usize = 4 * 1024 * 1024;
const MAX_TEXT: usize = 128 * 1024;

impl Document {
    pub fn extract(&mut self, dir: &Path) -> Option<String> {
        if self.name.is_empty() || self.size == 0 || self.size > MAX_FILE
            || Path::new(&self.file).file_name()?.to_str()? != self.file
        {
            return None;
        }
        let ext = self.name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase();
        let office = matches!(ext.as_str(), "docx" | "pptx" | "xlsx" | "odt" | "ods" | "odp");
        let mime = self.mime.split(';').next()?.trim().to_ascii_lowercase();
        let calendar = matches!(mime.as_str(), "text/calendar" | "application/ics") || ext == "ics";
        let pdf = mime == "application/pdf" || ext == "pdf";
        if !office && !calendar && !pdf && !matches!(ext.as_str(), "txt" | "md" | "markdown" | "csv" | "tsv" | "json" | "log" | "vcf" | "yaml" | "yml")
            && !matches!(mime.as_str(), "text/plain" | "text/markdown" | "text/csv" | "text/tab-separated-values" | "application/json" | "text/vcard")
        {
            return None;
        }
        let path = dir.join("attachments").join(&self.file);
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if !meta.is_file() || meta.len() != self.size { return None }
        let mut bytes = Vec::new();
        std::fs::File::open(path).ok()?.take(self.size + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 != self.size { return None }
        if calendar && bytes.len() <= 1 << 20 {
            self.events = inbox_mail::invite::parse(&bytes).ok();
        }
        let mut text = if pdf || bytes.starts_with(b"%PDF-") {
            // A malformed document must neither stop the mail worker nor
            // fall through to a raw text index of PDF metadata and objects.
            if !bytes.starts_with(b"%PDF-") { return None; }
            std::panic::catch_unwind(|| pdf_text(bytes)).ok()??
        } else if office {
            office_text(&bytes, &ext)?
        } else if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
            if !bytes.len().is_multiple_of(2) { return None }
            let read = if bytes[0] == 0xff { u16::from_le_bytes } else { u16::from_be_bytes };
            let words = bytes[2..].chunks_exact(2).map(|p| read([p[0], p[1]]));
            char::decode_utf16(words).collect::<std::result::Result<String, _>>().ok()?
        } else {
            String::from_utf8(bytes).ok()?
        };
        if text.chars().any(|c| c.is_control() && !c.is_whitespace()) { return None }
        text.truncate(text.floor_char_boundary(MAX_TEXT));
        text.chars().any(char::is_alphanumeric).then(|| index_text(&text))
    }
}

/// Walk page text in reading order. A PDF can describe far more work than
/// its size on disk suggests. Bound both individual streams and the whole
/// document, and stop laying out pages as soon as the index prefix is full.
fn pdf_text(bytes: Vec<u8>) -> Option<String> {
    use pdf_toolkit_core::{Document, Limits, PdfSource, pages::PageWalk};
    use pdf_toolkit_text::{font::FontCache, interp::page_text_cached, layout};

    let limits = Limits {
        max_file_bytes: MAX_FILE,
        max_objects: 50_000,
        max_prev_chain: 16,
        max_tokens_per_object: 100_000,
        max_object_bytes: MAX_FILE,
        max_decoded_bytes: 4 << 20,
        max_total_decoded_bytes: 16 << 20,
        max_total_decode_work_bytes: 32 << 20,
        max_pages: 256,
        max_objstm_members: 4096,
        max_objstm_cache_bytes: 4 << 20,
        max_content_ops: 50_000,
        max_kdf_memory_bytes: 0,
        ..Limits::default()
    };
    let doc = Document::open(PdfSource::new(bytes).ok()?, limits).ok()?;
    if doc.encrypted() { return None; }
    let mut resolver = doc.resolver();
    let pages = PageWalk::new(&mut resolver).ok()?.collect::<std::result::Result<Vec<_>, _>>().ok()?;
    let mut fonts = FontCache::new(4 << 20);
    let mut output = String::new();
    let mut remaining = 500_000_u64;
    for page in pages {
        let text = page_text_cached(&mut resolver, &page, &mut fonts).ok()?;
        remaining = remaining.checked_sub(text.ops)?;
        if text.glyphs.len() > 32_768 { return None; }
        if text.glyphs.is_empty() { continue; }
        if !output.is_empty() { output.push('\n'); }
        let plain = layout(&text).plain_text();
        let n = plain.floor_char_boundary(MAX_TEXT - output.len());
        output.push_str(&plain[..n]);
        if n < plain.len() || output.len() == MAX_TEXT { break; }
    }
    Some(output)
}

/// Read only visible text runs, without extracting archive paths, following
/// relationships, evaluating formulas or interpreting embedded objects.
fn office_text(bytes: &[u8], ext: &str) -> Option<String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    if zip.len() > 2048 { return None }
    let names: Vec<_> = zip.file_names().filter_map(|s| s.ok()).filter(|name| match ext {
        "docx" => name == "word/document.xml",
        "xlsx" => name == "xl/sharedStrings.xml" || name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml"),
        "pptx" => name.starts_with("ppt/slides/slide") && name.ends_with(".xml"),
        _ => name == "content.xml",
    }).map(|n| n.into_owned()).collect();
    let mut text = String::new();
    let mut left = MAX_XML;
    for name in names {
        let file = zip.by_name(&name).ok()?;
        let mut xml = String::new();
        file.take(left as u64 + 1).read_to_string(&mut xml).ok()?;
        left = left.checked_sub(xml.len())?;
        let doc = roxmltree::Document::parse_with_options(&xml, roxmltree::ParsingOptions {
            nodes_limit: 100_000, ..Default::default()
        }).ok()?;
        for n in doc.descendants() {
            if n.is_element() && matches!(n.tag_name().name(), "p" | "si" | "c" | "tab" | "br" | "line-break") {
                text.push(' ');
            } else if n.is_text() {
                let parent = n.parent_element()?;
                let visible = match ext {
                    "docx" | "pptx" | "xlsx" => parent.tag_name().name() == "t",
                    _ => matches!(parent.tag_name().name(), "p" | "h" | "span" | "a"),
                };
                if visible { text.push_str(n.text()?) }
            }
            if text.len() >= MAX_TEXT { return Some(text) }
        }
    }
    Some(text)
}
