//! Read a Thunderbird msgFilterRules.dat locally. A filter either translates
//! in full or stays on the review sheet with the reason it was skipped.
use inbox_api::rules::{Action, Compare, Condition, Header, IMPORT_LIMIT, Rule};
use std::io::Read;
use std::path::Path;

pub type Loaded = Result<Vec<Filter>, &'static str>;

pub struct Filter {
    pub name: String,
    pub selected: bool,
    pub rule: Result<Rule, &'static str>,
}

const INVALID: &str = "Choose Thunderbird’s msgFilterRules.dat file.";
const BROKEN: &str = "Incomplete filter";
const UNREADABLE: &str = "Couldn’t read this file. Choose it again.";
const MAX_BYTES: u64 = 1024 * 1024;

pub fn read(path: &Path) -> Loaded {
    let meta = path.metadata().map_err(|_| UNREADABLE)?;
    if !meta.is_file() {
        return Err(INVALID);
    }
    let mut data = Vec::new();
    std::fs::File::open(path).map_err(|_| UNREADABLE)?
        .take(MAX_BYTES + 1).read_to_end(&mut data).map_err(|_| UNREADABLE)?;
    if data.len() as u64 > MAX_BYTES {
        return Err("Choose a filter file smaller than 1 MB.");
    }
    parse(std::str::from_utf8(&data).map_err(|_| INVALID)?)
}

fn parse(data: &str) -> Loaded {
    let mut filters = Vec::new();
    // The store breaks equal creation times by id. Keep the order in the file.
    let batch = super::new_id();
    let mut lines = data.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty()).peekable();
    if lines.next() != Some("version=\"9\"") {
        return Err(INVALID);
    }
    if lines.peek().is_some_and(|s| matches!(*s, "logging=\"yes\"" | "logging=\"no\"")) {
        lines.next();
    }
    while let Some(line) = lines.next() {
        if filters.len() >= IMPORT_LIMIT {
            return Err("Choose a file with at most 500 filters.");
        }
        let ("name", name) = attribute(line).ok_or(INVALID)? else { return Err(INVALID) };
        if name.is_empty() || name.len() > 256 {
            return Err(INVALID);
        }
        let mut selected = false;
        let fields = std::iter::from_fn(|| lines.next_if(|l| !l.starts_with("name=")));
        let id = format!("{batch}-{:03}", filters.len());
        let rule = translate(fields, id, &name, &mut selected);
        filters.push(Filter { name, selected, rule });
    }
    if filters.is_empty() {
        return Err("This file has no filters.");
    }
    Ok(filters)
}

// Thunderbird escapes each quote once when writing the attribute. Filter
// conditions have a second, independent layer of escaping for literal quotes.
fn attribute(line: &str) -> Option<(&str, String)> {
    let (key, v) = line.split_once("=\"")?;
    let v = v.strip_suffix('"')?;
    if v.len() > 16384 || v.chars().any(char::is_control) || v.replace("\\\"", "").contains('"') {
        return None;
    }
    Some((key, v.replace("\\\"", "\"")))
}

fn translate<'a>(
    lines: impl Iterator<Item = &'a str>,
    id: String,
    name: &str,
    selected: &mut bool,
) -> Result<Rule, &'static str> {
    // Consume the whole record even on error so a rejected action cannot
    // accidentally become part of the next filter.
    let fields: Vec<_> = lines.map(attribute).collect();
    let mut fields = fields.into_iter();
    let mut rule = Rule { id, name: name.to_owned(), message_only: true, revision: 1, ..Rule::default() };
    let (mut enabled, mut incoming) = (false, false);
    let mut dest = None;
    while let Some(attr) = fields.next() {
        let (key, value) = attr.ok_or(BROKEN)?;
        match (key, value.as_str()) {
            ("enabled", "yes" | "no") if !enabled => {
                enabled = true;
                *selected = value == "yes";
            }
            ("type", "1" | "17") if !incoming => incoming = true,
            ("type", _) => return Err("Only incoming mail filters can be imported"),
            ("description", _) => {}
            ("condition", value) if rule.when.is_empty() => rule.when = conditions(value)?,
            ("action", "Mark read") => rule.then.push(Action::Read),
            ("action", "Mark flagged") => rule.then.push(Action::Star),
            ("action", "Move to folder") if dest.is_none() => {
                let ("actionValue", uri) = fields.next().flatten().ok_or(BROKEN)? else { return Err(BROKEN) };
                dest = Some(folder(&uri)?);
            }
            ("action", "Forward" | "Reply") => return Err("Sends mail"),
            ("action", "Delete" | "Delete from Pop3 server") => return Err("Deletes mail"),
            ("action", "Stop execution") => return Err("Stops other filters"),
            ("action", _) => return Err("Unsupported action"),
            _ => return Err(BROKEN),
        }
        if rule.then.len() + usize::from(dest.is_some()) > 16 {
            return Err("Too many actions");
        }
    }
    // Apply any flags before moving it out of the inbox.
    if let Some(path) = dest {
        rule.then.push(Action::Move(path));
    }
    if !enabled || !incoming || rule.when.is_empty() || rule.then.is_empty() {
        return Err(BROKEN);
    }
    Ok(rule)
}

