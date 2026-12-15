//! The provider table `src/providers.rs` includes: this reads `providers/catalog.json` (the
//! researched catalog) and `providers/overrides.json` (the loader's decisions on top of it), applies
//! the overrides, refuses bad data naming each record and the reason, and writes `PROVIDERS`, `DOMAINS`
//! and `MX` to `OUT_DIR/providers.rs`. The rules are in `src/providers.rs`'s module doc.

use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt::{self, Display};
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

/// The record fields an override may replace: the catalog fields the table reads, and the research's
/// own, which are kept in the file but not in the table. An override names its record by `id`, and
/// does not rewrite what was checked (`checks`), so neither is among them.
const REPLACEABLE: [&str; 16] = [
    "name",
    "region",
    "kind",
    "domains",
    "mx_suffixes",
    "imap",
    "smtp",
    "username",
    "password",
    "app_password_url",
    "enable_imap",
    "note",
    "brand_color",
    "logo_url",
    "sources",
    "confidence",
];

fn main() {
    if let Err(problems) = run() {
        eprintln!("{problems}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let manifest = env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from).ok_or("providers: CARGO_MANIFEST_DIR is not set")?;
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=providers/catalog.json");
    println!("cargo:rerun-if-changed=providers/overrides.json");
    let catalog = read(&manifest, "providers/catalog.json")?;
    let overrides = read(&manifest, "providers/overrides.json")?;
    let Value::Array(mut values) = catalog else { return Err("providers: providers/catalog.json: not an array".to_owned()) };
    let mut problems = Vec::new();
    let mut trust_overrides = BTreeMap::new();
    let mut color_overrides = BTreeSet::new();
    apply(&mut values, &overrides, &mut trust_overrides, &mut color_overrides, &mut problems)?;
    let mut records = Vec::with_capacity(values.len());
    let mut seen = BTreeSet::new();
    for (at, value) in values.into_iter().enumerate() {
        let id = value.get("id").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(|| format!("record {at}"));
        match serde_json::from_value::<Record>(value) {
            Ok(record) => {
                if !seen.insert(record.id.clone()) {
                    refuse(&mut problems, &record.id, "the id is used more than once");
                }
                records.push(record);
            }
            Err(error) => refuse(&mut problems, &id, error),
        }
    }
    let mut owners = BTreeMap::new();
    let mut prepared = Vec::with_capacity(records.len());
    for record in records {
        let trust = trust_overrides.get(&record.id).copied();
        let colored = color_overrides.contains(&record.id);
        if let Some(record) = prepare(record, trust, colored, &mut owners, &mut problems) {
            prepared.push(record);
        }
    }
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    let by_id: BTreeMap<&str, &Rec> = prepared.iter().map(|record| (record.id.as_str(), record)).collect();
    // A no-IMAP record with no domains (a filter or a forwarder) claims no MX: the mailbox is elsewhere.
    let mut claims: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for record in &prepared {
        if record.kind == Kind::Unsupported && record.domains.is_empty() {
            continue;
        }
        for suffix in &record.mx_suffixes {
            claims.entry(suffix.clone()).or_default().insert(record.id.clone());
        }
    }
    let mut picks = BTreeMap::new();
    let mut rules = [0usize; 4];
    for (suffix, claimants) in &claims {
        let claimants: Vec<&str> = claimants.iter().map(String::as_str).collect();
        let (pick, rule) = pick(&claimants, &by_id);
        match rule {
            Rule::One => rules[0] += 1,
            Rule::Ownerless => rules[1] += 1,
            Rule::Same => rules[2] += 1,
            Rule::Unclear => rules[3] += 1,
        }
        picks.insert(suffix.clone(), pick);
    }
    let mut loaded: BTreeSet<&str> = prepared.iter().filter(|record| !record.domains.is_empty()).map(|record| record.id.as_str()).collect();
    for pick in picks.values() {
        if let Pick::Provider(id) | Pick::Servers(id) = pick {
            loaded.insert(id);
        }
    }
    let mut written: Vec<&Rec> = prepared.iter().filter(|record| loaded.contains(record.id.as_str())).collect();
    written.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    let mut missing: Vec<&str> = prepared.iter().filter(|record| !loaded.contains(record.id.as_str())).map(|record| record.id.as_str()).collect();
    missing.sort_unstable();
    let generated = table(&written, &missing, &picks, &claims, &rules)?;
    let out = env::var_os("OUT_DIR").map(PathBuf::from).ok_or("providers: OUT_DIR is not set")?;
    fs::write(out.join("providers.rs"), generated).map_err(|error| format!("providers: writing providers.rs: {error}"))
}

fn read(manifest: &Path, name: &str) -> Result<Value, String> {
    let text = fs::read_to_string(manifest.join(name)).map_err(|error| format!("providers: {name}: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("providers: {name}: {error}"))
}

/// Applies each override to its record: the fields it names replace the record's, `add_domains` and
/// `add_mx_suffixes` append, and `trust` is kept for the table's trust rule.
fn apply(values: &mut [Value], overrides: &Value, trust_overrides: &mut BTreeMap<String, Trust>, color_overrides: &mut BTreeSet<String>, problems: &mut Vec<String>) -> Result<(), String> {
    let Some(entries) = overrides.get("records").and_then(Value::as_object) else {
        return Err("providers: providers/overrides.json: no \"records\" object".to_owned());
    };
    let mut at = BTreeMap::new();
    for (index, value) in values.iter().enumerate() {
        if let Some(id) = value.get("id").and_then(Value::as_str) {
            at.insert(id.to_owned(), index);
        }
    }
    for (id, entry) in entries {
        let Some(entry) = entry.as_object() else {
            refuse(problems, id, "the override is not an object");
            continue;
        };
        let Some(index) = at.get(id).copied() else {
            refuse(problems, id, "the catalog has no such record");
            continue;
        };
        for key in entry.keys() {
            if key != "why" && key != "add_domains" && key != "add_mx_suffixes" && key != "trust" && !REPLACEABLE.contains(&key.as_str()) {
                refuse(problems, id, format!("unknown key {key:?}"));
            }
        }
        match entry.get("why").and_then(Value::as_str) {
            Some(why) if !why.is_empty() => {}
            _ => refuse(problems, id, "\"why\" is missing or empty"),
        }
        if let Some(value) = entry.get("trust") {
            match value.as_str() {
                Some("checked") => {
                    trust_overrides.insert(id.clone(), Trust::Checked);
                }
                Some("unchecked") => {
                    trust_overrides.insert(id.clone(), Trust::Unchecked);
                }
                _ => refuse(problems, id, format!("trust {value} is not \"checked\" or \"unchecked\"")),
            }
        }
        if ["imap", "smtp"].iter().any(|key| matches!(entry.get(*key), Some(Value::Object(_)))) && !entry.contains_key("trust") {
            refuse(problems, id, "sets imap or smtp to a server without a trust");
        }
        if entry.contains_key("brand_color") {
            color_overrides.insert(id.clone());
        }
        let Some(record) = values.get_mut(index).and_then(Value::as_object_mut) else {
            refuse(problems, id, "the catalog's record is not an object");
            continue;
        };
        for key in REPLACEABLE {
            if let Some(value) = entry.get(key) {
                record.insert(key.to_owned(), value.clone());
            }
        }
        for (key, field) in [("add_domains", "domains"), ("add_mx_suffixes", "mx_suffixes")] {
            let Some(add) = entry.get(key) else { continue };
            let Some(items) = add.as_array() else {
                refuse(problems, id, format!("\"{key}\" is not an array"));
                continue;
            };
            if items.iter().any(|item| !item.is_string()) {
                refuse(problems, id, format!("\"{key}\" is not an array of strings"));
                continue;
            }
            if let Some(Value::Array(now)) = record.get_mut(field) {
                now.extend(items.iter().cloned());
            }
        }
    }
    Ok(())
}

fn refuse(problems: &mut Vec<String>, id: &str, problem: impl Display) {
    problems.push(format!("providers: {id}: {problem}"));
}

/// Checks one record and comes back with the row the table holds, or nothing (its problems are in
/// `problems`).
fn prepare(record: Record, trust_override: Option<Trust>, colored: bool, owners: &mut BTreeMap<String, String>, problems: &mut Vec<String>) -> Option<Rec> {
    let before = problems.len();
    let id = record.id.as_str();
    if !valid_id(id) {
        refuse(problems, id, format!("id {id:?} is not lower-case words joined by single hyphens"));
    }
    if record.name.is_empty() {
        refuse(problems, id, "name is empty");
    }
    if record.name.chars().count() > 40 {
        refuse(problems, id, "name is longer than 40 characters");
    }
    if record.name.chars().any(char::is_control) {
        refuse(problems, id, "name has a control character");
    }
    for domain in &record.domains {
        if !valid_host(domain) {
            refuse(problems, id, format!("domain {domain:?} is not a host name"));
        } else if let Some(other) = owners.get(domain) {
            if other != id {
                refuse(problems, id, format!("domain {domain:?} is already {other}'s"));
            }
        } else {
            owners.insert(domain.clone(), id.to_owned());
        }
    }
    for suffix in &record.mx_suffixes {
        if !valid_host(suffix) {
            refuse(problems, id, format!("mx suffix {suffix:?} is not a host name"));
        }
    }
    match record.kind {
        Kind::Imap if record.imap.is_none() || record.smtp.is_none() => refuse(problems, id, "kind imap needs both an imap and an smtp server"),
        Kind::Google | Kind::Bridge if record.imap.is_some() != record.smtp.is_some() => refuse(problems, id, format!("kind {} has both servers or neither", record.kind)),
        Kind::Microsoft | Kind::Unsupported if record.imap.is_some() || record.smtp.is_some() => {
            refuse(problems, id, format!("kind {} has no servers", record.kind));
        }
        _ => {}
    }
    let imap = record.imap.as_ref().and_then(|server| server_of(server, "imap", id, problems));
    let smtp = record.smtp.as_ref().and_then(|server| server_of(server, "smtp", id, problems));
    if let Some(url) = &record.app_password_url {
        if let Err(why) = valid_url(url) {
            refuse(problems, id, format!("app_password_url {url:?}: {why}"));
        }
        if !matches!(record.password, PasswordForm::AppPassword | PasswordForm::AppPasswordIf2fa) {
            refuse(problems, id, "app_password_url is set but the password is not an app password");
        }
    }
    if let Some(url) = &record.enable_imap.url {
        if let Err(why) = valid_url(url) {
            refuse(problems, id, format!("enable_imap.url {url:?}: {why}"));
        }
        if !record.enable_imap.required {
            refuse(problems, id, "enable_imap has a url but IMAP is not required");
        }
    }
    if let Some(note) = &record.note {
        let most = if record.kind == Kind::Bridge { 70 } else { 100 };
        let length = note.chars().count();
        if length > most {
            refuse(problems, id, format!("note is {length} characters; {most} at most"));
        }
        if note.chars().any(char::is_control) {
            refuse(problems, id, "note has a control character");
        }
    }
    if let Some(color) = &record.brand_color && !valid_color(color) {
        refuse(problems, id, format!("brand_color {color:?} is not #RRGGBB"));
    }
    if problems.len() > before {
        return None;
    }
    let trust = trust_override.unwrap_or_else(|| trust_of(&record, imap.as_ref(), smtp.as_ref()));
    let brand_color = if colored || record.brand_color_verified { record.brand_color.map(|color| color.to_uppercase()) } else { None };
    let enable_imap = record.enable_imap.required.then_some(record.enable_imap.url);
    Some(Rec { id: record.id, name: record.name, kind: record.kind, domains: record.domains, mx_suffixes: record.mx_suffixes, imap, smtp, username: record.username, password: record.password, app_password_url: record.app_password_url, enable_imap, note: record.note, brand_color, trust })
}

fn server_of(server: &Server, which: &str, id: &str, problems: &mut Vec<String>) -> Option<ServerOut> {
    let mut ok = true;
    if server.port == 0 {
        refuse(problems, id, format!("{which} port is 0"));
        ok = false;
    }
    let Some(host) = host_of(&server.host) else {
        refuse(problems, id, format!("{which} host {:?} is not a host name, a <domain> pattern or an account's own", server.host));
        return None;
    };
    ok.then_some(ServerOut { host, port: server.port, security: server.security })
}

/// A fixed name, a pattern on the address's own domain, or the account's own (whose text is never
/// written).
fn host_of(name: &str) -> Option<Host> {
    let placeholder = "<domain>";
    let mut occurrences = name.match_indices(placeholder).map(|(at, _)| at);
    if let (Some(at), None) = (occurrences.next(), occurrences.next()) {
        let before = &name[..at];
        let after = &name[at + placeholder.len()..];
        if !before.chars().chain(after.chars()).any(|c| matches!(c, '<' | '>' | '*')) {
            if valid_host(&format!("{before}example.com{after}")) {
                return Some(Host::OnDomain { before: before.to_owned(), after: after.to_owned() });
            }
            return None;
        }
    }
    if name.contains("<login>") || name.contains('*') {
        return Some(Host::PerAccount);
    }
    if valid_host(name) {
        Some(Host::Fixed(name.to_owned()))
    } else {
        None
    }
}

fn trust_of(record: &Record, imap: Option<&ServerOut>, smtp: Option<&ServerOut>) -> Trust {
    if record.confidence == Confidence::Low {
        return Trust::Unchecked;
    }
    for server in [imap, smtp].into_iter().flatten() {
        let Host::Fixed(host) = &server.host else { return Trust::Unchecked };
        if record.checks.tcp.get(&format!("{host}:{}", server.port)).is_none_or(|state| state != "open") {
            return Trust::Unchecked;
        }
    }
    Trust::Checked
}

fn valid_id(id: &str) -> bool {
    id.split('-').all(|word| !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()))
}

fn valid_host(name: &str) -> bool {
    let label = |label: &str| !label.is_empty() && label.len() <= 63 && !label.starts_with('-') && !label.ends_with('-') && label.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    name.len() <= 253 && name.split('.').count() >= 2 && name.split('.').all(label)
}

fn valid_url(url: &str) -> Result<(), &'static str> {
    let Some(rest) = url.strip_prefix("https://") else { return Err("not https") };
    if url.chars().count() > 512 {
        return Err("longer than 512 characters");
    }
    if url.chars().any(char::is_whitespace) {
        return Err("has whitespace");
    }
    if url.chars().any(char::is_control) {
        return Err("has a control character");
    }
    if url.chars().any(|c| matches!(c, '"' | '\'' | '<' | '>' | '\\')) {
        return Err("has a quote, an angle bracket or a backslash");
    }
    if !rest.split('/').next().unwrap_or(rest).contains('.') {
        return Err("its host has no dot");
    }
    Ok(())
}

fn valid_color(color: &str) -> bool {
    color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// What a suffix's claimants come to, in the order of the rules the module doc gives.
fn pick(claimants: &[&str], by_id: &BTreeMap<&str, &Rec>) -> (Pick, Rule) {
    let Some(first) = claimants.first().and_then(|id| by_id.get(*id)).copied() else { return (Pick::Unclear, Rule::Unclear) };
    if let [id] = claimants {
        return (Pick::Provider((*id).to_owned()), Rule::One);
    }
    let ownerless: Vec<&str> = claimants.iter().copied().filter(|id| by_id.get(*id).is_some_and(|record| record.domains.is_empty())).collect();
    if let [id] = ownerless.as_slice() {
        return (Pick::Provider((*id).to_owned()), Rule::Ownerless);
    }
    let agrees = claimants.iter().all(|id| {
        by_id.get(*id).is_some_and(|record| {
            record.imap.is_some()
                && record.trust == Trust::Checked
                && record.kind == first.kind
                && record.password == first.password
                && record.app_password_url == first.app_password_url
                && record.username == first.username
                && record.imap == first.imap
                && record.smtp == first.smtp
        })
    });
    if agrees {
        (Pick::Servers(first.id.clone()), Rule::Same)
    } else {
        (Pick::Unclear, Rule::Unclear)
    }
}

fn table(written: &[&Rec], missing: &[&str], picks: &BTreeMap<String, Pick>, claims: &BTreeMap<String, BTreeSet<String>>, rules: &[usize; 4]) -> Result<String, String> {
    let domains: usize = written.iter().map(|record| record.domains.len()).sum();
    let not_loaded = if missing.is_empty() { "none".to_owned() } else { missing.join(", ") };
    let mut lines = vec![
        "// Generated by build.rs from providers/catalog.json and providers/overrides.json; do not edit.".to_owned(),
        format!("// {} records loaded, {} not; {domains} domains.", written.len(), missing.len()),
        format!("// {} MX suffixes: {} claimed by one record, {} by the one with no domains, {} by their shared servers, {} unclear.", picks.len(), rules[0], rules[1], rules[2], rules[3]),
        format!("// Not loaded (no address domain and no MX naming them): {not_loaded}."),
        String::new(),
        "pub static PROVIDERS: &[Provider] = &[".to_owned(),
    ];
    let mut index: BTreeMap<&str, u16> = BTreeMap::new();
    for (at, record) in written.iter().enumerate() {
        let number = u16::try_from(at).map_err(|_| "providers: more than 65535 records".to_owned())?;
        index.insert(record.id.as_str(), number);
        lines.push(format!("    {},", provider_text(record)));
    }
    lines.push("];".to_owned());
    lines.push(String::new());
    lines.push("pub static DOMAINS: &[(&str, u16)] = &[".to_owned());
    let mut by_domain: Vec<(&str, u16)> = Vec::new();
    for record in written {
        let Some(number) = index.get(record.id.as_str()).copied() else { return Err(format!("providers: internal: {} is not in the table", record.id)) };
        for domain in &record.domains {
            by_domain.push((domain, number));
        }
    }
    by_domain.sort_unstable_by(|a, b| a.0.cmp(b.0));
    for (domain, number) in by_domain {
        lines.push(format!("    ({domain:?}, {number}),"));
    }
    lines.push("];".to_owned());
    lines.push(String::new());
    lines.push("pub static MX: &[(&str, Mx)] = &[".to_owned());
    for (suffix, pick) in picks {
        match pick {
            Pick::Provider(id) => {
                let Some(number) = index.get(id.as_str()).copied() else { return Err(format!("providers: internal: {id} is not in the table")) };
                lines.push(format!("    ({suffix:?}, Mx::Provider({number})),"));
            }
            Pick::Servers(id) => {
                let Some(number) = index.get(id.as_str()).copied() else { return Err(format!("providers: internal: {id} is not in the table")) };
                lines.push(format!("    ({suffix:?}, Mx::Servers({number})), // {}", claimants(claims, suffix)));
            }
            Pick::Unclear => lines.push(format!("    ({suffix:?}, Mx::Unclear), // {}", claimants(claims, suffix))),
        }
    }
    lines.push("];".to_owned());
    Ok(lines.join("\n") + "\n")
}

fn claimants(claims: &BTreeMap<String, BTreeSet<String>>, suffix: &str) -> String {
    claims.get(suffix).map(|ids| ids.iter().map(String::as_str).collect::<Vec<_>>().join(", ")).unwrap_or_default()
}

fn provider_text(record: &Rec) -> String {
    format!(
        "Provider {{ id: {:?}, name: {:?}, kind: Kind::{:?}, domains: {}, mx_suffixes: {}, imap: {}, smtp: {}, username: Username::{:?}, password: Password::{:?}, app_password_url: {}, enable_imap: {}, note: {}, brand_color: {}, trust: Trust::{:?} }}",
        record.id,
        record.name,
        record.kind,
        strings_text(&record.domains),
        strings_text(&record.mx_suffixes),
        server_text(&record.imap),
        server_text(&record.smtp),
        record.username,
        record.password,
        option_text(&record.app_password_url),
        enable_text(&record.enable_imap),
        option_text(&record.note),
        option_text(&record.brand_color),
        record.trust,
    )
}

fn strings_text(values: &[String]) -> String {
    if values.is_empty() {
        return "&[]".to_owned();
    }
    format!("&[{}]", values.iter().map(|value| format!("{value:?}")).collect::<Vec<_>>().join(", "))
}

fn option_text(value: &Option<String>) -> String {
    match value {
        Some(text) => format!("Some({text:?})"),
        None => "None".to_owned(),
    }
}

fn enable_text(value: &Option<Option<String>>) -> String {
    match value {
        Some(url) => format!("Some({})", option_text(url)),
        None => "None".to_owned(),
    }
}

fn server_text(value: &Option<ServerOut>) -> String {
    match value {
        Some(server) => format!("Some(Server {{ host: {}, port: {}, security: Security::{:?} }})", host_text(&server.host), server.port, server.security),
        None => "None".to_owned(),
    }
}

fn host_text(value: &Host) -> String {
    match value {
        Host::Fixed(name) => format!("Host::Fixed({name:?})"),
        Host::OnDomain { before, after } => format!("Host::OnDomain {{ before: {before:?}, after: {after:?} }}"),
        Host::PerAccount => "Host::PerAccount".to_owned(),
    }
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    Google,
    Microsoft,
    Imap,
    Bridge,
    Unsupported,
}

impl Display for Kind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Kind::Google => "google",
            Kind::Microsoft => "microsoft",
            Kind::Imap => "imap",
            Kind::Bridge => "bridge",
            Kind::Unsupported => "unsupported",
        })
    }
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum PasswordForm {
    Account,
    AppPassword,
    #[serde(rename = "app-password-if-2fa")]
    AppPasswordIf2fa,
    OauthOnly,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum Username {
    Address,
    LocalPart,
    Other,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Security {
    Implicit,
    Starttls,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trust {
    Checked,
    Unchecked,
}

#[derive(PartialEq, Eq)]
enum Host {
    Fixed(String),
    OnDomain { before: String, after: String },
    PerAccount,
}

#[derive(PartialEq, Eq)]
struct ServerOut {
    host: Host,
    port: u16,
    security: Security,
}

enum Pick {
    Provider(String),
    Servers(String),
    Unclear,
}

enum Rule {
    One,
    Ownerless,
    Same,
    Unclear,
}

struct Rec {
    id: String,
    name: String,
    kind: Kind,
    domains: Vec<String>,
    mx_suffixes: Vec<String>,
    imap: Option<ServerOut>,
    smtp: Option<ServerOut>,
    username: Username,
    password: PasswordForm,
    app_password_url: Option<String>,
    enable_imap: Option<Option<String>>,
    note: Option<String>,
    brand_color: Option<String>,
    trust: Trust,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    id: String,
    name: String,
    #[serde(rename = "region")]
    _region: String,
    kind: Kind,
    domains: Vec<String>,
    mx_suffixes: Vec<String>,
    imap: Option<Server>,
    smtp: Option<Server>,
    username: Username,
    password: PasswordForm,
    app_password_url: Option<String>,
    enable_imap: EnableImap,
    note: Option<String>,
    brand_color: Option<String>,
    confidence: Confidence,
    checks: Checks,
    #[serde(default)]
    brand_color_verified: bool,
    #[serde(default, rename = "logo_url")]
    _logo_url: Value,
    #[serde(default, rename = "sources")]
    _sources: Value,
    #[serde(default, rename = "shard")]
    _shard: Value,
    #[serde(default, rename = "ispdb")]
    _ispdb: Value,
    #[serde(default, rename = "brand_color_source")]
    _brand_color_source: Value,
    #[serde(default, rename = "brand_color_how")]
    _brand_color_how: Value,
    #[serde(default, rename = "reviewed")]
    _reviewed: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Server {
    host: String,
    port: u16,
    security: Security,
}

#[derive(Deserialize)]
struct EnableImap {
    required: bool,
    url: Option<String>,
}

#[derive(Deserialize)]
struct Checks {
    #[serde(default, rename = "mx")]
    _mx: BTreeMap<String, String>,
    tcp: BTreeMap<String, String>,
    #[serde(default)]
    _problems: Vec<String>,
}
