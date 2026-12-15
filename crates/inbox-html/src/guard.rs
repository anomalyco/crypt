//! What a message may make the app do on the network, and what the reader should say about a
//! link: the rules hostile mail is checked against (docs/html.md, section 10).

use std::net::IpAddr;

use blitz_traits::net::Url;

/// Whether the app may download `url` for a message whose pictures the person showed: the one
/// web rule the app shares (`inbox_domain::web_target`, also the store's schema.org targets and
/// `check_link`'s): parsed as a browser parses it, https only, the standard port, no
/// credentials, a host name with a registrable domain under the public suffix list, never an
/// address in any of its forms (`127.1`, `0x7f000001`, `2130706433` all parse to one) and never
/// a local name. A name is checked again where it resolves (`refused_address` on every address
/// it resolves to).
pub fn fetch_allowed(url: &str) -> bool {
    test_picture_host(url) || inbox_domain::web_target(url).is_some()
}

/// Debug builds only: `INBOX_TEST_PICTURE_HOST=127.0.0.1:48443` names one loopback host and port
/// whose https pictures Show may fetch, so a test's own picture server can prove Show end to end
/// (pictures appearing, remembered for the sender, printed). Only that host and port, only https,
/// only a loopback name or address. Release builds compile none of this (the variable's name is
/// absent from the binary), and the guard is otherwise unchanged (docs/html.md, section 10).
#[cfg(debug_assertions)]
pub fn test_picture_host(url: &str) -> bool {
    let Ok(want) = std::env::var("INBOX_TEST_PICTURE_HOST") else { return false };
    let Some((host, port)) = want.trim().rsplit_once(':') else { return false };
    let Ok(port) = port.parse::<u16>() else { return false };
    if !matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
        return false;
    }
    let Ok(u) = Url::parse(url.trim()) else { return false };
    u.scheme() == "https" && u.username().is_empty() && u.password().is_none() && u.host_str() == Some(host) && u.port_or_known_default() == Some(port)
}

/// Release builds: never.
#[cfg(not(debug_assertions))]
pub fn test_picture_host(_url: &str) -> bool {
    false
}

/// Whether `ip` is one a message must never make the app reach (loopback, private, link-local,
/// carrier NAT, unique-local, multicast, broadcast, unspecified, documentation, benchmarking,
/// reserved, NAT64, IPv4 inside IPv6): the engine's rule, which its one-click unsubscribe uses
/// too, so the reader's pictures and the engine refuse the same addresses.
pub use inbox_domain::refused_address;

/// What the reader should show about a link on hover or focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkCheck {
    /// Where the link goes, as it should be shown: the host (an address for mailto), in
    /// punycode when its letters mix scripts (a Cyrillic "а" among Latin ones), never with
    /// direction controls.
    pub host: String,
    /// The link's words name an address in another registrable domain than where it goes
    /// ("bank.example" written on a link to bank.example.evil.test): show the real host
    /// prominently, or warn, on hover and focus and before opening. (Another host in the same
    /// domain, "email.bank.example" on a link to "links.bank.example", is not a mismatch.)
    pub mismatch: bool,
    /// The registrable domain the link goes to ("evil.test" for "a.b.evil.test"; an address
    /// itself for an IP host): what the reader names when it warns.
    pub domain: String,
    /// The address carries a user name or password ("https://bank.example@evil.test/").
    pub credentials: bool,
    /// A port other than the scheme's own (https on 8443): unusual for mail's links.
    pub port: Option<u16>,
    /// The host is an IP address rather than a name.
    pub ip_host: bool,
    /// The host's letters mix scripts and `host` shows its punycode.
    pub punycode: bool,
    /// The link's visible words with zero-width and direction-control characters taken out
    /// (`display_text`), and whether there were any: words that read differently than they
    /// match ("paypal" with a zero-width space, an override that reverses "exe.pdf").
    pub text: String,
    pub hidden_chars: bool,
}

/// What the app does when a link is opened (`link_opens`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkOpen {
    /// https and http: the person's browser.
    Browser,
    /// The reader's own (`set_reader_link_prefix`): taken by the reader, never opened.
    Reader,
    /// mailto: the app's own composer.
    Composer,
    /// Anything else (javascript:, data:, file:, vbscript:, about:, a custom scheme, no
    /// scheme): never opened.
    Never,
}

