//! What the providers say: how to add an address, a client looked at, a quota probed.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The variable that brings Google's own sign-in back to adding an account: `1` offers it again in
/// the app's Add account, `inboxctl account add google` and the agents' add_account. Unset (the
/// default), new Gmail and Google Workspace addresses are added with IMAP and an app password, and
/// Google's sign-in isn't offered for them. Accounts already signed in with Google keep it either
/// way: their sign-in again, allowing changes and their clients are unchanged.
pub const GOOGLE_SIGN_IN_VAR: &str = "CRYPT_GOOGLE_SIGN_IN";

/// Google's own sign-in is offered for new accounts (`GOOGLE_SIGN_IN_VAR` is `1`), read once a run.
pub fn google_sign_in_offered() -> bool {
    static OFFERED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFFERED.get_or_init(|| std::env::var_os(GOOGLE_SIGN_IN_VAR).is_some_and(|v| v == "1"))
}

/// Google's page for making an app password.
pub const GOOGLE_APP_PASSWORDS: &str = "https://myaccount.google.com/apppasswords";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderKind {
    Google,
    Microsoft,
    Imap,
    Unknown,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignIn {
    /// Google's own sign-in in the browser.
    Google,
    /// Microsoft 365 / Outlook.com: OAuth only (not built).
    Microsoft,
    /// A password for IMAP and SMTP; an app-specific one where the provider requires it.
    Password { app_password: Option<AppPassword> },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppPassword {
    pub provider: String,
    /// The page where one is made.
    pub page: String,
    /// Only once two-step sign-in is on (Zoho, GMX): otherwise the account password works.
    pub needs_two_factor: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Security {
    Implicit,
    Starttls,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UsernameForm {
    Address,
    LocalPart,
    Literal(String),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerSetting {
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub username: UsernameForm,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiscoverySource {
    KnownProvider,
    Autoconfig,
    Mx,
    Srv,
    Guess,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Discovery {
    pub address: String,
    pub provider: ProviderKind,
    pub provider_name: Option<String>,
    /// The provider by its id in `crate::providers` (the catalog's id): its name, colour and logo
    /// for the add-your-mail steps. None for one discovery doesn't know by name.
    #[serde(default)]
    pub provider_id: Option<String>,
    pub sign_in: SignIn,
    pub imap: Vec<ServerSetting>,
    pub smtp: Vec<ServerSetting>,
    pub source: DiscoverySource,
    /// When SMTP came from a different lookup than IMAP. Absent in older answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smtp_source: Option<DiscoverySource>,
    pub complete: bool,
    /// Why not complete: "offline" | "timeout"; or "notFound", "bridgeRequired", "invalidAddress".
    #[serde(default, with = "inbox_domain::statics::opt")]
    pub reason: Option<inbox_domain::statics::Text>,
}
/// What can be told about a person's own client before any browser opens (round 8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientProblem {
    /// Not a Google client ID (NUMBER-LETTERS.apps.googleusercontent.com).
    MalformedId,
    /// The downloaded file is a "web" client (or another type): a desktop client is needed.
    WrongType { found: String },
    /// The client won't take this app's loopback address (a web client without it registered).
    RedirectNotAllowed,
    /// Google doesn't know the client ID.
    NotFound,
    /// The client was deleted, or disabled, in its project.
    Deleted,
    Disabled,
    /// Google knows the client but not with this secret.
    WrongSecret,
}
/// What probe_rate saw.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProbeReport {
    pub requests: u32,
    pub units: u64,
    pub seconds: f64,
    #[serde(with = "statuses")]
    pub statuses: BTreeMap<u16, u32>,
    pub limited: Option<ProbeLimit>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProbeLimit {
    pub at_seconds: f64,
    pub status: u16,
    pub reason: String,
    /// The pace being tried (units a second), and what was sent in the last minute and second.
    pub step_rate: u32,
    pub units_last_minute: u32,
    pub units_last_second: u32,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum Tls {
    Implicit,
    Starttls,
}
/// A map with numbers for keys, as pairs: JSON's keys are strings, which an internally tagged
/// message can't read back as numbers.
mod statuses {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::collections::BTreeMap;
    pub fn serialize<S: Serializer>(v: &BTreeMap<u16, u32>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(v)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<u16, u32>, D::Error> {
        Ok(Vec::<(u16, u32)>::deserialize(d)?.into_iter().collect())
    }
}