fn conditions(mut rest: &str) -> Result<Vec<Condition>, &'static str> {
    if rest == "ALL" {
        return Err("Matches every message");
    }
    let mut out = Vec::new();
    while !rest.is_empty() {
        let (join, term) = rest.split_once('(').ok_or(BROKEN)?;
        match join.trim() {
            "AND" => {}
            "OR" if out.is_empty() => {}
            "OR" => return Err("Uses OR between conditions"),
            _ => return Err(BROKEN),
        }
        let mut quoted = false;
        let mut chars = term.char_indices().peekable();
        let end = loop {
            let (i, c) = chars.next().ok_or(BROKEN)?;
            match c {
                '\\' if chars.next_if(|&(_, c)| c == '"').is_some() => {}
                '"' => quoted = !quoted,
                ')' if !quoted => break i,
                _ => {}
            }
        };
        let mut parts = term[..end].splitn(3, ',');
        let field = parts.next().ok_or(BROKEN)?;
        let op = parts.next().ok_or(BROKEN)?;
        let value = parts.next().ok_or(BROKEN)?;
        let value = if let Some(inner) = value.strip_prefix('"') {
            inner.strip_suffix('"').ok_or(BROKEN)?
        } else {
            value
        };
        if value.trim().is_empty() || value.len() > 1024 || value.replace("\\\"", "").contains('"') {
            return Err(BROKEN);
        }
        let value = value.replace("\\\"", "\"");
        out.push(match (field, op, value.as_str()) {
            ("has attachment status", "is", "true") => Condition::Attachment,
            _ => {
                let field = match field {
                    "from" => Header::From,
                    "subject" => Header::Subject,
                    "to" => Header::To,
                    "cc" => Header::Cc,
                    "to or cc" => Header::ToOrCc,
                    _ => return Err("Unsupported message field"),
                };
                let test = match op {
                    "is" => Compare::Is,
                    "contains" => Compare::Contains,
                    "begins with" => Compare::Begins,
                    "ends with" => Compare::Ends,
                    _ => return Err("Unsupported comparison"),
                };
                Condition::Header { field, test, value }
            }
        });
        if out.len() > 32 {
            return Err("Too many conditions");
        }
        rest = term[end + 1..].trim_start();
    }
    Ok(out)
}

/// A path in the chosen account, never a request to connect to the URI.
fn folder(uri: &str) -> Result<String, &'static str> {
    const BAD: &str = "Unsupported folder";
    let ("imap" | "mailbox", location) = uri.split_once("://").ok_or(BAD)? else { return Err(BAD) };
    let (host, path) = location.split_once('/').ok_or(BAD)?;
    if host.is_empty() || path.len() > 2048 || path.contains(['?', '#', '\\']) {
        return Err(BAD);
    }
    let mut decoded = Vec::new();
    let mut bytes = path.bytes();
    while let Some(mut b) = bytes.next() {
        if b == b'%' {
            let mut digit = || (bytes.next()? as char).to_digit(16).map(|n| n as u8);
            b = digit().ok_or(BAD)? * 16 + digit().ok_or(BAD)?;
            if matches!(b, b'/' | b'\\') {
                return Err(BAD);
            }
        }
        decoded.push(b);
    }
    let path = String::from_utf8(decoded).map_err(|_| BAD)?;
    if path.chars().any(char::is_control) || path.split('/').any(|s| s.trim() != s || matches!(s, "" | "." | "..")) {
        return Err(BAD);
    }
    Ok(path)
}
