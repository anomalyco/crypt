//! What the next start of this build would do to a profile, read without writing anything
//! (round 10: `inboxctl first-launch-plan`). The profile's database is opened read-only with no
//! owner lock, as `schema` does; no credential is read. The shape this build gives a profile is
//! read from a fresh one made in a temporary folder and removed.
use super::*;

#[derive(Debug, Default)]
pub struct Plan {
    /// (version, oldest reader) as the profile records them; None: no profile there.
    pub schema: Option<(i32, Option<i32>)>,
    /// A test profile: its secrets are private files, never the keychain.
    pub fixture: bool,
    pub tables_added: Vec<String>,
    /// (table, column) this build adds to a table the profile has.
    pub columns_added: Vec<(String, String)>,
    /// Tables this build drops (all derived).
    pub tables_dropped: Vec<String>,
    pub google: Vec<PlanGoogle>,
    pub clients: Vec<PlanClient>,
    /// IMAP accounts: (name, the keychain account of its password).
    pub imap: Vec<(String, String)>,
    /// Keychain accounts of sign-ins that never finished (removed at the app's start).
    pub pending: Vec<String>,
    /// What last opened the profile for writing (its `last-opened` line), if a build of round
    /// 10 or later did.
    pub last_opened: Option<String>,
}
/// The profile's record of the build that opens it (round 10): one line, replaced at each start.
pub const LAST_OPENED: &str = "last-opened";
/// The credential handles a profile's tables name (accounts' sign-ins, IMAP and SMTP passwords,
/// named clients, a previous client's kept sign-in) and its unfinished sign-ins' handles, read
/// without opening the profile for writing (round 11: a schema-7 profile is not migrated by
/// asking). Tables a profile doesn't have yet are skipped.
pub fn credential_handles(dir: &Path) -> Result<(Vec<String>, Vec<String>)> {
    let db = open_quiet(&dir.join("inbox.sqlite"))?;
    let mut named = vec![];
    for (t, c) in [("google_accounts", "credential"), ("imap_accounts", "credential"), ("smtp_settings", "credential"), ("google_clients", "credential"), ("google_revoke_offer", "credential")] {
        if has(&db, t) && has_col(&db, t, c) {
            named.extend(db.prepare(&format!("SELECT {c} FROM {t} WHERE {c} IS NOT NULL"))?.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?);
        }
    }
    let unfinished = if has(&db, "pending_credential") { db.prepare("SELECT handle FROM pending_credential")?.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()? } else { vec![] };
    Ok((named, unfinished))
}
/// Round 12: a profile's own id, read quietly (None: a profile from before round 12, not yet
/// opened by it).
pub fn profile_id(dir: &Path) -> Result<Option<String>> {
    let db = open_quiet(&dir.join("inbox.sqlite"))?;
    if !has(&db, "profile") || !has_col(&db, "profile", "id") {
        return Ok(None);
    }
    Ok(db.query_row("SELECT id FROM profile", [], |r| r.get::<_, Option<String>>(0)).ok().flatten())
}
/// Whether a profile is a test profile (its secrets are private files, never the keychain).
pub fn is_test_profile(dir: &Path) -> Result<bool> {
    let db = open_quiet(&dir.join("inbox.sqlite"))?;
    Ok(has(&db, "profile") && db.query_row("SELECT fixture FROM profile", [], |r| r.get::<_, i64>(0)).unwrap_or(0) != 0)
}
/// The folder a profile was last started from (round 11: `path=` in last-opened), if recorded.
pub fn recorded_path(dir: &Path) -> Option<std::path::PathBuf> {
    let t = std::fs::read_to_string(dir.join(LAST_OPENED)).ok()?;
    t.split_whitespace().find_map(|w| w.strip_prefix("path=")).map(|p| std::path::PathBuf::from(p.replace("%20", " ").replace("%25", "%")))
}
/// A copy of a profile (round 11): one recorded as last started from another folder. A test
/// profile is never treated as one. None: the profile itself (or nothing recorded yet).
pub fn copy_of(dir: &Path) -> Option<std::path::PathBuf> {
    let here = std::fs::canonicalize(dir).ok()?;
    let was = recorded_path(dir)?;
    if was == here {
        return None;
    }
    let db = open_quiet(&dir.join("inbox.sqlite")).ok()?;
    let fixture = db.query_row("SELECT fixture FROM profile", [], |r| r.get::<_, i64>(0)).unwrap_or(0) != 0;
    (!fixture).then_some(was)
}
/// Written by the engine's start: `by` says which build (version, debug or release, from an app
/// bundle or not, the binary's name). Best effort: the caller logs a failure.
pub fn note_opened(dir: &Path, by: &str) -> std::io::Result<()> {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let tmp = dir.join(format!("{LAST_OPENED}.tmp"));
    // Round 11: the folder it was started from (spaces and % escaped), so a copy knows it is one.
    let here = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_owned()).to_string_lossy().replace('%', "%25").replace(' ', "%20");
    std::fs::write(&tmp, format!("{by} schema={SCHEMA} at_ms={at} path={here}\n"))?;
    #[cfg(windows)]
    return inbox_platform::atomic_replace(&tmp, &dir.join(LAST_OPENED));
    #[cfg(not(windows))]
    std::fs::rename(tmp, dir.join(LAST_OPENED))
}
#[derive(Debug, Default)]
pub struct PlanGoogle {
    pub id: String,
    pub name: String,
    /// A configuration file's path, or 'client:<id>'.
    pub config: String,
    /// The keychain account of its sign-in (refresh token).
    pub credential: String,
    pub base: Option<String>,
    pub needs_auth: bool,
    /// (state, reason, tries) of a round-10 adoption already under way.
    pub adoption: Option<(String, Option<String>, i64)>,
}
#[derive(Debug, Default)]
pub struct PlanClient {
    pub id: String,
    pub name: String,
    pub project: String,
    pub client_id: Option<String>,
    pub credential: String,
}

