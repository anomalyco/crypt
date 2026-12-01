//! Trackers in mail: the pictures a sender puts in a message to learn when it's opened
//! (tracking pixels, and pictures served from known open-tracking addresses), and the links that
//! pass through a known redirector before the address they name. Inbox never loads the first,
//! even when the person shows a message's images or always shows a sender's, and opens the
//! second at the address it names. Read from the message's own HTML as data: nothing here makes
//! a request.

/// What a message's HTML carries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// The http(s) addresses of its tracking pictures, as written in `src` (entities decoded),
    /// each once, in the order found; at most 64.
    pub pictures: Vec<String>,
    /// How many distinct services those pictures and its unwrappable links belong to: the
    /// registrable domains (`registrable`) of `pictures`' hosts and of the redirector hosts
    /// of the links `unwrap` opens directly, counted once each.
    pub services: usize,
}

/// The trackers in a message's HTML.
pub fn in_message(html: &str) -> Found {
    let html = first_mib(html);
    let mut found = Found::default();
    let mut services = std::collections::HashSet::new();
    let mut at = 0;
    while let Some(i) = html[at..].find('<') {
        let rest = &html[at + i + 1..];
        at += i + 1;
        if let Some((src, domain)) = tag(rest, "img").or_else(|| tag(rest, "image")).map(body).and_then(picture) {
            if found.pictures.len() < PICTURES && !found.pictures.contains(&src) {
                found.pictures.push(src);
                services.insert(domain);
            }
        } else if let Some(domain) = tag(rest, "a").map(body).and_then(|tag| attribute(tag, "href")).map(decoded).as_deref().and_then(redirector) {
            services.insert(domain);
        }
    }
    found.services = services.len();
    found
}

/// Whether a picture's address is a known open-tracking address (by host and path alone).
pub fn is_tracker(url: &str) -> bool {
    let Some(link) = parts(url) else { return false };
    let host = link.host.to_ascii_lowercase();
    let path = link.path.to_ascii_lowercase();
    let (host, path) = (host.as_str(), path.as_str());
    TRACKING_HOSTS.iter().any(|domain| under(host, domain))
        || (under(host, "list-manage.com") && path.contains("/track/open"))
        || (under(host, "sendgrid.net") && (path.starts_with("/wf/open") || path.starts_with("/ls/open")))
        || (under(host, "mandrillapp.com") && path.contains("/track/open"))
        || under(host, "exct.net")
        || path.ends_with("/open.aspx")
        || (under(host, "linkedin.com") && path.starts_with("/emimp/"))
        || under(host, "mailgun.org")
        || ((host.starts_with("email.") || host.starts_with("mg.")) && path.starts_with("/o/"))
        || (under(host, "iterable.com") && path.starts_with("/e/eo"))
        || TRACKING_PATHS.iter().any(|end| path.ends_with(end))
        || path.contains("/e/o/")
        || path.contains("/wf/open")
}

/// The address a known redirector's link names, when it names one: "https://www.google.com/url?q=https%3A%2F%2Fexample.com%2F" -> "https://example.com/". None for every other link.
pub fn unwrap(url: &str) -> Option<String> {
    let link = parts(url)?;
    let host = link.host.to_ascii_lowercase();
    let path = link.path.to_ascii_lowercase();
    let query = link.query;
    if under(&host, "urldefense.com") {
        // A v3 link names its address after "/v3/__" and before "__;", as it is written.
        let rest = link.path.get(6..).filter(|_| path.starts_with("/v3/__"))?;
        let dest = match rest.find("__;") {
            Some(end) => &rest[..end],
            None => rest.strip_suffix("__").unwrap_or(rest),
        };
        return destination(dest, &host);
    }
    if (host == "www.google.com" || host == "google.com") && path == "/url" {
        // "q", or "url" where a link writes it that way.
        let value = parameter(query, "q").or_else(|| parameter(query, "url"))?;
        return destination(&percent(value, true), &host);
    }
    let name = match (host.as_str(), path.as_str()) {
        _ if under(&host, "facebook.com") && (host.starts_with("l.") || host.starts_with("lm.")) && path == "/l.php" => "u",
        ("l.instagram.com", "/") => "u",
        _ if under(&host, "safelinks.protection.outlook.com") => "url",
        ("www.linkedin.com", "/redir/redirect") => "url",
        ("slack-redir.net", "/link") => "url",
        ("www.youtube.com" | "youtube.com", "/redirect") => "q",
        ("away.vk.com", "/away.php") => "to",
        _ if under(&host, "out.reddit.com") => "url",
        _ => return None,
    };
    destination(&percent(parameter(query, name)?, false), &host)
}

