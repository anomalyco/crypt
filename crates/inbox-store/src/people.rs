//! Local autocomplete. Index distinct correspondents, not message bodies or FTS documents.
use crate::{Error, Result, Store};
use inbox_source as s;
use rusqlite::{OptionalExtension, Transaction, params, types::ValueRef};
use std::collections::{BTreeMap, BTreeSet};
pub use inbox_api::mail::PersonHit;
/// Lowercase with accents taken off: "Zoë Ünal" and "zoe unal", "Weber" and "wéb", a
/// decomposed "u" + U+0308 and a composed "ü" all fold alike (Latin letters; others stay).
pub fn fold(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars().flat_map(char::to_lowercase) {
        if ('\u{0300}'..='\u{036f}').contains(&c) {
            continue;
        }
        let base = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
            'æ' => "ae",
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
            'ď' | 'đ' | 'ð' => "d",
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
            'ĥ' | 'ħ' => "h",
            'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
            'ĵ' => "j",
            'ķ' => "k",
            'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
            'ñ' | 'ń' | 'ņ' | 'ň' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
            'œ' => "oe",
            'ŕ' | 'ŗ' | 'ř' => "r",
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
            'ß' => "ss",
            'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
            'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
            'ŵ' => "w",
            'ý' | 'ÿ' | 'ŷ' => "y",
            'ź' | 'ż' | 'ž' => "z",
            'þ' => "th",
            _ => {
                out.push(c);
                continue;
            }
        };
        out.push_str(base);
    }
    out
}
fn terms(name: &str, addr: &str) -> BTreeSet<String> {
    let n = name.to_lowercase();
    let a = addr.to_lowercase();
    let (fn_, fa) = (fold(name), fold(addr));
    n.split(|c: char| !c.is_alphanumeric())
        .chain(a.split(|c: char| !c.is_alphanumeric()))
        .chain(fn_.split(|c: char| !c.is_alphanumeric()))
        .chain(fa.split(|c: char| !c.is_alphanumeric()))
        .chain([n.as_str(), a.as_str(), fn_.as_str(), fa.as_str()])
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}
/// Local parts of shared or role mailboxes: kept only once the person has written to them.
fn role_box(addr: &str) -> bool {
    let local = addr.split('@').next().unwrap_or("").split('+').next().unwrap_or("").to_ascii_lowercase();
    matches!(local.as_str(), "support" | "info" | "team" | "hello" | "help" | "contact" | "sales" | "billing" | "admin" | "office" | "news" | "updates" | "marketing" | "service" | "feedback" | "careers" | "jobs" | "press" | "hi" | "mail" | "accounts" | "receipts" | "orders" | "store" | "shop")
}
fn human(addr: &str) -> bool {
    let Some((local, domain)) = addr.split_once('@') else {
        return false;
    };
    if local.is_empty()
        || domain.is_empty()
        || addr.len() > 254
        || addr.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return false;
    }
    let base = local
        .split('+')
        .next()
        .unwrap_or(local)
        .replace(['-', '_', '.'], "");
    !(base.starts_with("noreply")
        || base.starts_with("donotreply")
        || base.starts_with("bounces")
        || base.ends_with("listowner")
        || matches!(
            base.as_str(),
            "mailerdaemon"
                | "newsletter"
                | "newsletters"
                | "list"
                | "lists"
                | "notifications"
                | "announcements"
        )
        || domain.starts_with("lists."))
}
fn index(
    tx: &Transaction,
    a: &str,
    name: &str,
    addr: &str,
    date: i64,
    written: bool,
) -> Result<()> {
    let addr = addr.trim().to_lowercase();
    if !human(&addr) || own(tx, a, &addr)? {
        return Ok(());
    }
    // How often the person writes to them, by day, for "frequent in the last 90 days" (after
    // the correspondent row exists).
    let count = |tx: &Transaction| -> Result<()> {
        if written {
            tx.prepare("INSERT INTO correspondent_sent VALUES(?1,?2,?3,1) ON CONFLICT DO UPDATE SET n=n+1")?.execute(params![a, addr, date.div_euclid(86_400_000)])?;
        }
        Ok(())
    };
    let old = tx
        .prepare("SELECT name,last_ms,written FROM correspondent WHERE a=? AND address=?")?
        .query_row(params![a, addr], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, bool>(2)?,
            ))
        })
        .optional()?;
    let meaningful = !name.is_empty()
        && !name.eq_ignore_ascii_case(&addr)
        && name.len() <= 512
        && !name.chars().any(char::is_control);
    let n = match &old {
        Some((old_name, t, _)) if !meaningful || (*t > date && old_name != &addr) => {
            old_name.as_str()
        }
        _ if meaningful => name,
        _ => &addr,
    };
    if old
        .as_ref()
        .is_some_and(|(v, t, w)| v == n && *t >= date && (*w || !written))
    {
        return count(tx);
    }
    tx.prepare("INSERT INTO correspondent VALUES(?1,?2,?3,?4,?5) ON CONFLICT(a,address) DO UPDATE SET name=excluded.name,last_ms=max(last_ms,excluded.last_ms),written=max(written,excluded.written)")?.execute(params![a,addr,n,date,written])?;
    count(tx)?;
    if old.as_ref().is_none_or(|(v, _, _)| v != n) {
        tx.prepare("DELETE FROM correspondent_term WHERE a=? AND address=?")?
            .execute(params![a, addr])?;
        let mut ins = tx.prepare("INSERT INTO correspondent_term VALUES(?1,?2,?3)")?;
        for term in terms(n, &addr) {
            ins.execute(params![a, addr, term])?;
        }
    }
    Ok(())
}
/// The person's own address on this account (its address, sign-in or a send-as identity).
fn own(tx: &Transaction, a: &str, addr: &str) -> Result<bool> {
    if tx.query_row("SELECT EXISTS(SELECT 1 FROM accounts WHERE id=?1 AND endpoint=?2 COLLATE NOCASE)", params![a, addr], |r| r.get::<_, bool>(0))? {
        return Ok(true);
    }
    let imap: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='imap_accounts')", [], |r| r.get(0))?;
    if imap && tx.query_row("SELECT EXISTS(SELECT 1 FROM imap_accounts WHERE a=?1 AND username=?2 COLLATE NOCASE)", params![a, addr], |r| r.get::<_, bool>(0))? {
        return Ok(true);
    }
    let aliases: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='send_as')", [], |r| r.get(0))?;
    Ok(aliases && tx.query_row("SELECT EXISTS(SELECT 1 FROM send_as WHERE a=?1 AND address=?2 COLLATE NOCASE)", params![a, addr], |r| r.get(0))?)
}
fn hit(r: &rusqlite::Row) -> rusqlite::Result<PersonHit> {
    Ok(PersonHit {
        name: r.get(0)?,
        address: r.get(1)?,
        written_to: r.get(2)?,
        last_seen_ms: r.get(3)?,
        written_recently: r.get::<_, Option<i64>>(4).ok().flatten().unwrap_or(0) as u32,
    })
}
impl Store {
    pub(crate) fn init_people(&self) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS correspondent_sent(a TEXT,address TEXT,day INTEGER,n INTEGER NOT NULL,PRIMARY KEY(a,address,day),FOREIGN KEY(a,address) REFERENCES correspondent ON DELETE CASCADE) WITHOUT ROWID;
    CREATE TABLE IF NOT EXISTS people_version(v INTEGER NOT NULL);")?;
        let aliases = if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='send_as')",
            [],
            |r| r.get::<_, bool>(0),
        )? {
            " OR EXISTS(SELECT 1 FROM send_as s WHERE s.a=e.a AND s.address=e.endpoint COLLATE NOCASE)"
        } else {
            ""
        };
        // A message that went: the person's own address in From, an alias, or placed in Sent;
        // and not a draft, which wins over Sent.
        let wrote = format!("((coalesce(ac.endpoint=e.endpoint COLLATE NOCASE,0){aliases}) OR EXISTS(SELECT 1 FROM memberships m JOIN collections c ON(c.a,c.id)=(m.a,m.box) WHERE(m.a,m.entry)=(e.a,e.id) AND c.role='sent')) AND NOT EXISTS(SELECT 1 FROM memberships m JOIN collections c ON(c.a,c.id)=(m.a,m.box) WHERE(m.a,m.entry)=(e.a,e.id) AND c.role='drafts')");
        let existing = tx.prepare("SELECT 1 FROM sqlite_master WHERE name='correspondent'")?.exists([])?;
        let version = tx.query_row("SELECT coalesce(max(v),0) FROM people_version", [], |r| r.get::<_, i64>(0))?;
        if existing && version < 2 {
            // Keep the old index until its replacement commits, even on a failed rebuild.
            tx.execute_batch("DROP TABLE correspondent_term; DROP TABLE correspondent_sent; DROP TABLE correspondent;")?;
        }
        if existing && version >= 2 {
            // A draft is never a message that went. Clear a row a draft alone marked written, and
            // only when every writing it remembers is one of those drafts' days: a real send whose
            // message is gone on another day, or a Bcc'd one (kept with the message), keeps it. A
            // real send on a draft's own day whose message is gone cannot be told from the draft,
            // so it is cleared. Candidates are only the draft recipients.
            if version < 3 {
                let drafts = "SELECT DISTINCT e.a,lower(r.endpoint) FROM entries e JOIN recipients r ON (r.a,r.entry)=(e.a,e.id) JOIN memberships m ON (m.a,m.entry)=(e.a,e.id) JOIN collections c ON (c.a,c.id)=(m.a,m.box) WHERE r.endpoint IS NOT NULL AND c.role='drafts'";
                let days = "SELECT DISTINCT e.a,lower(r.endpoint),e.date_ms/86400000 - (e.date_ms % 86400000 < 0) FROM entries e JOIN recipients r ON (r.a,r.entry)=(e.a,e.id) JOIN memberships m ON (m.a,m.entry)=(e.a,e.id) JOIN collections c ON (c.a,c.id)=(m.a,m.box) WHERE r.endpoint IS NOT NULL AND c.role='drafts'";
                let went = format!("SELECT DISTINCT e.a,lower(r.endpoint) FROM entries e JOIN recipients r ON (r.a,r.entry)=(e.a,e.id) JOIN accounts ac ON ac.id=e.a WHERE r.endpoint IS NOT NULL AND {wrote}");
                tx.execute_batch("DROP TABLE IF EXISTS draft_recipient; DROP TABLE IF EXISTS draft_day; DROP TABLE IF EXISTS went_recipient;
    CREATE TEMP TABLE draft_recipient(a TEXT,address TEXT,PRIMARY KEY(a,address)) WITHOUT ROWID;
    CREATE TEMP TABLE draft_day(a TEXT,address TEXT,day INTEGER,PRIMARY KEY(a,address,day)) WITHOUT ROWID;
    CREATE TEMP TABLE went_recipient(a TEXT,address TEXT,PRIMARY KEY(a,address)) WITHOUT ROWID;")?;
                tx.execute(&format!("INSERT INTO draft_recipient {drafts}"), [])?;
                tx.execute(&format!("INSERT INTO draft_day {days}"), [])?;
                tx.execute(&format!("INSERT INTO went_recipient {went} AND (e.a,lower(r.endpoint)) IN (SELECT a,address FROM draft_recipient)"), [])?;
                // A Bcc is not in recipients. Both stored Sent copies and accepted drafts count.
                historical_blind(&tx, |a, _, copies| {
                    for copy in copies {
                        mark_went(&tx, a, copy)?;
                    }
                    Ok(())
                })?;
                tx.execute("DELETE FROM draft_recipient WHERE (a,address) IN (SELECT a,address FROM went_recipient)", [])?;
                tx.execute("DELETE FROM draft_recipient WHERE (a,address) NOT IN (SELECT a,address FROM correspondent_sent)", [])?;
                tx.execute("DELETE FROM draft_recipient WHERE EXISTS (SELECT 1 FROM correspondent_sent s WHERE s.a=draft_recipient.a AND s.address=draft_recipient.address AND NOT EXISTS (SELECT 1 FROM draft_day d WHERE d.a=s.a AND d.address=s.address AND d.day=s.day))", [])?;
                tx.execute("UPDATE correspondent SET written=0 WHERE (a,address) IN (SELECT a,address FROM draft_recipient)", [])?;
                tx.execute("DELETE FROM correspondent_sent WHERE (a,address) IN (SELECT a,address FROM draft_recipient)", [])?;
                tx.execute_batch("DROP TABLE draft_recipient; DROP TABLE draft_day; DROP TABLE went_recipient; DELETE FROM people_version; INSERT INTO people_version VALUES(3);")?;
            }
            tx.commit()?;
            return Ok(());
        }
        tx.execute_batch("CREATE TABLE correspondent(a TEXT REFERENCES accounts(id) ON DELETE CASCADE,address TEXT,name TEXT NOT NULL,last_ms INTEGER NOT NULL,written INTEGER NOT NULL,PRIMARY KEY(a,address)) WITHOUT ROWID;
    CREATE INDEX correspondent_rank ON correspondent(a,written DESC,last_ms DESC,address);
    CREATE TABLE correspondent_term(a TEXT,address TEXT,term TEXT,PRIMARY KEY(a,address,term),FOREIGN KEY(a,address) REFERENCES correspondent ON DELETE CASCADE) WITHOUT ROWID;
    CREATE INDEX correspondent_match ON correspondent_term(a,term,address);
    CREATE TABLE IF NOT EXISTS correspondent_sent(a TEXT,address TEXT,day INTEGER,n INTEGER NOT NULL,PRIMARY KEY(a,address,day),FOREIGN KEY(a,address) REFERENCES correspondent ON DELETE CASCADE) WITHOUT ROWID;
    DELETE FROM people_version; INSERT INTO people_version VALUES(3);")?;
        // Messages the person wrote, one count per recipient per day.
        let sent_sql=format!("SELECT e.a,lower(r.endpoint),r.name,e.date_ms FROM recipients r JOIN entries e ON(e.a,e.id)=(r.a,r.entry) JOIN accounts ac ON ac.id=e.a WHERE r.endpoint IS NOT NULL AND {wrote}");
        let sql=format!("WITH facts(a,addr,name,t,w) AS (SELECT a,endpoint,author,date_ms,0 FROM entries WHERE endpoint IS NOT NULL UNION ALL SELECT e.a,r.endpoint,r.name,e.date_ms,{wrote} FROM recipients r JOIN entries e ON(e.a,e.id)=(r.a,r.entry) JOIN accounts ac ON ac.id=e.a WHERE r.endpoint IS NOT NULL)
    SELECT a,lower(addr),coalesce(substr(max(CASE WHEN lower(name)!=lower(addr) THEN printf('%020d',t)||name END),21),addr),max(t),max(w) FROM facts GROUP BY a,lower(addr)");
        {
            let mut stmt = tx.prepare(&sql)?;
            let mut rows = stmt.query([])?;
            while let Some(r) = rows.next()? {
                index(
                    &tx,
                    &r.get::<_, String>(0)?,
                    &r.get::<_, String>(2)?,
                    &r.get::<_, String>(1)?,
                    r.get(3)?,
                    r.get(4)?,
                )?;
            }
        }
        // index() counted one per correspondent above; replace with one per message written.
        tx.execute("DELETE FROM correspondent_sent", [])?;
        {
            let mut stmt = tx.prepare(&sent_sql)?;
            let mut rows = stmt.query([])?;
            let mut add = tx.prepare("INSERT INTO correspondent_sent SELECT ?1,?2,?3,1 WHERE EXISTS(SELECT 1 FROM correspondent WHERE a=?1 AND address=?2) ON CONFLICT DO UPDATE SET n=n+1")?;
            while let Some(r) = rows.next()? {
                let t: i64 = r.get(3)?;
                add.execute(params![r.get::<_, String>(0)?, r.get::<_, String>(1)?, t.div_euclid(86_400_000)])?;
            }
        }
        historical_blind(&tx, |a, at, copies| blind(&tx, a, copies, at))?;
        tx.commit()?;
        Ok(())
    }
    /// The addresses this account writes to most, most first.
    pub fn most_written(&self, a: &str, n: usize) -> Result<Vec<String>> {
        Ok(self.db.prepare("SELECT lower(address) FROM correspondent WHERE a=?1 AND written>0 ORDER BY written DESC,last_ms DESC LIMIT ?2")?.query_map(params![a, n as i64], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn people(
        &self,
        account: Option<&str>,
        query: &str,
        limit: usize,
    ) -> Result<Vec<PersonHit>> {
        if query.len() > 512 {
            return Err(Error::Invalid("recipient query too long"));
        }
        let q = query.trim().to_lowercase();
        let limit = limit.clamp(1, 32);
        let accounts = if let Some(a) = account {
            vec![a.to_owned()]
        } else {
            self.db.prepare("SELECT id FROM accounts WHERE kind!='synthetic' OR NOT EXISTS(SELECT 1 FROM accounts WHERE kind!='synthetic')")?.query_map([],|r|r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        let fq = fold(&q);
        let today = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64).div_euclid(86_400_000);
        let mut all = BTreeMap::new();
        for a in accounts {
            let freq = "(SELECT coalesce(sum(n),0) FROM correspondent_sent s WHERE (s.a,s.address)=(p.a,p.address) AND s.day>=?9)";
            let mut v=self.db.prepare(&format!("SELECT p.name,p.address,p.written,p.last_ms,{freq} FROM correspondent p WHERE p.a=?1 ORDER BY p.written DESC,p.last_ms DESC,p.address LIMIT ?2"))?.query_map(params![a,if q.is_empty(){limit*4}else{64},0,0,0,0,0,0,today-90],hit)?.collect::<rusqlite::Result<Vec<_>>>()?;
            if !q.is_empty() {
                let more = v.len() == 64;
                v.retain(|p| terms(&p.name, &p.address).iter().any(|t| t.starts_with(&q) || t.starts_with(&fq)));
                if more && v.len() < limit * 2 {
                    v=self.db.prepare(&format!("SELECT DISTINCT p.name,p.address,p.written,p.last_ms,{freq} FROM correspondent_term t INDEXED BY correspondent_match CROSS JOIN correspondent p ON (p.a,p.address)=(t.a,t.address) WHERE t.a=?1 AND (t.term>=?2 AND t.term<?3 OR t.term>=?4 AND t.term<?5) ORDER BY p.written DESC,p.last_ms DESC,p.address LIMIT ?6"))?.query_map(params![a,q,format!("{q}\u{10ffff}"),fq,format!("{fq}\u{10ffff}"),limit*4,0,0,today-90],hit)?.collect::<rusqlite::Result<_>>()?;
                }
            }
            // Someone only ever heard from, through a list or a bulk sender or a role mailbox:
            // left out until the person writes to them.
            // Evidence: List-Id, List-Unsubscribe, Precedence or Feedback-ID on their mail, or Gmail
            // filing it under Promotions. (Updates, Social and Forums hold people's own mail too:
            // round 6 offers those who wrote in, below the people written to.)
            v.retain(|p| p.written_to || !(role_box(&p.address) || self.db.query_row("SELECT EXISTS(SELECT 1 FROM entries e JOIN mail_signals s ON (s.a,s.entry)=(e.a,e.id) WHERE e.a=?1 AND e.endpoint=?2 COLLATE NOCASE AND s.bits&46) OR EXISTS(SELECT 1 FROM entries e JOIN memberships m ON (m.a,m.entry)=(e.a,e.id) WHERE e.a=?1 AND e.endpoint=?2 COLLATE NOCASE AND m.box=?1||':g:l:CATEGORY_PROMOTIONS')", params![a, p.address], |r| r.get::<_, bool>(0)).unwrap_or(false)));
            for p in v.into_iter().take(limit) {
                let best = all.entry(p.address.clone()).or_insert_with(|| p.clone());
                if (p.written_to, p.written_recently, p.last_seen_ms) > (best.written_to, best.written_recently, best.last_seen_ms) {
                    *best = p
                }
            }
        }
        let mut hits = all.into_values().collect::<Vec<_>>();
        hits.sort_by(|a, b| {
            b.written_to
                .cmp(&a.written_to)
                .then(b.written_recently.cmp(&a.written_recently))
                .then(b.last_seen_ms.cmp(&a.last_seen_ms))
                .then(a.address.cmp(&b.address))
        });
        hits.truncate(limit);
        Ok(hits)
    }
}
pub(super) fn observe(tx: &Transaction, a: &str, m: &s::Entry) -> Result<()> {
    let sender = m.author.endpoint.as_deref().unwrap_or("");
    index(tx, a, &m.author.name, sender, m.date_ms, false)?;
    // Sent placement also recognizes mail sent under an alias before identity discovery.
    let (own, google): (Option<String>, bool) = tx.query_row(
        "SELECT endpoint,kind='google' FROM accounts WHERE id=?",
        [a],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut written = own
        .as_deref()
        .is_some_and(|v| v.eq_ignore_ascii_case(sender));
    if google && !written {
        written = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM send_as WHERE a=? AND address=? COLLATE NOCASE)",
            params![a, sender],
            |r| r.get(0),
        )?;
    }
    if !written {
        written=tx.prepare("SELECT EXISTS(SELECT 1 FROM memberships m JOIN collections c ON(c.a,c.id)=(m.a,m.box) WHERE m.a=? AND m.entry=? AND c.role='sent')")?.query_row(params![a,m.key],|r|r.get(0))?;
    }
    // A draft is never a message that went, even if it also carries Sent: drafts win.
    if written {
        written = !tx.prepare("SELECT EXISTS(SELECT 1 FROM memberships m JOIN collections c ON(c.a,c.id)=(m.a,m.box) WHERE m.a=? AND m.entry=? AND c.role='drafts')")?.query_row(params![a,m.key],|r|r.get(0))?;
    }
    for p in m.to.iter().chain(&m.cc) {
        if let Some(addr) = &p.endpoint {
            index(tx, a, &p.name, addr, m.date_ms, written)?
        }
    }
    Ok(())
}
/// The recipients of a message that just became one the person sent (a draft sent elsewhere, its
/// labels changed): marked written to, as observe would have.
pub(super) fn sent(tx: &Transaction, a: &str, m: &str, at: i64) -> Result<()> {
    let mut rows = tx.prepare("SELECT name,endpoint FROM recipients WHERE a=?1 AND entry=?2 AND endpoint IS NOT NULL")?;
    for r in rows.query_map(params![a, m], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (name, addr) = r?;
        index(tx, a, &name, &addr, at, true)?;
    }
    sent_blind(tx, a, m)
}

// Only an actual Sent copy supplies blind recipients. A draft takes precedence even if
// the provider has already added Sent. A local submission was counted at acceptance.
const SENT_BLIND: &str = "SELECT h.a,e.date_ms,h.bcc FROM compose_headers h JOIN entries e ON (e.a,e.id)=(h.a,h.entry)
    WHERE h.bcc IS NOT NULL AND h.bcc!='[]'
      AND EXISTS(SELECT 1 FROM memberships m JOIN collections c ON (c.a,c.id)=(m.a,m.box) WHERE (m.a,m.entry)=(h.a,h.entry) AND c.role='sent')
      AND NOT EXISTS(SELECT 1 FROM memberships m JOIN collections c ON (c.a,c.id)=(m.a,m.box) WHERE (m.a,m.entry)=(h.a,h.entry) AND c.role='drafts')";
const NOT_ACCEPTED: &str = " AND NOT EXISTS(SELECT 1 FROM submission s WHERE s.mid=h.mid AND s.a=h.a AND s.state='accepted')";

pub(super) fn sent_blind(tx: &Transaction, a: &str, entry: &str) -> Result<()> {
    let sql = format!("{SENT_BLIND} AND h.a=?1 AND h.entry=?2{NOT_ACCEPTED}
        AND NOT EXISTS(SELECT 1 FROM submission WHERE a=?1 AND state='accepted' AND (remote_entry=?2 OR local_entry=?2))");
    let mut st = tx.prepare_cached(&sql)?;
    let mut rows = st.query([a, entry])?;
    if let Some(row) = rows.next()?
        && let Some(raw) = text(row.get_ref(2)?)
        && let Ok(v) = serde_json::from_str(&raw)
    {
        blind(tx, a, &json_strings(&v), row.get(1)?)?;
    }
    Ok(())
}

/// Older profiles may lack either source. A damaged draft or a non-string in its Bcc
/// must not prevent opening the mailbox or hide the other recipients.
fn historical_blind(tx: &Transaction, mut visit: impl FnMut(&str, i64, &[String]) -> Result<()>) -> Result<()> {
    let submissions = tx.prepare("SELECT 1 FROM sqlite_master WHERE name='submission'")?.exists([])?;
    let stored = tx.prepare("SELECT 1 FROM pragma_table_info('compose_headers') WHERE name='bcc'")?.exists([])?;
    // A provider may replace Message-ID. Read its bindings once for the whole rebuild.
    let copies = if submissions {
        // Only suppress a stored copy if the accepted record can supply its Bcc.
        format!("WITH recorded AS MATERIALIZED (
            SELECT a,mid,remote_entry,local_entry FROM submission WHERE state='accepted'
            AND CASE WHEN typeof(draft)='text' AND json_valid(draft) THEN json_array_length(draft,'$.fields.bcc')>0 ELSE 0 END
        ) {SENT_BLIND} AND (h.a,h.mid) NOT IN (SELECT a,mid FROM recorded)
          AND (h.a,h.entry) NOT IN (
            SELECT a,remote_entry FROM recorded WHERE remote_entry IS NOT NULL
            UNION ALL SELECT a,local_entry FROM recorded WHERE local_entry IS NOT NULL)")
    } else {
        SENT_BLIND.to_owned()
    };
    for (present, sql, field) in [(stored, copies.as_str(), ""), (submissions, "SELECT a,due,draft FROM submission WHERE state='accepted'", "/fields/bcc")] {
        if !present {
            continue;
        }
        let mut st = tx.prepare(sql)?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let (Some(a), ValueRef::Integer(at), Some(raw)) = (text(r.get_ref(0)?), r.get_ref(1)?, text(r.get_ref(2)?)) else { continue };
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
                && let Some(bcc) = v.pointer(field)
            {
                visit(&a, at, &json_strings(bcc))?;
            }
        }
    }
    Ok(())
}
/// The text of a SQLite value, when it is text: free data may be a blob or a number.
fn text(v: ValueRef<'_>) -> Option<String> {
    match v {
        ValueRef::Text(b) => std::str::from_utf8(b).ok().map(str::to_owned),
        _ => None,
    }
}
/// The strings of a JSON value that is an array; any element that isn't a string is skipped.
fn json_strings(v: &serde_json::Value) -> Vec<String> {
    v.as_array().map(|xs| xs.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}
/// A Bcc kept with a message that went: if the address is a draft candidate, it did not only
/// come from a draft, so keep its row.
fn mark_went(tx: &Transaction, a: &str, value: &str) -> Result<()> {
    let Some((_, addr)) = inbox_mail::actor(value) else { return Ok(()) };
    let addr = addr.trim().to_lowercase();
    if !addr.is_empty() && tx.prepare("SELECT 1 FROM draft_recipient WHERE a=?1 AND address=?2")?.exists(params![a, addr])? {
        tx.execute("INSERT OR IGNORE INTO went_recipient VALUES(?1,?2)", params![a, addr])?;
    }
    Ok(())
}
pub(super) fn blind(tx: &Transaction, a: &str, recipients: &[String], at: i64) -> Result<()> {
    for r in recipients {
        if let Some((n, addr)) = inbox_mail::actor(r) {
            index(tx, a, &n, &addr, at, true)?
        }
    }
    Ok(())
}
