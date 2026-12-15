//! Google OAuth clients the person brought (round 8: no app-wide verified client; each person
//! signs in with their own). Only what may be shown is here: the name, a shortened client ID,
//! the project number and an internal client's organisation. The client ID in full and its
//! secret are one item in the system credential store (`credential`, its handle; `host`, the
//! token host it was added for). An account signed in with one has config_path 'client:<id>'.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredClient {
    pub id: String,
    pub name: String,
    /// The client ID shortened for lists: "1234567890-abcd…wxyz".
    pub hint: String,
    pub project: String,
    /// An internal client's organisation: as the person said, or learned (round 9): "*" while
    /// Google has said the client is internal (org_internal) but its domain isn't known yet.
    pub domain: Option<String>,
    /// The whole client ID (not a secret: an administrator trusts a client by it). None for a
    /// client added before round 9 until it is read back from the credential store.
    pub client_id: Option<String>,
    pub credential: String,
    pub host: String,
    pub added_ms: i64,
    /// Accounts signed in with it (their names).
    pub accounts: Vec<String>,
}
pub const CLIENT_PREFIX: &str = "client:";
/// A configuration file's client becoming a named one (round 10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adoption {
    pub file: String,
    pub client: Option<String>,
    /// "trying", "held" or "done".
    pub state: String,
    pub reason: Option<String>,
    pub tries: i64,
    pub at_ms: i64,
}
/// The sign-in an account had with its previous client (round 10): kept, not revoked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevokeOffer {
    pub credential: String,
    pub host: String,
    pub old_config: String,
    pub at_ms: i64,
}
impl Store {
    pub(crate) fn init_google_clients(&self) -> Result<()> {
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS google_clients(id TEXT PRIMARY KEY,name TEXT NOT NULL UNIQUE COLLATE NOCASE,hint TEXT NOT NULL,project TEXT NOT NULL,domain TEXT,credential TEXT NOT NULL UNIQUE,host TEXT NOT NULL,added_ms INTEGER NOT NULL,client_id TEXT,UNIQUE(project,hint))")?;
        // Round 9: the whole client ID (a profile from round 8 has no column for it).
        if !self.db.prepare("SELECT 1 FROM pragma_table_info('google_clients') WHERE name='client_id'")?.exists([])? {
            self.db.execute_batch("ALTER TABLE google_clients ADD COLUMN client_id TEXT")?;
        }
        // Round 10: a configuration file's client becoming a named one, per account: 'trying'
        // (the client written, the account still on its file until one refresh with the client
        // has worked), 'held' (not now: reason; tried again next start) or 'done'.
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS google_adoption(a TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,file TEXT NOT NULL,client TEXT,state TEXT NOT NULL,reason TEXT,tries INTEGER NOT NULL DEFAULT 0,at_ms INTEGER NOT NULL)")?;
        // Round 10: after an account moved to another client, the old client's sign-in, kept so
        // the person may revoke it at Google (or keep it to go back to an older build).
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS google_revoke_offer(a TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,credential TEXT NOT NULL,host TEXT NOT NULL,old_config TEXT NOT NULL,at_ms INTEGER NOT NULL)")?;
        Ok(())
    }
    pub fn adoption(&self, a: &str) -> Result<Option<Adoption>> {
        Ok(self.db.query_row("SELECT file,client,state,reason,tries,at_ms FROM google_adoption WHERE a=?1", [a], |r| Ok(Adoption { file: r.get(0)?, client: r.get(1)?, state: r.get(2)?, reason: r.get(3)?, tries: r.get(4)?, at_ms: r.get(5)? })).optional()?)
    }
    /// The client is written and named; the account stays on its file until it is proven.
    pub fn adoption_trying(&self, a: &str, file: &str, client: &str, now_ms: i64) -> Result<()> {
        self.db.execute("INSERT INTO google_adoption(a,file,client,state,reason,tries,at_ms) VALUES(?1,?2,?3,'trying',NULL,1,?4) ON CONFLICT(a) DO UPDATE SET file=?2,client=?3,state='trying',reason=NULL,tries=tries+1,at_ms=?4", params![a, file, client, now_ms])?;
        Ok(())
    }
    /// Not now, and why: the account goes on with its file; tried again at the next start.
    pub fn adoption_held(&self, a: &str, file: &str, reason: &str, now_ms: i64) -> Result<()> {
        self.db.execute("INSERT INTO google_adoption(a,file,client,state,reason,tries,at_ms) VALUES(?1,?2,NULL,'held',?3,1,?4) ON CONFLICT(a) DO UPDATE SET file=?2,client=NULL,state='held',reason=?3,tries=tries+(state<>'trying'),at_ms=?4", params![a, file, reason, now_ms])?;
        Ok(())
    }
    /// A refresh with the client worked: the account names it from now on (only if it still
    /// names that file). False: the account changed meanwhile; nothing done.
    pub fn adoption_done(&mut self, a: &str, file: &str, client: &str, now_ms: i64) -> Result<bool> {
        let tx = self.db.transaction()?;
        let n = tx.execute("UPDATE google_accounts SET config_path=?3 WHERE a=?1 AND config_path=?2", params![a, file, format!("{CLIENT_PREFIX}{client}")])?;
        if n == 1 {
            tx.execute("UPDATE google_adoption SET state='done',reason=NULL,at_ms=?2 WHERE a=?1", params![a, now_ms])?;
        }
        tx.commit()?;
        Ok(n == 1)
    }
    /// Another account trying or done with this client (it is kept when one is rolled back).
    pub fn client_needed(&self, client: &str, except: &str) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM google_adoption WHERE client=?1 AND a<>?2 AND state IN ('trying','done')) OR EXISTS(SELECT 1 FROM google_accounts WHERE config_path=?3)", params![client, except, format!("{CLIENT_PREFIX}{client}")], |r| r.get(0))?)
    }
    pub fn forget_client_row(&self, client: &str) -> Result<()> {
        self.db.execute("DELETE FROM google_clients WHERE id=?1", [client])?;
        Ok(())
    }
    pub fn revoke_offer(&self, a: &str) -> Result<Option<RevokeOffer>> {
        Ok(self.db.query_row("SELECT credential,host,old_config,at_ms FROM google_revoke_offer WHERE a=?1", [a], |r| Ok(RevokeOffer { credential: r.get(0)?, host: r.get(1)?, old_config: r.get(2)?, at_ms: r.get(3)? })).optional()?)
    }
    pub fn forget_revoke_offer(&self, a: &str) -> Result<()> {
        self.db.execute("DELETE FROM google_revoke_offer WHERE a=?1", [a])?;
        Ok(())
    }
    pub fn google_clients(&self) -> Result<Vec<StoredClient>> {
        let mut v: Vec<StoredClient> = self.db.prepare("SELECT id,name,hint,project,domain,credential,host,added_ms,client_id FROM google_clients ORDER BY added_ms,id")?.query_map([], |r| Ok(StoredClient { id: r.get(0)?, name: r.get(1)?, hint: r.get(2)?, project: r.get(3)?, domain: r.get(4)?, credential: r.get(5)?, host: r.get(6)?, added_ms: r.get(7)?, client_id: r.get(8)?, accounts: vec![] }))?.collect::<rusqlite::Result<_>>()?;
        for c in &mut v {
            c.accounts = self.client_accounts(&c.id)?;
        }
        Ok(v)
    }
    /// By its id or its name.
    pub fn google_client(&self, key: &str) -> Result<Option<StoredClient>> {
        Ok(self.google_clients()?.into_iter().find(|c| c.id == key || c.name.eq_ignore_ascii_case(key)))
    }
    fn client_accounts(&self, id: &str) -> Result<Vec<String>> {
        Ok(self.db.prepare("SELECT a.name FROM google_accounts g JOIN accounts a ON a.id=g.a WHERE g.config_path=?1 ORDER BY a.name")?.query_map([format!("{CLIENT_PREFIX}{id}")], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }
    /// Err(name of the one already added) when the same client is there under another name.
    pub fn add_google_client(&self, c: &StoredClient) -> Result<std::result::Result<(), String>> {
        if let Some(n) = self.db.query_row("SELECT name FROM google_clients WHERE project=?1 AND hint=?2", params![c.project, c.hint], |r| r.get::<_, String>(0)).optional()? {
            return Ok(Err(n));
        }
        self.db.execute("INSERT INTO google_clients(id,name,hint,project,domain,credential,host,added_ms,client_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)", params![c.id, c.name, c.hint, c.project, c.domain, c.credential, c.host, c.added_ms, c.client_id])?;
        Ok(Ok(()))
    }
    /// The account signs in with the Google client the build carries (inbox_api::GOOGLE_BUILT_IN).
    pub fn on_built_in_client(&self, a: &str) -> Result<bool> {
        Ok(self.db.query_row("SELECT config_path=?2 FROM google_accounts WHERE a=?1", params![a, inbox_api::GOOGLE_BUILT_IN], |r| r.get(0)).optional()?.unwrap_or(false))
    }
    /// The client an account signs in with, by name (None: a configuration file).
    pub fn client_name_of(&self, a: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT c.name FROM google_accounts g JOIN google_clients c ON g.config_path='client:'||c.id WHERE g.a=?1", [a], |r| r.get(0)).optional()?)
    }
    /// An account connected with a configuration file moves to the named client made from that
    /// file's text (round 9): only if it still names that file.
    pub fn adopt_client(&self, a: &str, file: &str, id: &str) -> Result<bool> {
        Ok(self.db.execute("UPDATE google_accounts SET config_path=?3 WHERE a=?1 AND config_path=?2", params![a, file, format!("{CLIENT_PREFIX}{id}")])? == 1)
    }
    pub fn set_client_id(&self, id: &str, client_id: &str) -> Result<()> {
        self.db.execute("UPDATE google_clients SET client_id=?2 WHERE id=?1 AND client_id IS NULL", params![id, client_id])?;
        Ok(())
    }
    /// An internal client's organisation, learned (or "*": internal, domain not known yet).
    pub fn set_client_domain(&self, id: &str, domain: &str) -> Result<()> {
        self.db.execute("UPDATE google_clients SET domain=?2 WHERE id=?1", params![id, domain])?;
        Ok(())
    }
    /// The addresses of the accounts signed in with a client.
    pub fn client_addresses(&self, id: &str) -> Result<Vec<String>> {
        Ok(self.db.prepare("SELECT a.endpoint FROM google_accounts g JOIN accounts a ON a.id=g.a WHERE g.config_path=?1 AND a.endpoint IS NOT NULL")?.query_map([format!("{CLIENT_PREFIX}{id}")], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn rename_google_client(&self, id: &str, name: &str) -> Result<bool> {
        Ok(self.db.execute("UPDATE google_clients SET name=?2 WHERE id=?1", params![id, name])? == 1)
    }
    /// Removed, or Err(the accounts signed in with it): those must move to another client (a new
    /// consent) or be removed first.
    pub fn remove_google_client(&self, id: &str) -> Result<std::result::Result<(), Vec<String>>> {
        let using = self.client_accounts(id)?;
        if !using.is_empty() {
            return Ok(Err(using));
        }
        self.db.execute("DELETE FROM google_clients WHERE id=?1", [id])?;
        Ok(Ok(()))
    }
}