/// The part of a domain someone registers: "mail.paypal.co.uk" -> "paypal.co.uk", lower case.
pub fn registrable(domain: &str) -> String {
    let labels: Vec<&str> = domain.trim_end_matches('.').split('.').filter(|l| !l.is_empty()).collect();
    let n = labels.len();
    let two_level = n >= 3 && matches!(labels[n - 2], "co" | "com" | "org" | "net" | "ac" | "gov" | "ne" | "or") && labels[n - 1].len() == 2;
    let keep = if two_level { 3 } else { 2 };
    labels[n.saturating_sub(keep)..].join(".").to_ascii_lowercase()
}

/// The most tracking pictures a message keeps.
const PICTURES: usize = 64;

/// The hosts whose pictures are all trackers, whatever their path.
const TRACKING_HOSTS: [&str; 22] = [
    "mailtrack.io",
    "mailfoogae.appspot.com",
    "t.yesware.com",
    "app.bananatag.com",
    "t.sidekickopen01.com",
    "t.signauxdeux.com",
    "mailstat.us",
    "t.hubspotemail.net",
    "track.hubspot.com",
    "pixel.wp.com",
    "emltrk.com",
    "open.convertkit-mail.com",
    "trk.klclick.com",
    "eotrx.substackcdn.com",
    "ad.doubleclick.net",
    "google-analytics.com",
    "mixpanel.com",
    "awstrack.me",
    "t.e2ma.net",
    "opens.responder.co.il",
    "track.customer.io",
    "tracking.tldrnewsletter.com",
];

/// The path endings that make a picture a tracker on any host.
const TRACKING_PATHS: [&str; 11] = ["/open", "/open.php", "/open.gif", "/o.gif", "/pixel", "/pixel.gif", "/pixel.png", "/track/open", "/tracking/open", "/beacon", "/beacon.gif"];

/// The first mebibyte of the HTML, where a character isn't cut in two.
fn first_mib(html: &str) -> &str {
    let mut end = html.len().min(1 << 20);
    while !html.is_char_boundary(end) {
        end -= 1;
    }
    &html[..end]
}

/// HTML's whitespace.
fn space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

/// The text after a start tag's name, when `rest` opens one: the name in any case, followed
/// by whitespace, '/' or '>'.
fn tag<'a>(rest: &'a str, name: &str) -> Option<&'a str> {
    if !rest.get(..name.len())?.eq_ignore_ascii_case(name) {
        return None;
    }
    let after = &rest[name.len()..];
    match after.chars().next() {
        Some(c) if space(c) || c == '/' || c == '>' => Some(after),
        _ => None,
    }
}

/// A start tag's attributes, from the text after its name: up to its '>' (one in a quoted value
/// is the value's) or the next '<', so a tag that never ends stops at the next one.
fn body(rest: &str) -> &str {
    let mut quote = None;
    for (at, c) in rest.char_indices() {
        match (quote, c) {
            (_, '<') => return &rest[..at],
            (None, '>') => return &rest[..at],
            (None, q @ ('"' | '\'')) => quote = Some(q),
            (Some(q), c) if c == q => quote = None,
            _ => {}
        }
    }
    rest
}