fn tables(db: &Connection) -> Result<Vec<String>> {
    Ok(db.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}
fn columns(db: &Connection, t: &str) -> Result<Vec<String>> {
    Ok(db.prepare("SELECT name FROM pragma_table_info(?1)")?.query_map([t], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}
fn has(db: &Connection, t: &str) -> bool {
    db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)", [t], |r| r.get(0)).unwrap_or(false)
}
fn has_col(db: &Connection, t: &str, c: &str) -> bool {
    columns(db, t).is_ok_and(|v| v.iter().any(|x| x == c))
}
/// The tables and columns a fresh profile of this build has, from one made and removed now.
fn fresh_shape() -> Result<Vec<(String, Vec<String>)>> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let tmp = std::env::temp_dir().join(format!("inbox-plan-{}-{stamp}", std::process::id()));
    let r = (|| -> Result<Vec<(String, Vec<String>)>> {
        let s = Store::create(&tmp, None, true)?;
        s.init_credentials()?;
        s.init_google()?;
        s.init_outbox()?;
        s.init_submissions()?;
        s.init_attachments()?;
        s.init_search()?;
        s.imap_accounts()?;
        s.google_accounts()?;
        s.pending_credentials()?;
        s.init_local_journal()?;
        drop(s);
        let db = Connection::open_with_flags(tmp.join("inbox.sqlite"), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut out = vec![];
        for t in tables(&db)? {
            let c = columns(&db, &t)?;
            out.push((t, c));
        }
        Ok(out)
    })();
    // A temporary folder of our own: removed whatever happened.
    let _gone = std::fs::remove_dir_all(&tmp);
    r
}
pub fn plan(dir: &Path) -> Result<Plan> {
    let mut p = Plan { schema: schema_info(dir)?, last_opened: std::fs::read_to_string(dir.join(LAST_OPENED)).ok().map(|s| s.trim().chars().take(400).collect()), ..Default::default() };
    if p.schema.is_none() {
        return Ok(p);
    }
    let db = open_quiet(&dir.join("inbox.sqlite"))?;
    let here = tables(&db)?;
    let fresh = fresh_shape()?;
    let mut added: std::collections::BTreeSet<String> = fresh.iter().map(|(t, _)| t.clone()).chain(TABLES.iter().map(|(t, _)| (*t).to_owned())).filter(|t| !here.contains(t)).collect();
    added.retain(|t| !t.starts_with("mail_fts_") && !t.starts_with("file_fts_"));
    p.tables_added = added.into_iter().collect();
    for (t, cols) in &fresh {
        if here.contains(t) {
            let old = columns(&db, t)?;
            p.columns_added.extend(cols.iter().filter(|c| !old.contains(c)).map(|c| (t.clone(), c.clone())));
        }
    }
    p.tables_dropped = here.iter().filter(|t| RETIRED.contains(&t.as_str())).cloned().collect();
    p.fixture = has(&db, "profile") && db.query_row("SELECT fixture FROM profile", [], |r| r.get::<_, i64>(0)).unwrap_or(0) != 0;
    if has(&db, "google_accounts") {
        p.google = db.prepare("SELECT g.a,a.name,g.config_path,g.credential,g.api_base,g.needs_auth FROM google_accounts g JOIN accounts a ON a.id=g.a ORDER BY a.name")?
            .query_map([], |r| Ok(PlanGoogle { id: r.get(0)?, name: r.get(1)?, config: r.get(2)?, credential: r.get(3)?, base: r.get(4)?, needs_auth: r.get::<_, i64>(5)? != 0, adoption: None }))?
            .collect::<rusqlite::Result<_>>()?;
        if has(&db, "google_adoption") {
            for g in &mut p.google {
                g.adoption = db.query_row("SELECT state,reason,tries FROM google_adoption WHERE a=?1", [&g.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
            }
        }
    }
    if has(&db, "google_clients") {
        let cid = if has_col(&db, "google_clients", "client_id") { "client_id" } else { "NULL" };
        p.clients = db.prepare(&format!("SELECT id,name,project,{cid},credential FROM google_clients ORDER BY name"))?
            .query_map([], |r| Ok(PlanClient { id: r.get(0)?, name: r.get(1)?, project: r.get(2)?, client_id: r.get(3)?, credential: r.get(4)? }))?
            .collect::<rusqlite::Result<_>>()?;
    }
    if has(&db, "imap_accounts") {
        p.imap = db.prepare("SELECT a.name,i.credential FROM imap_accounts i JOIN accounts a ON a.id=i.a ORDER BY a.name")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    }
    if has(&db, "pending_credential") {
        p.pending = db.prepare("SELECT handle FROM pending_credential ORDER BY handle")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    }
    Ok(p)
}
