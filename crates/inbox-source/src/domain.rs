//! Registrable domains (the Public Suffix List: inbox-domain) and the domain that
//! authenticated a message.

pub use inbox_domain::{ascii_host, public_suffix, version as psl_version};

/// The registrable domain of a host name (ASCII, lowercase), by the Public Suffix List with
/// its private section; None for a public suffix, an address or a bare name.
pub fn registrable(host: &str) -> Option<String> {
    inbox_domain::registrable(host)
}

/// Authentication-Results (RFC 8601) without its comments, split into the authserv-id and each
/// result's words.
fn parse(v: &str) -> Option<(String, Vec<Vec<String>>)> {
    let mut plain = String::with_capacity(v.len());
    let (mut depth, mut quoted) = (0usize, false);
    for c in v.chars().take(8192) {
        match c {
            '"' if depth == 0 => {
                quoted = !quoted;
                plain.push(c)
            }
            '(' if !quoted => depth += 1,
            ')' if !quoted && depth > 0 => depth -= 1,
            _ if depth == 0 => plain.push(if c.is_control() { ' ' } else { c }),
            _ => {}
        }
    }
    let mut parts = plain.split(';');
    let id = parts.next()?.split_whitespace().next()?.to_ascii_lowercase();
    let results = parts.take(32).map(|p| p.split_whitespace().map(|w| w.trim_matches('"').to_owned()).collect::<Vec<_>>()).filter(|w| !w.is_empty()).collect();
    Some((id, results))
}

/// The domain (registrable) that authenticated a message, from the topmost Authentication-Results
/// header, when `trusted` says the receiving server wrote it (anything below the top may be the
/// sender's own writing, so nothing below it is read). DMARC pass names it (header.from); else
/// a DKIM pass whose signing domain (header.d, or header.i's domain) shares the From address's
/// registrable domain; else an SPF pass whose smtp.mailfrom does (relaxed alignment, RFC 7489).
/// None: no such header, not the receiving server's, or nothing aligned passed.
pub fn authenticated(results: &[&str], from: &str, trusted: impl Fn(&str) -> bool) -> Option<String> {
    let (id, results) = parse(results.first()?)?;
    if !trusted(&id) {
        return None;
    }
    let from_domain = registrable(from.rsplit_once('@')?.1.trim_end_matches('>'))?;
    let aligned = |d: &str| registrable(d.rsplit('@').next().unwrap_or(d)).filter(|r| *r == from_domain);
    let mut best: [Option<String>; 3] = [None, None, None];
    for words in &results {
        let Some((method, result)) = words[0].split_once('=') else { continue };
        if !result.eq_ignore_ascii_case("pass") {
            continue;
        }
        let prop = |names: &[&str]| words[1..].iter().find_map(|w| w.split_once('=').filter(|(k, _)| names.iter().any(|n| k.eq_ignore_ascii_case(n))).map(|(_, v)| v.to_owned()));
        let method = method.split('/').next().unwrap_or("").to_ascii_lowercase();
        let (slot, found) = match method.as_str() {
            "dmarc" => (0, prop(&["header.from"]).and_then(|d| aligned(&d))),
            "dkim" => (1, prop(&["header.d"]).or_else(|| prop(&["header.i"])).and_then(|d| aligned(&d))),
            "spf" => (2, prop(&["smtp.mailfrom"]).and_then(|d| aligned(&d))),
            _ => continue,
        };
        if best[slot].is_none() {
            best[slot] = found;
        }
    }
    best.into_iter().flatten().next()
}

/// RFC 8058's condition for one-click unsubscribe (round 10): a DKIM signature that the receiving
/// server verified (`dkim=pass` in the topmost Authentication-Results, when `trusted` says that
/// server wrote it) and whose signed headers (`h=`) include both List-Unsubscribe and
/// List-Unsubscribe-Post. The signing domain, or None. When the result names the signature
/// (`header.b`), only that signature counts.
pub fn one_click_signed(signatures: &[&str], results: &[&str], trusted: impl Fn(&str) -> bool) -> Option<String> {
    let (id, results) = parse(results.first()?)?;
    if !trusted(&id) {
        return None;
    }
    let tags = |sig: &str| -> Vec<(String, String)> {
        sig.split(';').filter_map(|t| t.split_once('=')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.chars().filter(|c| !c.is_whitespace()).collect())).collect()
    };
    for words in &results {
        let Some((method, result)) = words[0].split_once('=') else { continue };
        if !method.eq_ignore_ascii_case("dkim") || !result.eq_ignore_ascii_case("pass") {
            continue;
        }
        let prop = |name: &str| words[1..].iter().find_map(|w| w.split_once('=').filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_owned()));
        let Some(domain) = prop("header.d").or_else(|| prop("header.i").map(|i| i.rsplit('@').next().unwrap_or("").to_owned())).map(|d| d.trim_end_matches('.').to_ascii_lowercase()).filter(|d| !d.is_empty()) else { continue };
        let b = prop("header.b");
        for sig in signatures {
            let t = tags(sig);
            let get = |k: &str| t.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
            if get("d").map(|d| d.trim_end_matches('.').to_ascii_lowercase()) != Some(domain.clone()) {
                continue;
            }
            if let Some(b) = &b
                && !get("b").is_some_and(|v| v.starts_with(b.as_str()))
            {
                continue;
            }
            let signed: Vec<String> = get("h").unwrap_or("").split(':').map(|h| h.trim().to_ascii_lowercase()).collect();
            if signed.iter().any(|h| h == "list-unsubscribe") && signed.iter().any(|h| h == "list-unsubscribe-post") {
                return Some(domain);
            }
        }
    }
    None
}
