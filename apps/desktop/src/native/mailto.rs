//! `mailto:` links (RFC 6068): the addresses before `?`, then `to`, `cc`, `bcc`, `subject`
//! and `body` fields, every part percent-encoded UTF-8. `+` is a plus, not a space (that is a
//! web form's rule, not mailto's). Unknown fields are ignored, as RFC 6068 asks; a broken escape
//! stays as written.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mailto {
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub body: String,
}

/// The link's fields, or None for a link that isn't `mailto:`.
pub fn parse(link: &str) -> Option<Mailto> {
    let rest = link.get(..7).filter(|s| s.eq_ignore_ascii_case("mailto:")).map(|_| &link[7..])?;
    let (addrs, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut m = Mailto { to: addresses(addrs), ..Mailto::default() };
    for field in query.split('&').filter(|f| !f.is_empty()) {
        let (name, value) = field.split_once('=').unwrap_or((field, ""));
        match decode(name).to_ascii_lowercase().as_str() {
            "to" => m.to.extend(addresses(value)),
            "cc" => m.cc.extend(addresses(value)),
            "bcc" => m.bcc.extend(addresses(value)),
            // The first of each wins, as mail clients do.
            "subject" if m.subject.is_empty() => m.subject = one_line(&decode(value)),
            "body" if m.body.is_empty() => m.body = decode(value).replace("\r\n", "\n").replace('\r', "\n"),
            _ => {}
        }
    }
    Some(m)
}

/// Comma-separated addresses, each decoded and trimmed (a decoded comma separates too).
fn addresses(s: &str) -> Vec<String> {
    decode(s).split(',').map(str::trim).filter(|a| !a.is_empty()).map(str::to_owned).collect()
}

/// A subject is one line: line breaks become spaces.
fn one_line(s: &str) -> String {
    s.split(['\r', '\n']).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Percent-decodes to bytes, then reads them as UTF-8 (a stray byte becomes U+FFFD).
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
