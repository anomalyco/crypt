//! The impostor guard (round 24): a message that looks like someone it isn't gets one calm line
//! in the reader (the app words it from `inbox_api::Impostor`). Three signs, each rare on
//! purpose, since a false alarm on honest mail teaches people to ignore the line:
//! - the sender's name is someone the person writes to, at an address they've never written to;
//! - the sender's domain looks like one the person writes to, one of their own, or a well-known
//!   one, without being it ("paypa1.com", "rnicrosoft.com", "paypal-billing.com");
//! - on Google (whose server always says what authenticated a message) nothing authenticated
//!   it, the person has never written to the sender, and it asks for money or a password.
//!
//! Read on the server that answers the reader, from its own tables; nothing is kept.

use inbox_api::{Header, Impostor};
use inbox_store::Store;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

/// The domains each account writes to, as registrable domains, for a minute: read per message of
/// a page, they would otherwise be a query per message. Poisoned or over 64 accounts, the guard
/// goes on without it.
#[allow(clippy::type_complexity, reason = "a cache entry read in one place")]
static WRITTEN: LazyLock<Mutex<HashMap<String, (Instant, Arc<Vec<String>>)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
const KEEP: Duration = Duration::from_secs(60);
const ACCOUNTS: usize = 64;

/// Why message `header` of account `a` looks like someone it isn't, or None (nearly always).
/// `from_raw` is the sender's name exactly as the message gave it; `owners` the account's own
/// addresses. Any store error means None.
pub(crate) fn check(store: &Store, a: &str, header: &Header, from_raw: &str, owners: &[String]) -> Option<Impostor> {
    let address = header.from.address.as_deref()?.trim();
    if address.is_empty() || !address.contains('@') || owners.iter().any(|o| o.trim().eq_ignore_ascii_case(address)) {
        return None;
    }
    if header.unsubscribe.is_some() || via(from_raw) || via(&header.from.name) {
        return None;
    }
    let addr = address.to_ascii_lowercase();
    if store.has_written_to(a, &addr).unwrap_or(false) {
        return None;
    }
    let domain = domain_of(&addr);
    let reg = registrable(domain);
    let own: Vec<String> = owners.iter().map(|o| registrable(domain_of(o.trim()))).collect();
    // 1. A name the person writes to, at an address they have never written to.
    let name = name_of(&header.from.name);
    if counts(&name) {
        for u in store.written_by_name(a, &name).unwrap_or_default() {
            if u == addr || owners.iter().any(|o| o.trim().eq_ignore_ascii_case(&u)) {
                continue;
            }
            let their = registrable(domain_of(&u));
            if their != reg || FREE_MAIL.contains(&reg.as_str()) {
                return Some(Impostor::Name { usual: u });
            }
        }
    }
    // 2. A domain that looks like one they know: theirs, one they write to, or a brand's.
    if !own.contains(&reg) {
        let written = written_domains(store, a);
        if !written.iter().any(|w| w == &reg) {
            let mut refs: Vec<&str> = Vec::new();
            for r in own.iter().map(String::as_str).chain(written.iter().map(String::as_str)).chain(BRANDS.iter().copied()) {
                if !refs.contains(&r) {
                    refs.push(r);
                }
            }
            for r in refs {
                if r != reg.as_str() && looks_like(domain, &reg, r) {
                    return Some(Impostor::Lookalike { domain: reg, like: r.to_owned() });
                }
            }
        }
    }
    // 3. Nothing authenticated it, and it asks for money or a password.
    if !matches!(store.is_google(a), Ok(true)) || !matches!(store.auth_read(a, &header.id), Ok(Some(d)) if d.is_empty()) {
        return None;
    }
    let text = read_text(header.text.as_deref().unwrap_or(&header.preview));
    asks(&text).map(|money| Impostor::Unverified { domain: reg, money })
}

/// The address's domain: what follows its last '@'.
fn domain_of(address: &str) -> &str {
    address.rsplit_once('@').map_or("", |(_, domain)| domain)
}

/// The domain's registrable part: "a.b.example.co.uk" is "example.co.uk", lower case.
fn registrable(domain: &str) -> String {
    let labels: Vec<&str> = domain.trim_end_matches('.').split('.').filter(|l| !l.is_empty()).collect();
    let n = labels.len();
    let two_level = n >= 3 && matches!(labels[n - 2], "co" | "com" | "org" | "net" | "ac" | "gov" | "ne" | "or") && labels[n - 1].len() == 2;
    let keep = if two_level { 3 } else { 2 };
    labels[n.saturating_sub(keep)..].join(".").to_ascii_lowercase()
}

/// Whether a sender name says it came through a list ("Ana via Example").
fn via(name: &str) -> bool {
    name.to_ascii_lowercase().contains(" via ")
}