/// The scheme of the reader's own links in formatted mail ("Show all 40 lines").
pub const READER_SCHEME: &str = "inbox-reader:";

static READER_LINKS: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The prefix of the reader's own links (`inbox-reader:` and a token made at each launch, which no
/// sender can know), set once at start. Only links starting with it are kept; a sender's
/// `inbox-reader:` link is dropped like any other unknown scheme.
pub fn set_reader_link_prefix(prefix: &str) {
    if prefix.starts_with(READER_SCHEME) && prefix.len() > READER_SCHEME.len() + 8 {
        let _ = READER_LINKS.set(prefix.to_owned());
    }
}

/// `href` is one of the reader's own links.
pub fn reader_link(href: &str) -> bool {
    READER_LINKS.get().is_some_and(|p| href.trim().starts_with(p.as_str()))
}

/// Which of the app's ways opens `href`, if any: only https, http and mailto are ever opened.
pub fn link_opens(href: &str) -> LinkOpen {
    if reader_link(href) {
        return LinkOpen::Reader;
    }
    let href = display_text(href.trim()).0;
    let Some((scheme, _)) = href.split_once(':') else { return LinkOpen::Never };
    match scheme.to_ascii_lowercase().as_str() {
        "https" | "http" if Url::parse(&href).is_ok_and(|u| u.host_str().is_some_and(|h| !h.is_empty())) => LinkOpen::Browser,
        "mailto" => LinkOpen::Composer,
        _ => LinkOpen::Never,
    }
}

/// Words as they should be shown and compared: zero-width characters (U+200B–200D, U+2060,
/// U+FEFF, the soft hyphen) and direction controls (U+202A–202E, U+2066–2069, U+200E/200F,
/// U+061C) taken out. Also for file names. Returns whether any were there.
pub fn display_text(s: &str) -> (String, bool) {
    let hidden = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{00ad}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{061c}');
    let out: String = s.chars().filter(|&c| !hidden(c)).collect();
    let any = out.len() != s.len();
    (out, any)
}

/// The registrable domain of a host, by the public suffix list (`inbox_domain::registrable`: the
/// public suffix and one label more, so two tenants of a hosting suffix, `github.io`, are two
/// sites). An address, a public suffix itself or a bare name is its own.
pub fn registrable_domain(host: &str) -> String {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.parse::<IpAddr>().is_ok() || h.starts_with('[') {
        return h;
    }
    inbox_domain::registrable(&h).unwrap_or(h)
}

/// The reader's check of a link: its words `text` and its destination `href`. None when `href`
/// isn't a web or mail address.
pub fn check_link(text: &str, href: &str) -> Option<LinkCheck> {
    let href = strip_controls(href.trim());
    if let Some(addr) = href.strip_prefix("mailto:").or_else(|| href.strip_prefix("MAILTO:")) {
        let addr = addr.split('?').next().unwrap_or("").to_owned();
        let shown = addr.rsplit_once('@').map_or(addr.clone(), |(l, d)| format!("{l}@{}", show_host(d)));
        let named = named_host(text).map(|h| h.rsplit_once('@').map_or(h.clone(), |(_, d)| d.to_owned()));
        let to = addr.rsplit_once('@').map(|(_, d)| d.to_ascii_lowercase());
        let mismatch = matches!((named, to.clone()), (Some(n), Some(t)) if text.contains('@') && registrable_domain(&ascii_host(&n)) != registrable_domain(&ascii_host(&t)));
        let (shown_text, hidden_chars) = display_text(text);
        let domain = to.map(|t| registrable_domain(&ascii_host(&t))).unwrap_or_default();
        return Some(LinkCheck { host: shown, mismatch, domain, credentials: false, port: None, ip_host: false, punycode: false, text: shown_text, hidden_chars });
    }
    let u = Url::parse(&href).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    let raw_host = raw_host_of(&href)?;
    // The host the parser reads is where the link goes: a sender's spelling of another host (a
    // backslash ends the authority for the parser and every browser, "%65vil" is "evil") is shown
    // as the parser reads it, and its own only where the two are one host ("bücher.example").
    let ascii = u.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    let typed = raw_host.trim_start_matches('[').trim_end_matches(']').trim_end_matches('.');
    let host = if ascii_host(typed) == ascii || ascii.trim_start_matches('[').trim_end_matches(']') == typed { show_host(typed) } else { ascii.clone() };
    // Its site: the shared web rule's registrable domain (`inbox_domain::web_target`), else (http,
    // an address, a local name) the host's own.
    let domain = inbox_domain::web_target(&href).map_or_else(|| registrable_domain(&ascii), |t| t.registrable);
    let mismatch = named_host(text).is_some_and(|n| registrable_domain(&ascii_host(&n)) != domain);
    let ip_host = ascii.parse::<IpAddr>().is_ok() || ascii.starts_with('[');
    let default_port = if u.scheme() == "https" { 443 } else { 80 };
    let (text, hidden_chars) = display_text(text);
    Some(LinkCheck {
        punycode: host.starts_with("xn--") || host.contains(".xn--"),
        host,
        mismatch,
        domain,
        credentials: !u.username().is_empty() || u.password().is_some(),
        port: u.port().filter(|&p| p != default_port),
        ip_host,
        text,
        hidden_chars,
    })
}