/// A start tag's attributes, from the text after its name: a name, '=', and a value in quotes or
/// up to whitespace or '>'.
struct Attrs<'a> {
    rest: &'a str,
}

fn attrs(rest: &str) -> Attrs<'_> {
    Attrs { rest }
}

impl<'a> Iterator for Attrs<'a> {
    type Item = (&'a str, &'a str);

    fn next(&mut self) -> Option<(&'a str, &'a str)> {
        loop {
            let s = self.rest.trim_start_matches(space);
            let s = s.strip_prefix('/').unwrap_or(s);
            if s.is_empty() || s.starts_with('>') {
                return None;
            }
            let end = s.find(|c: char| space(c) || c == '=' || c == '/' || c == '>').unwrap_or(s.len());
            let name = &s[..end];
            let after = s[end..].trim_start_matches(space);
            let Some(after) = after.strip_prefix('=') else {
                self.rest = after;
                if !name.is_empty() {
                    return Some((name, ""));
                }
                continue;
            };
            let after = after.trim_start_matches(space);
            let (value, next) = match after.chars().next() {
                Some(quote @ ('"' | '\'')) => {
                    let inner = &after[1..];
                    match inner.find(quote) {
                        Some(end) => (&inner[..end], &inner[end + 1..]),
                        None => (inner, ""),
                    }
                }
                _ => match after.find(|c: char| space(c) || c == '>') {
                    Some(end) => (&after[..end], &after[end..]),
                    None => (after, ""),
                },
            };
            self.rest = next;
            if !name.is_empty() {
                return Some((name, value));
            }
        }
    }
}

/// A start tag's attribute, as written: the first named `want`, in any case.
fn attribute<'a>(tag: &'a str, want: &str) -> Option<&'a str> {
    attrs(tag).find_map(|(name, value)| name.eq_ignore_ascii_case(want).then_some(value))
}

/// The tracking picture a tag names: its address as decoded, and the domain that serves it; None
/// for a picture that isn't one.
fn picture(tag: &str) -> Option<(String, String)> {
    let src = decoded(attribute(tag, "src").or_else(|| attribute(tag, "href")).or_else(|| attribute(tag, "xlink:href"))?);
    let link = parts(&src)?;
    let tiny = attribute(tag, "width").is_some_and(small) && attribute(tag, "height").is_some_and(small);
    let tracked = is_tracker(&src) || tiny || attribute(tag, "style").is_some_and(hidden);
    let domain = registrable(link.host);
    tracked.then_some((src, domain))
}

/// A value with the entities mail writes decoded once: "&amp;", the quotes, and numeric
/// references.
fn decoded(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut at = 0;
    while let Some(rest) = value.get(at..) {
        let Some(c) = rest.chars().next() else { break };
        if c == '&' && let Some((c, bytes)) = entity(rest) {
            out.push(c);
            at += bytes;
            continue;
        }
        out.push(c);
        at += c.len_utf8();
    }
    out
}

/// The character a reference at the start of `rest` names, and how many bytes it takes.
fn entity(rest: &str) -> Option<(char, usize)> {
    for (name, c) in [("&amp;", '&'), ("&quot;", '"'), ("&#39;", '\''), ("&apos;", '\''), ("&lt;", '<'), ("&gt;", '>')] {
        if rest.starts_with(name) {
            return Some((c, name.len()));
        }
    }
    let body = rest.strip_prefix("&#")?;
    let (radix, digits, offset) = match body.strip_prefix(['x', 'X']) {
        Some(hex) => (16, hex, 3),
        None => (10, body, 2),
    };
    let digit = |c: char| if radix == 16 { c.is_ascii_hexdigit() } else { c.is_ascii_digit() };
    let end = digits.find(|c: char| !digit(c)).unwrap_or(digits.len());
    if end == 0 || !digits[end..].starts_with(';') {
        return None;
    }
    let c = char::from_u32(u32::from_str_radix(&digits[..end], radix).ok()?).filter(|c| *c != '\0')?;
    Some((c, offset + end + 1))
}