/// The name as the guard reads it: lower case, no surrounding quotes, single spaces.
fn name_of(raw: &str) -> String {
    raw.to_lowercase().trim().trim_matches(['"', '\'']).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Words that name a company, a team or a mailbox rather than a person.
const GENERIC: &[&str] = &[
    "support", "team", "service", "services", "billing", "account", "accounts", "security", "notifications", "notification", "info", "admin", "help", "desk", "customer", "sales",
    "orders", "no", "reply", "noreply", "news", "newsletter", "alerts", "updates", "store", "shop", "the", "from", "at", "via", "mail", "office", "hr", "payroll", "it",
];

/// Whether a name is specific enough to stand for someone: two words, letters only, long enough,
/// and not a company or a mailbox.
fn counts(name: &str) -> bool {
    let words: Vec<&str> = name.split_whitespace().collect();
    words.len() >= 2
        && name.chars().count() >= 5
        && !name.contains('@')
        && words.iter().all(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 2 && !w.chars().any(|c| c.is_ascii_digit()))
        && !words.iter().any(|w| GENERIC.contains(w))
}

/// Domains that are a whole mailbox provider: another address there is still unusual.
const FREE_MAIL: &[&str] = &[
    "gmail.com", "googlemail.com", "outlook.com", "hotmail.com", "live.com", "msn.com", "yahoo.com", "ymail.com", "icloud.com", "me.com", "mac.com", "aol.com", "proton.me",
    "protonmail.com", "gmx.com", "gmx.de", "web.de", "mail.com", "zoho.com", "fastmail.com", "hey.com", "yandex.ru", "qq.com", "163.com",
];

/// Domains whose name an impostor would borrow.
const BRANDS: &[&str] = &[
    "paypal.com", "apple.com", "icloud.com", "google.com", "gmail.com", "microsoft.com", "outlook.com", "office.com", "live.com", "amazon.com", "netflix.com", "facebook.com",
    "instagram.com", "whatsapp.com", "linkedin.com", "dropbox.com", "docusign.com", "docusign.net", "chase.com", "wellsfargo.com", "bankofamerica.com", "citibank.com",
    "americanexpress.com", "capitalone.com", "coinbase.com", "binance.com", "stripe.com", "github.com", "adobe.com", "ebay.com", "fedex.com", "dhl.com", "usps.com", "irs.gov",
    "spotify.com", "steampowered.com", "steamcommunity.com", "twitter.com", "zoom.us", "slack.com", "intuit.com", "venmo.com", "revolut.com", "hsbc.com", "barclays.co.uk",
    "santander.co.uk", "natwest.com",
];

/// The account's written domains, from the cache while it holds them.
fn cache_peek(a: &str) -> Option<Arc<Vec<String>>> {
    let cache = WRITTEN.lock().ok()?;
    let (at, domains) = cache.get(a)?;
    (at.elapsed() < KEEP).then(|| Arc::clone(domains))
}

/// The registrable domains of the addresses the person writes to (empty when the store cannot
/// answer), kept per account for a minute.
fn written_domains(store: &Store, a: &str) -> Arc<Vec<String>> {
    if let Some(domains) = cache_peek(a) {
        return domains;
    }
    let domains = Arc::new(store.written_domains(a).unwrap_or_default().iter().map(|d| registrable(d)).collect::<Vec<_>>());
    if let Ok(mut cache) = WRITTEN.lock() {
        if cache.len() >= ACCOUNTS {
            cache.clear();
        }
        cache.insert(a.to_owned(), (Instant::now(), Arc::clone(&domains)));
    }
    domains
}

/// Whether `r`, a domain the person writes to, one of theirs or a brand's, looks like `reg`,
/// the sender's, without being it.
fn looks_like(full: &str, reg: &str, r: &str) -> bool {
    let full = decoded(full);
    let reg = decoded(reg);
    let (label, suffix) = parts(&reg);
    let (label_r, suffix_r) = parts(r);
    // The same letters after the look-alike substitutions: "paypa1", "rnicrosoft".
    if label != label_r && label_r.chars().count() >= 4 && skeleton(label) == skeleton(label_r) {
        return true;
    }
    // One typo in a long name: "paypall", "gooogle".
    if suffix == suffix_r && label_r.chars().count() >= 6 && distance(label, label_r) == 1 {
        return true;
    }
    // A brand with something added to its name: "paypal-billing".
    if BRANDS.contains(&r) && label_r.chars().count() >= 5 && label != label_r && label.split('-').any(|p| p == label_r) {
        return true;
    }
    // A brand's own name, under someone else's: "paypal.com.secure-login.net".
    BRANDS.contains(&r) && full.to_ascii_lowercase().strip_prefix(r).is_some_and(|rest| rest.starts_with('.'))
}

/// The domain with each punycode label decoded to the letters it stands for ("xn--pypal-4ve"
/// is "pаypal"); a label that doesn't decode keeps its letters.
fn decoded(domain: &str) -> String {
    domain
        .split('.')
        .map(|label| match label.strip_prefix("xn--") {
            Some(rest) => idna::punycode::decode_to_string(rest).unwrap_or_else(|| label.to_owned()),
            None => label.to_owned(),
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// A registrable domain's first label and the suffix registrable kept after it ("paypal",
/// "com"; "example", "").
fn parts(domain: &str) -> (&str, &str) {
    domain.split_once('.').unwrap_or((domain, ""))
}

/// The letter a look-alike Cyrillic or Greek one prints as.
fn latin(c: char) -> char {
    match c {
        'а' => 'a',
        'е' => 'e',
        'о' => 'o',
        'р' => 'p',
        'с' => 'c',
        'у' => 'y',
        'х' => 'x',
        'і' => 'i',
        'ј' => 'j',
        'ѕ' => 's',
        'ԁ' => 'd',
        'ɡ' => 'g',
        'ο' => 'o',
        'α' => 'a',
        'ν' => 'v',
        'τ' => 't',
        'ι' => 'i',
        'κ' => 'k',
        'ρ' => 'p',
        _ => c,
    }
}

/// A name's letters reduced to what they can be mistaken for: look-alike alphabets, 0 and 1 for
/// o and l, "rn" for m, and no '-' or '_'.
fn skeleton(s: &str) -> String {
    let mapped: String = s.to_lowercase().chars().map(latin).collect();
    mapped
        .chars()
        .map(|c| match c {
            '0' => 'o',
            '1' | '|' => 'l',
            '5' => 's',
            '3' => 'e',
            '@' => 'a',
            c => c,
        })
        .collect::<String>()
        .replace("rn", "m")
        .replace("vv", "w")
        .replace("cl", "d")
        .replace(['-', '_'], "")
}

/// The Damerau–Levenshtein distance keeping the optimal string alignment (one adjacent swap
/// counts as one): 1 for "paypall" or "gooogle".
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = best;
        }
    }
    d[a.len()][b.len()]
}

/// The message's text as the guard reads it: its first 4,000 characters, lower case, single
/// spaces.
fn read_text(text: &str) -> String {
    text.chars().take(4_000).collect::<String>().to_ascii_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Phrases that ask for money.
const MONEY: &[&str] = &[
    "wire transfer", "bank transfer", "gift card", "itunes card", "western union", "moneygram", "bitcoin", "btc wallet", "crypto wallet", "send money", "transfer the funds",
    "transfer funds", "make a payment", "payment details", "bank details", "banking details", "account details", "routing number", "change of bank", "new bank account",
    "outstanding invoice", "overdue invoice", "pay the invoice", "urgent payment",
];

/// Phrases that ask for a password or a sign-in.
const CREDENTIALS: &[&str] = &[
    "verify your account", "confirm your account", "verify your identity", "confirm your identity", "your password", "enter your password", "confirm your password", "password expires",
    "password will expire", "reset your password", "login details", "log in to verify", "sign in to verify", "sign-in details", "account will be suspended", "account has been suspended",
    "account will be closed", "unusual sign-in", "update your payment", "update your billing",
];

/// Whether the text asks for money (Some(true)) or for a password or a sign-in (Some(false));
/// None when it asks for neither.
fn asks(text: &str) -> Option<bool> {
    if MONEY.iter().any(|p| text.contains(p)) {
        Some(true)
    } else if CREDENTIALS.iter().any(|p| text.contains(p)) {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn like(reg: &str, r: &str) -> bool {
        looks_like(reg, reg, r)
    }

    #[test]
    fn lookalikes() {
        assert!(like("paypa1.com", "paypal.com"));
        assert!(like("rnicrosoft.com", "microsoft.com"));
        assert!(like("paypal-billing.com", "paypal.com"));
        assert!(like("paypall.com", "paypal.com"));
        assert!(like("gooogle.com", "google.com"));
        assert!(like("p0stbox.example", "postbox.example"));
        // A brand's name as a subdomain of the sender's domain.
        assert!(looks_like("paypal.com.secure-login.net", "secure-login.net", "paypal.com"));
    }

    #[test]
    fn not_lookalikes() {
        assert!(!like("applecider.com", "apple.com"));
        assert!(!like("apple.co", "apple.com"));
        assert!(!like("amazon.co.uk", "amazon.com"));
        assert!(!like("chose.com", "chase.com"));
        assert!(!like("github.io", "github.com"));
        assert!(!like("docusign.net", "docusign.com"));
        assert!(!like("dropbox.com", "dropbox.com"));
    }

    #[test]
    fn names() {
        assert!(counts(&name_of("Ana Ruiz")));
        assert_eq!(name_of("\"Ana  Ruiz\""), "ana ruiz");
        for raw in ["Support Team", "PayPal", "J. R", "Ana2 Ruiz", "ana@x.com Ruiz"] {
            assert!(!counts(&name_of(raw)), "{raw}");
        }
    }

    #[test]
    fn money_or_a_password() {
        assert_eq!(asks("Can you buy two gift cards for a client today?"), Some(true));
        assert_eq!(asks("Your password expires today. Confirm your password here"), Some(false));
        assert_eq!(asks("Lunch on Friday?"), None);
    }

    #[test]
    fn skeletons() {
        assert_eq!(skeleton("rnicrosoft"), "microsoft");
        assert_eq!(skeleton("paypa1"), "paypal");
        assert_eq!(skeleton("раураl"), "paypal");
    }
}
