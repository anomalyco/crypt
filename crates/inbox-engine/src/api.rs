//! The engine's public API: the wire types (inbox-api) and what only the engine has.
pub use inbox_api::*;
pub(crate) use inbox_api::state::{DAMAGED, DISK_FULL, clear_damage, note_damage};
/// The newest profile version this build writes (for --version and the like).
pub use inbox_store::SCHEMA;
use std::{path::PathBuf, time::Duration};
/// Who asks for a command. A client on another device may not ask for what is this computer's alone
/// (Command::local_only), and a server it names must be on public addresses: it must not make the
/// engine reach the person's own network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asker {
    ThisComputer,
    AnotherDevice,
}
/// A client's key for one request, and whose it is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RequestKey {
    pub who: String,
    pub key: String,
}
pub struct Options {
    pub http_diagnostics: bool,
    pub profile: PathBuf,
    pub poll_interval: Duration,
    pub automatic_sync: bool,
    pub network_path: NetworkPath,
    pub fixture: bool,
    /// Seed the demo's synthetic accounts into a profile with no accounts (tests, captures,
    /// inboxctl). The app turns it off: a new person's first window has no one else's mail.
    pub demo: bool,
    /// Accounts that may send in this run only, though their send check hasn't passed
    /// (inboxctl delivery-check --allow-send, which runs the check). Nothing is kept: the next
    /// run is as before. Empty in the app.
    pub send_for_run: Vec<String>,
    /// Round 11: open a copy of a profile as the profile itself (inboxctl --this-is-the-profile):
    /// without it, a profile recorded as last started from another folder is a copy, whose
    /// credentials and servers are left alone.
    pub this_is_the_profile: bool,
    /// The person's other servers; None: there are none, and nothing of them is looked at.
    pub peers: Option<std::sync::Arc<dyn crate::mesh::Peers>>,
}
impl Options {
    pub fn new(p: impl Into<PathBuf>) -> Self {
        Self {
            profile: p.into(),
            http_diagnostics: false,
            poll_interval: Duration::from_secs(60),
            automatic_sync: true,
            network_path: NetworkPath::Unknown,
            fixture: false,
            demo: true,
            send_for_run: vec![],
            this_is_the_profile: false,
            peers: None,
        }
    }
}
/// A kept step check read back (detail: JSON rows of place, provider total and unread, local
/// total and unread, conversations?); places named by `names` where known.
pub(crate) fn step_from(at_ms: i64, ok: bool, rows: Vec<inbox_store::identity::StepRow>, names: &std::collections::HashMap<String, String>) -> StepCheck {
    StepCheck {
        at_ms,
        in_step: ok,
        differences: rows
            .into_iter()
            .map(|(p, pt, pu, lt, lu, c)| StepDifference {
                place: names.get(&p).cloned().unwrap_or(p),
                provider: Count { total: pt, unread: pu },
                here: Count { total: lt, unread: lu },
                unit: if c { "conversations" } else { "messages" },
            })
            .collect(),
    }
}
/// Round 12: whether this build carries a Microsoft registration of its own (MicrosoftClient::
/// BuiltIn can be offered).
pub fn microsoft_built_in() -> bool {
    source_gmail::microsoft::built_in(false).is_some()
}
/// Whether this build carries Anomaly's Google client (CRYPT_GOOGLE_CLIENT_ID and
/// CRYPT_GOOGLE_CLIENT_SECRET when it was compiled): adding a Gmail account signs in with it
/// (GoogleInput.oauth_config GOOGLE_BUILT_IN) and asks for no client.
pub fn google_built_in() -> bool {
    source_gmail::oauth::built_in().is_some()
}
/// The damage hook (inbox_api::state): the check marker in the running engine's profile, so the
/// next start checks it even if this run ends at once.
pub(crate) fn write_check_marker() {
    if let Some(dir) = PROFILE_DIR.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
        crate::log::ok_or_note("marker not written", std::fs::write(dir.join(inbox_store::salvage::CHECK_MARKER), b""));
    }
}
/// Accounts allowed to send for this run only (Options.send_for_run, by name or ID).
pub(crate) static SEND_FOR_RUN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
pub(crate) fn sends_for_run(a: &str) -> bool {
    SEND_FOR_RUN.lock().unwrap_or_else(|p| p.into_inner()).iter().any(|v| v == a)
}
/// SHA-256 of some bytes, as lowercase hex (from the TLS stack): for tools comparing files.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = source_gmail::Sha256::default();
    h.update(bytes);
    h.hex()
}
/// The running engine's profile, for the check marker.
pub(crate) static PROFILE_DIR: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);
/// Round 11: this run opened a copy of a profile (the folder it was last started from).
pub(crate) static PROFILE_COPY: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);
/// When the disk was last probed before a write action (UTC ms).
pub(crate) static SPACE_CHECKED_MS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
/// The engine could not start because this profile's database is damaged and repairing it
/// failed (StartupFailed is Fault::Invalid then). Say so plainly: the mail on this computer
/// can't be opened as it is; the damaged file is kept; moving the folder away and starting
/// again downloads the mail afresh (drafts and changes not yet sent are in the old folder).
/// Some(kind): "check" (still damaged after rebuilding), "sqlite" (SQLite reports damage it
/// couldn't get past), "io" (a file couldn't be written, opened or renamed: a full disk,
/// permissions). None when the last open worked.
pub fn unrepairable(dir: &std::path::Path) -> Option<String> {
    inbox_store::salvage::failed(dir)
}
pub fn profile_facts(dir: &std::path::Path) -> ProfileFacts {
    ProfileFacts { accounts: inbox_store::account_count(dir).unwrap_or(0), failed_sign_in: read_failed_sign_in(dir) }
}
pub(crate) const SIGN_IN_FAILED: &str = "sign-in-failed";
/// The record: four lines (at_ms, kind, fault, words).
pub(crate) fn read_failed_sign_in(dir: &std::path::Path) -> Option<FailedSignIn> {
    let s = std::fs::read_to_string(dir.join(SIGN_IN_FAILED)).ok()?;
    let mut l = s.lines();
    Some(FailedSignIn { at_ms: l.next()?.parse().ok()?, kind: l.next()?.into(), fault: l.next()?.into(), words: l.next().unwrap_or_default().into() })
}
pub fn start_failure(dir: &std::path::Path) -> Option<StartFailure> {
    if DISK_FULL.load(std::sync::atomic::Ordering::Relaxed) || (dir.is_dir() && !inbox_store::space_probe(dir)) {
        return Some(StartFailure::DiskFull);
    }
    if let Some(kind) = unrepairable(dir) {
        return Some(StartFailure::Unrepairable { kind });
    }
    match check_profile(dir) {
        ProfileCheck::NewerVersion { schema, supported } => Some(StartFailure::NewerVersion { schema, supported }),
        ProfileCheck::Unreadable => Some(StartFailure::NotAStore),
        _ => None,
    }
}
pub fn check_profile(dir: &std::path::Path) -> ProfileCheck {
    match inbox_store::schema_info(dir) {
        Ok(None) => ProfileCheck::Missing,
        Ok(Some((v, min))) if inbox_store::readable(v, min) => ProfileCheck::Ready { schema: v },
        Ok(Some((v, _))) if v > inbox_store::SCHEMA => ProfileCheck::NewerVersion { schema: v, supported: inbox_store::SCHEMA },
        _ => ProfileCheck::Unreadable,
    }
}
/// Round 10 diagnostics (inboxctl parse-check): one answer read by the engine's own parser, as
/// one line: "ok …" or "error <fault>", or "panic" (never expected). `kind`: "token" (status,
/// modify, refresh apply) or "profile".
pub fn parse_check(kind: &str, status: u16, modify: bool, refresh: bool, body: &[u8]) -> String {
    let r = std::panic::catch_unwind(|| match kind {
        "token" => match source_gmail::oauth::token_answer(status, body, modify, refresh) {
            Ok((_, rotated, granted)) => format!("ok modify={granted} rotated={}", rotated.is_some()),
            Err(e) => match Fault::from(e) {
                Fault::Provider(p) => format!("error {} kind={:?} status={:?}", p.reason, p.kind, p.status),
                f => format!("error {}", f.code()),
            },
        },
        "profile" => match source_gmail::profile_answer(body) {
            Ok((address, history, total)) => format!("ok address={} history={history} total={total:?}", address.len()),
            Err(e) => format!("error {}", Fault::from(e).code()),
        },
        // Round 12: every Gmail mail-API answer the source reads (source_gmail::answer_check).
        k => match source_gmail::answer_check(k, body) {
            Some(Ok(v)) => v,
            Some(Err(e)) => match Fault::from(e) {
                Fault::Provider(p) => format!("error {}", p.reason_at()),
                f => format!("error {}", f.code()),
            },
            None => "error unknownKind".to_owned(),
        },
    });
    r.unwrap_or_else(|_| "panic".to_owned())
}
/// Round 10 diagnostics (inboxctl one-click-check): whether one-click unsubscribe may post to
/// `url` under this build's rule (nothing is posted). `test`: as for a test profile.
pub fn one_click_check(url: &str, test: bool) -> String {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return "error runtime".into() };
    match rt.block_on(source_gmail::one_click_gate(url, test)) {
        Ok(true) => "allowed test-loopback".into(),
        Ok(false) => "allowed public".into(),
        Err(e) => format!("refused {}", Fault::from(e).code()),
    }
}