/// A length as a number: "1", " 1px ", or nothing.
fn length(value: &str) -> Option<u32> {
    let value = value.trim();
    let value = match value.get(value.len().saturating_sub(2)..) {
        Some(px) if px.eq_ignore_ascii_case("px") => &value[..value.len() - 2],
        _ => value,
    };
    value.trim().parse().ok()
}

/// A length of three or less: a picture that's a pixel, or nearly.
fn small(value: &str) -> bool {
    length(value).is_some_and(|n| n <= 3)
}

/// Whether a style hides its picture: not shown, transparent, no height, or no bigger than a
/// tracking pixel.
fn hidden(style: &str) -> bool {
    let mut width = false;
    let mut height = false;
    for declaration in style.split(';') {
        let Some((name, value)) = declaration.split_once(':') else { continue };
        let (name, value) = (name.trim(), value.trim());
        if name.eq_ignore_ascii_case("display") && value.eq_ignore_ascii_case("none")
            || name.eq_ignore_ascii_case("visibility") && value.eq_ignore_ascii_case("hidden")
            || name.eq_ignore_ascii_case("opacity") && value.parse::<f32>() == Ok(0.0)
            || name.eq_ignore_ascii_case("max-height") && length(value) == Some(0)
        {
            return true;
        }
        width |= name.eq_ignore_ascii_case("width") && small(value);
        height |= name.eq_ignore_ascii_case("height") && small(value);
    }
    width && height
}

/// An http(s) address's parts, as written: its host, its path and its query.
struct Parts<'a> {
    host: &'a str,
    path: &'a str,
    query: &'a str,
}

/// An http(s) address's parts (the scheme in any case), with any "user@" before the host and any
/// port dropped; None for anything else.
fn parts(url: &str) -> Option<Parts<'_>> {
    let rest = if url.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) {
        url.get(8..)?
    } else if url.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("http://")) {
        url.get(7..)?
    } else {
        return None;
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let authority = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = authority.split_once(':').map_or(authority, |(host, _)| host);
    let tail = rest[end..].split_once('#').map_or(&rest[end..], |(before, _)| before);
    let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
    Some(Parts { host, path, query })
}

/// Whether a host is a domain or one under it.
fn under(host: &str, domain: &str) -> bool {
    host.strip_suffix(domain).is_some_and(|before| before.is_empty() || before.ends_with('.'))
}

/// The registrable domain of the redirector a link goes through, when `unwrap` opens it.
fn redirector(href: &str) -> Option<String> {
    unwrap(href)?;
    parts(href).map(|link| registrable(link.host))
}

/// A query's parameter, as written (still encoded).
fn parameter<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query.split('&').filter_map(|pair| pair.split_once('=')).find_map(|(key, value)| (key == name).then_some(value))
}

/// Percent-decodes to bytes, then reads them as UTF-8 (a stray byte becomes U+FFFD). Where
/// `plus` is set, a space written as "+" is read as one.
fn percent(value: &str, plus: bool) -> String {
    let b = value.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%' && i + 2 < b.len() && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(if plus && b[i] == b'+' { b' ' } else { b[i] });
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The address a redirector names, when it is one to open: http(s), at most 2048 bytes, one
/// line, and not the redirector itself. Read as a browser reads it, and opened as the parser
/// writes that reading, so the host the foot shows is the host that opens.
fn destination(dest: &str, from: &str) -> Option<String> {
    if dest.len() > 2048 || dest.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let link = url::Url::parse(dest).ok().filter(|link| matches!(link.scheme(), "http" | "https"))?;
    if link.host_str().is_some_and(|host| host.eq_ignore_ascii_case(from)) {
        return None;
    }
    Some(link.to_string())
}
