//! Microsoft accounts (Outlook.com, Hotmail, Live and Microsoft 365) signed in with the person's
//! own app registration, as Google accounts are with their own client: the same steps (the
//! address, the app if none fits yet, the browser), the same words for the same things.
//!
//! The engine signs in (AccountInput::Microsoft, round 12: PKCE, no secret, the same browser
//! flows as Google's) and adds an IMAP and SMTP account using XOAUTH2. The engine's Account
//! doesn't say an account is Microsoft's or which registration it uses yet, so the app remembers
//! the accounts it added and their registration (store::Frame::microsoft, per profile).

/// Where a person makes an app registration (Microsoft Entra's App registrations).
/// Microsoft Entra's form for a new app registration: its name, supported account types and
/// redirect on one page.
pub const PORTAL: &str = "https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/CreateApplicationBlade";

/// A person's app registration as the add steps know it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// The Application (client) ID: a GUID, not a secret (a public client has none). Empty for
    /// the registration Inbox carries (MicrosoftClient::BuiltIn).
    pub client_id: String,
    pub tenant: Option<String>,
}

/// Whether this build carries Inbox's own app registration for personal Microsoft accounts
/// (the engine's microsoft_built_in(): none in this build, so every address gets the paste step).
pub fn has_built_in() -> bool {
    crate::mailer::microsoft_built_in()
}

/// A personal Microsoft account's address (no organization behind it), by its domain.
pub fn personal(address: &str) -> bool {
    let domain = address.rsplit('@').next().unwrap_or("").to_ascii_lowercase();
    // Country forms too: hotmail.co.uk, live.fr, outlook.de.
    matches!(domain.as_str(), "outlook.com" | "hotmail.com" | "live.com" | "msn.com") || ["outlook.", "hotmail.", "live."].iter().any(|p| domain.starts_with(p))
}

/// The registration a sign-in for this address uses without asking: Inbox's own for a personal
/// address when it ships one.
pub fn built_in_for(address: &str) -> Option<App> {
    (personal(address) && has_built_in()).then(|| App { client_id: String::new(), tenant: None })
}

/// An Application (client) ID as pasted: a GUID (8-4-4-4-12 hexadecimal), spaces and braces
/// taken off. What's wrong with it, as typed, otherwise.
pub fn check_app_id(text: &str) -> Result<String, &'static str> {
    let t = text.trim().trim_matches(|c| c == '{' || c == '}').to_ascii_lowercase();
    if t.is_empty() {
        return Err("Paste your app registration's Application (client) ID.");
    }
    let parts: Vec<&str> = t.split('-').collect();
    let shape = [8, 4, 4, 4, 12];
    let ok = parts.len() == 5 && parts.iter().zip(shape).all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()));
    if ok { Ok(t) } else { Err("An Application (client) ID looks like 1a2b3c4d-1234-5678-9abc-1234567890ab.") }
}

/// The engine's input for signing `address` in with `app`: tenant "common" (both kinds of
/// account). A test profile names the engine's stand-in from INBOX_MS_AUTHORITY, INBOX_MS_IMAP,
/// INBOX_MS_SMTP and INBOX_FIXTURE_CA (never read for the real profile).
pub fn input(name: &str, app: &App, fixture: bool) -> inbox_api::MicrosoftInput {
    let env = |v: Result<String, std::env::VarError>| v.ok().filter(|v| !v.is_empty() && fixture);
    let host = |v: Result<String, std::env::VarError>| env(v).and_then(|v| v.rsplit_once(':').and_then(|(h, p)| p.parse::<u16>().ok().map(|p| (h.to_owned(), p))));
    inbox_api::MicrosoftInput {
        name: name.to_owned(),
        client: if app.client_id.is_empty() { inbox_api::MicrosoftClient::BuiltIn } else { inbox_api::MicrosoftClient::Own { app: app.client_id.clone(), tenant: app.tenant.clone().unwrap_or_else(|| "common".to_owned()) } },
        paste: crate::accounts::paste_sign_in(),
        authority: env(inbox_api::lab_var!("INBOX_MS_AUTHORITY")),
        imap: host(inbox_api::lab_var!("INBOX_MS_IMAP")),
        smtp: host(inbox_api::lab_var!("INBOX_MS_SMTP")),
        test_ca: env(inbox_api::lab_var!("INBOX_FIXTURE_CA")).map(std::path::PathBuf::from),
    }
}

/// Microsoft Entra's pages for one registration: its Authentication page (account types,
/// redirects, public client flows) and the administrator's consent link.
pub fn authentication_page(app: &str) -> String {
    format!("https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationMenuBlade/~/Authentication/appId/{app}")
}
pub fn admin_consent(app: &str) -> String {
    format!("https://login.microsoftonline.com/organizations/adminconsent?client_id={app}")
}
