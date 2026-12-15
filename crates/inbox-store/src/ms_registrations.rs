//! Round 13: the person's Microsoft app registrations, named (as Google's clients are), in the
//! one list of sign-in clients, renamed and removed (refused while an account signs in with
//! one). A registration is its application (client) ID and tenant; an account keeps both in its
//! OAuth configuration (imap_accounts.oauth) and is matched to its registration by them.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MsRegistration {
    pub id: String,
    pub name: String,
    pub app: String,
    pub tenant: String,
    pub added_ms: i64,
    /// Accounts signed in with it, by name.
    pub accounts: Vec<String>,
}
impl Store {
    pub(crate) fn init_ms_registrations(&self) -> Result<()> {
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS ms_registrations(id TEXT PRIMARY KEY,name TEXT NOT NULL UNIQUE COLLATE NOCASE,app TEXT NOT NULL,tenant TEXT NOT NULL,added_ms INTEGER NOT NULL,UNIQUE(app,tenant))")?;
        // Accounts signed in before round 13 (their registration was named nowhere): one each.
        if self.db.prepare("SELECT 1 FROM pragma_table_info('imap_accounts') WHERE name='oauth'")?.exists([])? {
            let pairs: Vec<(String, String)> = self
                .db
                .prepare("SELECT DISTINCT json_extract(oauth,'$.app'),json_extract(oauth,'$.tenant') FROM imap_accounts WHERE oauth IS NOT NULL AND json_valid(oauth) AND coalesce(json_extract(oauth,'$.source'),'Own')<>'BuiltIn' AND json_extract(oauth,'$.app') IS NOT NULL AND json_extract(oauth,'$.tenant') IS NOT NULL")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            for (app, tenant) in pairs {
                self.ms_registration_for(&app, &tenant, now)?;
            }
        }
        Ok(())
    }
    /// The registration for this app and tenant, added (named "Microsoft app 1234abcd", with the
    /// tenant when it isn't "common") when there is none yet: its id.
    pub fn ms_registration_for(&self, app: &str, tenant: &str, now: i64) -> Result<String> {
        if let Some(id) = self.db.query_row("SELECT id FROM ms_registrations WHERE app=?1 AND tenant=?2", [app, tenant], |r| r.get(0)).optional()? {
            return Ok(id);
        }
        let short: String = app.chars().take(8).collect();
        let base = if tenant.eq_ignore_ascii_case("common") { format!("Microsoft app {short}") } else { format!("Microsoft app {short} ({tenant})") };
        let mut name = base.clone();
        let mut n = 2;
        while self.db.query_row("SELECT EXISTS(SELECT 1 FROM ms_registrations WHERE name=?1)", [&name], |r| r.get::<_, bool>(0))?
            || self.db.query_row("SELECT EXISTS(SELECT 1 FROM google_clients WHERE name=?1)", [&name], |r| r.get::<_, bool>(0)).unwrap_or(false)
        {
            name = format!("{base} {n}");
            n += 1;
        }
        // Its id: the app and tenant themselves (neither is a secret), so it is the same on
        // every Mac and after a repair.
        let id = format!("ms-{}-{}", app.to_ascii_lowercase(), tenant.to_ascii_lowercase());
        self.db.execute("INSERT INTO ms_registrations VALUES(?1,?2,?3,?4,?5)", params![id, name, app, tenant, now])?;
        Ok(id)
    }
    fn ms_registration_accounts(&self, app: &str, tenant: &str) -> Result<Vec<String>> {
        Ok(self.db.prepare("SELECT a.name FROM imap_accounts i JOIN accounts a ON a.id=i.a WHERE i.oauth IS NOT NULL AND json_valid(i.oauth) AND json_extract(i.oauth,'$.app')=?1 AND json_extract(i.oauth,'$.tenant')=?2 AND coalesce(json_extract(i.oauth,'$.source'),'Own')<>'BuiltIn' ORDER BY a.name")?.query_map([app, tenant], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }
    fn ms_table(&self) -> Result<bool> {
        Ok(self.db.prepare("SELECT 1 FROM sqlite_master WHERE name='ms_registrations'")?.exists([])?)
    }
    pub fn ms_registrations(&self) -> Result<Vec<MsRegistration>> {
        if !self.ms_table()? {
            return Ok(vec![]);
        }
        let rows: Vec<(String, String, String, String, i64)> = self.db.prepare("SELECT id,name,app,tenant,added_ms FROM ms_registrations ORDER BY name COLLATE NOCASE")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<_>>()?;
        rows.into_iter().map(|(id, name, app, tenant, added_ms)| Ok(MsRegistration { accounts: self.ms_registration_accounts(&app, &tenant)?, id, name, app, tenant, added_ms })).collect()
    }
    /// A registration by its id or name.
    pub fn ms_registration(&self, key: &str) -> Result<Option<MsRegistration>> {
        Ok(self.ms_registrations()?.into_iter().find(|r| r.id == key || r.name.eq_ignore_ascii_case(key)))
    }
    pub fn rename_ms_registration(&self, id: &str, name: &str) -> Result<()> {
        self.db.execute("UPDATE ms_registrations SET name=?2 WHERE id=?1", params![id, name])?;
        Ok(())
    }
    /// Err(the accounts signing in with it): nothing removed.
    pub fn remove_ms_registration(&self, id: &str) -> Result<std::result::Result<(), Vec<String>>> {
        let Some(r) = self.ms_registrations()?.into_iter().find(|r| r.id == id) else { return Ok(Ok(())) };
        if !r.accounts.is_empty() {
            return Ok(Err(r.accounts));
        }
        self.db.execute("DELETE FROM ms_registrations WHERE id=?1", [id])?;
        Ok(Ok(()))
    }
    /// The registration a Microsoft account signs in with, by name ("Inbox" for the one Inbox
    /// carries); None for any other account.
    pub fn ms_registration_of(&self, a: &str) -> Result<Option<String>> {
        if !self.db.prepare("SELECT 1 FROM pragma_table_info('imap_accounts') WHERE name='oauth'")?.exists([])? {
            return Ok(None);
        }
        let row: Option<(Option<String>, Option<String>, Option<String>)> = self.db.query_row("SELECT json_extract(oauth,'$.app'),json_extract(oauth,'$.tenant'),json_extract(oauth,'$.source') FROM imap_accounts WHERE a=?1 AND oauth IS NOT NULL AND json_valid(oauth)", [a], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
        let Some((app, tenant, source)) = row else { return Ok(None) };
        if source.as_deref() == Some("BuiltIn") {
            return Ok(Some("Crypt".into()));
        }
        let (app, tenant) = (app.unwrap_or_default(), tenant.unwrap_or_default());
        let named = if self.ms_table()? { self.db.query_row("SELECT name FROM ms_registrations WHERE app=?1 AND tenant=?2", [&app, &tenant], |r| r.get(0)).optional()? } else { None };
        Ok(Some(named.unwrap_or_else(|| format!("Microsoft app {}", app.chars().take(8).collect::<String>()))))
    }
    /// A Microsoft account signed in again with another registration: its OAuth configuration.
    pub fn set_imap_oauth(&self, a: &str, oauth: &str) -> Result<()> {
        self.db.execute("UPDATE imap_accounts SET oauth=?2 WHERE a=?1 AND oauth IS NOT NULL", params![a, oauth])?;
        Ok(())
    }
}