/// Direction overrides and isolates (U+202A–202E, U+2066–2069, U+200E/200F) taken out.
fn strip_controls(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{061c}')).collect()
}

/// The host as written in `href` (Unicode as the sender typed it), lowercase.
fn raw_host_of(href: &str) -> Option<String> {
    let rest = href.split_once("://")?.1;
    let auth = rest.split(['/', '?', '#']).next()?;
    let auth = auth.rsplit('@').next()?;
    let host = if auth.starts_with('[') { auth.split(']').next()?.trim_start_matches('[') } else { auth.split(':').next()? };
    Some(host.trim_end_matches('.').to_lowercase())
}

/// A host for showing: Unicode when its letters are of one script, punycode when they mix.
fn show_host(host: &str) -> String {
    let host = strip_controls(host).to_lowercase();
    if mixed_scripts(&host) { ascii_host(&host) } else { host }
}

/// The host in its ASCII (punycode) form (`inbox_domain::ascii_host`).
fn ascii_host(host: &str) -> String {
    let h = strip_controls(host);
    inbox_domain::ascii_host(h.trim()).unwrap_or_else(|| h.trim().to_ascii_lowercase())
}

/// The address a link's words name, if they look like one: a URL, a bare domain or an email
/// address (lowercase, without scheme, path or direction controls).
fn named_host(text: &str) -> Option<String> {
    let t = strip_controls(text.trim()).to_lowercase();
    if t.is_empty() || t.contains(char::is_whitespace) {
        return None;
    }
    let t = t.split_once("://").map_or(t.as_str(), |(_, r)| r).to_owned();
    let host = t.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host).split(':').next().unwrap_or("").trim_end_matches('.');
    let (name, tld) = host.rsplit_once('.')?;
    // Words ending in a file's extension name a file ("invoice.pdf"), not a host.
    const FILES: &[&str] = &["exe", "jpg", "jpeg", "png", "gif", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "scr", "bat", "cmd", "js", "mov", "mp3", "mp4", "csv", "html", "htm", "svg", "webp", "heic"];
    (!name.is_empty() && tld.chars().count() >= 2 && tld.chars().all(char::is_alphanumeric) && !tld.chars().all(|c| c.is_ascii_digit()) && !FILES.contains(&tld)).then(|| host.to_owned())
}

/// Whether a host's letters come from more than one script (Latin with Cyrillic or Greek, the
/// usual homograph), going by Unicode blocks.
fn mixed_scripts(host: &str) -> bool {
    let mut seen: Option<u8> = None;
    for c in host.chars().filter(|c| c.is_alphabetic()) {
        let script = match c as u32 {
            0x0041..=0x024f | 0x1e00..=0x1eff => 1, // Latin
            0x0370..=0x03ff | 0x1f00..=0x1fff => 2, // Greek
            0x0400..=0x052f => 3,                   // Cyrillic
            0x0530..=0x058f => 4,                   // Armenian
            0x0590..=0x05ff => 5,                   // Hebrew
            0x0600..=0x06ff => 6,                   // Arabic
            0x13a0..=0x13ff => 7,                   // Cherokee
            0x3040..=0x30ff | 0x4e00..=0x9fff => 8, // Japanese / Han
            0xac00..=0xd7af => 9,                   // Hangul
            _ => 10,
        };
        match seen {
            None => seen = Some(script),
            Some(s) if s != script => return true,
            _ => {}
        }
    }
    false
}

