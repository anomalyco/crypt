//! A message's text read for the reader: what the person wrote, set as paragraphs with live
//! links, and what folds behind one quiet control: the quoted history under a reply ("On …
//! wrote:" and what follows, a trailing run of "> " lines, an Outlook "From: / Sent:" block), a
//! signature after "-- ", and a legal notice at the end. Nothing else ever folds: a quote the
//! person answers line by line stays where it is, set as a quote, and when there's any doubt the
//! text shows whole. Forwarded headers ("---------- Forwarded message ---------" and its From,
//! Date, Subject, To lines) become one line naming who it came from.
//!
//! [`trim_html`] cuts the same history from a reply's HTML where the sender's mail program
//! marked it (Gmail's quote, Apple Mail's cited blockquote, Outlook's reply header), and only
//! when the HTML's text ends where the person's own text does.

use std::ops::Range;

/// What a run of lines is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// "On Tue, 24 Nov … wrote:" over the quote it introduces.
    Attribution,
    /// A forwarded message's headers, said as one line.
    Forward,
    /// Lines whose spacing is their meaning (a table, a diagram, code, aligned columns): set in
    /// a fixed-width face, never reflowed.
    Pre,
    /// Code, in machine mail or between Markdown fences: fixed-width, a step down, never
    /// reflowed (`machine::structure`).
    Code,
    /// A Markdown heading's words, set as weight.
    Heading,
    /// A list item: its marker ("•", "3."), a NUL, then its words (`machine::structure`).
    Item,
}

/// Consecutive lines at one quote level, blank lines between them kept as paragraph breaks.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub level: u8,
    pub kind: Kind,
    pub text: String,
}

/// What a message's folded part mostly is, for the control's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    Quote,
    Signature,
    Notice,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Split {
    /// What the person wrote.
    pub shown: Vec<Block>,
    /// What folds, and what it is (None: nothing does).
    pub fold: Option<Fold>,
    pub folded: Vec<Block>,
    /// Link references a converter left at the end ("[1]: https://…"), by label.
    pub refs: Vec<(String, String)>,
    /// The person's own text as one string of letters and digits, up to where the quoted history
    /// starts (a signature included): how [`trim_html`] checks that a cut loses nothing else.
    pub own: String,
    /// How many of `folded`'s blocks come before the quoted history: the person's signature or
    /// notice over it, which fold with it but are theirs, not the earlier messages'.
    pub history_at: usize,
}

impl Split {
    /// Whether the fold holds quoted history (not only a signature or a notice).
    pub fn history(&self) -> bool {
        self.fold == Some(Fold::Quote)
    }
}

struct Line {
    level: u8,
    text: String,
    /// The line ended in a space: format=flowed's soft break, joined to the next.
    soft: bool,
}

impl Line {
    fn blank(&self) -> bool {
        self.text.trim().is_empty()
    }
    fn t(&self) -> &str {
        self.text.trim()
    }
}

fn lines(text: &str) -> Vec<Line> {
    // CRLF, and a bare CR, end lines too.
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    text.split('\n')
        .map(|raw| {
            // format=flowed ends a wrapped line with exactly one space, on a line of some length;
            // a run of trailing spaces is only untidiness.
            let bare = raw.trim_end_matches('\r');
            let soft = bare.ends_with(' ') && !bare.ends_with("  ") && bare.trim() != "--" && bare.trim().chars().count() >= 30;
            let raw = raw.trim_end_matches(['\r', ' ', '\t', '\u{a0}']).trim_start_matches('\u{feff}');
            let mut level = 0u8;
            let mut rest = raw;
            loop {
                let t = rest.trim_start_matches(' ');
                // At most three spaces before the first marker, as Markdown allows.
                if level == 0 && rest.len() - t.len() > 3 {
                    break;
                }
                match t.strip_prefix('>') {
                    Some(r) => {
                        level = level.saturating_add(1);
                        rest = r;
                    }
                    None => break,
                }
            }
            let text = if level > 0 { rest.strip_prefix(' ').unwrap_or(rest) } else { raw };
            let text = text.trim_start_matches('\u{feff}');
            Line { level, text: if text.trim().is_empty() { String::new() } else { text.to_owned() }, soft }
        })
        .collect()
}

const WROTE: [&str; 10] = ["wrote:", "writes:", "a écrit :", "a écrit:", "schrieb:", "escribió:", "ha scritto:", "escreveu:", "schreef:", "skrev:"];

fn has_digit(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit())
}

fn wrote(s: &str) -> bool {
    // Thunderbird in German puts the name last: "Am 02.03.26 um 09:14 schrieb Ana Ruiz:".
    WROTE.iter().any(|w| s.ends_with(w)) || (s.starts_with("Am ") && s.contains(" schrieb ") && s.ends_with(':') && has_time(s))
}

/// "On … wrote:" starting at line i (level 0), over one to three lines: how many lines it takes.
fn attribution(ls: &[Line], i: usize) -> Option<usize> {
    let l = &ls[i];
    if l.level != 0 || l.blank() {
        return None;
    }
    let first = l.t();
    let opens = ["On ", "Le ", "Am ", "El ", "Il ", "Em ", "Op ", "Den "].iter().any(|p| first.starts_with(p));
    let mut joined = String::new();
    for n in 0..3 {
        let x = ls.get(i + n)?;
        if x.level != 0 || x.blank() {
            return None;
        }
        if n > 0 {
            joined.push(' ');
        }
        joined.push_str(x.t());
        if joined.chars().count() > 320 {
            return None;
        }
        if wrote(&joined) {
            let evidence = has_digit(&joined) && (opens || joined.contains('@'));
            return evidence.then_some(n + 1);
        }
        // Only a line that opens like an attribution wraps onto the next.
        if !opens {
            return None;
        }
    }
    None
}

fn header_field(s: &str) -> Option<&'static str> {
    // Outlook's header block in the languages it writes it in (Spanish, Italian, Dutch,
    // Portuguese, Swedish, Danish, Polish, Japanese, Chinese, Russian besides these).
    const MORE: [(&str, &str); 38] = [
        ("À:", "to"), ("De :", "from"),
        ("Enviado el:", "date"), ("Enviado:", "date"), ("Para:", "to"), ("Asunto:", "subject"),
        ("Da:", "from"), ("Inviato:", "date"), ("A:", "to"), ("Oggetto:", "subject"),
        ("Verzonden:", "date"), ("Aan:", "to"), ("Onderwerp:", "subject"),
        ("Enviada em:", "date"), ("Assunto:", "subject"),
        ("Från:", "from"), ("Skickat:", "date"), ("Till:", "to"), ("Ämne:", "subject"),
        ("Fra:", "from"), ("Sendt:", "date"), ("Til:", "to"), ("Emne:", "subject"),
        ("Od:", "from"), ("Wysłane:", "date"), ("Do:", "to"), ("Temat:", "subject"),
        ("差出人:", "from"), ("送信日時:", "date"), ("宛先:", "to"), ("件名:", "subject"),
        ("发件人:", "from"), ("发送时间:", "date"), ("收件人:", "to"), ("主题:", "subject"),
        ("От:", "from"), ("Отправлено:", "date"), ("Кому:", "to"),
    ];
    let names: [(&str, &'static str); 19] = [
        ("From:", "from"),
        ("De:", "from"),
        ("Von:", "from"),
        ("Van:", "from"),
        ("Sent:", "date"),
        ("Date:", "date"),
        ("Envoyé :", "date"),
        ("Envoyé:", "date"),
        ("Gesendet:", "date"),
        ("Datum:", "date"),
        ("To:", "to"),
        ("À :", "to"),
        ("An:", "to"),
        ("Cc:", "cc"),
        ("Subject:", "subject"),
        ("Objet :", "subject"),
        ("Objet:", "subject"),
        ("Betreff:", "subject"),
        ("Reply-To:", "subject"),
    ];
    let s = s.trim_start_matches('*');
    let s: std::borrow::Cow<str> = if s.contains('：') { s.replace('：', ":").into() } else { s.into() };
    let found = names.iter().find(|(n, _)| s.starts_with(n) && s.len() > n.len()).map(|(_, k)| *k);
    found.or_else(|| MORE.iter().chain([("Тема:", "subject")].iter()).find(|(n, _)| s.starts_with(n) && s.len() > n.len()).map(|(_, k)| *k))
}

/// "09:14": a time, as an attribution's date has.
fn has_time(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    c.windows(4).any(|w| w[0].is_ascii_digit() && w[1] == ':' && w[2].is_ascii_digit() && w[3].is_ascii_digit())
}

/// A header line's date holds a year ("Monday, March 2, 2026 9:14 AM", "2026年3月2日"): a person's
/// own "Sent: by train at 9:14" isn't a header.
fn has_year(s: &str) -> bool {
    let d: Vec<char> = s.chars().collect();
    d.windows(4).enumerate().any(|(k, w)| {
        w.iter().all(char::is_ascii_digit) && matches!((w[0], w[1]), ('1', '9') | ('2', '0')) && d.get(k + 4).is_none_or(|c| !c.is_ascii_digit()) && (k == 0 || !d[k - 1].is_ascii_digit())
    })
}

fn separator(s: &str) -> bool {
    let s = s.trim();
    (s.len() >= 10 && s.chars().all(|c| c == '_' || c == '-')) || s.eq_ignore_ascii_case("-----Original Message-----") || s.eq_ignore_ascii_case("----- Original Message -----")
}

fn forward_marker(s: &str) -> bool {
    let l = s.trim().to_lowercase();
    (l.contains("forwarded message") && l.starts_with('-')) || l == "begin forwarded message:"
}

/// An Outlook-style header over quoted history at line i: "From: …" with a date and a subject
/// or recipient within the next few lines. Where the history starts (a separator just above).
fn outlook(ls: &[Line], i: usize) -> Option<usize> {
    let l = &ls[i];
    // From first (Outlook), or the date first (GMX and web.de: "Gesendet:", then "Von:").
    let first = header_field(l.t());
    if l.level != 0 || !(first == Some("from") || (first == Some("date") && has_year(l.t()))) {
        return None;
    }
    // A forward's headers are the forwarded message's, not history.
    if (i.saturating_sub(3)..i).any(|j| forward_marker(&ls[j].text)) {
        return None;
    }
    let mut date = first == Some("date");
    let mut from = first == Some("from");
    let mut other = false;
    let mut address = l.t().contains('@');
    for x in ls.iter().skip(i + 1).take(6).filter(|x| !x.blank()) {
        address |= header_field(x.t()).is_some() && x.t().contains('@');
        match header_field(x.t()) {
            Some("date") if has_year(x.t()) => date = true,
            Some("date") => return None,
            Some("from") => from = true,
            Some("to" | "subject" | "cc") => other = true,
            _ => break,
        }
    }
    if !(date && other && from) {
        return None;
    }
    let mut start = i;
    for j in (i.saturating_sub(2)..i).rev() {
        if separator(&ls[j].text) {
            start = j;
            break;
        }
        if !ls[j].blank() {
            break;
        }
    }
    // A block that starts with its date (GMX) is history only with an address in it or a rule
    // above: a letter's own "Datum: / Von: / An: / Betreff:" isn't.
    if first == Some("date") && start == i && !address {
        return None;
    }
    Some(start)
}

const NOTICES: [&str; 14] = [
    "confidential",
    "this email and any",
    "this e-mail and any",
    "this message and any",
    "this email is confidential",
    "this message is confidential",
    "the information contained in this",
    "the information in this",
    "if you are not the intended recipient",
    "disclaimer",
    "important notice",
    "privileged and confidential",
    "this communication",
    "notice: this",
];

/// Lines in range as blocks, a block per quote level, blank runs kept as one paragraph break.
fn blocks(ls: &[Line], range: Range<usize>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut i = range.start;
    while i < range.end {
        let l = &ls[i];
        if l.blank() {
            i += 1;
            continue;
        }
        // A forwarded message's headers, as written: the marker line and each field (From,
        // Date, Subject, To…) on its own line, a quiet block. Nothing condensed or dropped:
        // what was forwarded, from whom, when and to whom is often why it was forwarded.
        if forward_marker(&l.text) {
            let mut j = i + 1;
            let mut lines = vec![l.t().to_owned()];
            let mut from = false;
            while j < range.end && (header_field(ls[j].t()).is_some() || (ls[j].blank() && j == i + 1)) {
                let t = ls[j].t();
                if !t.is_empty() {
                    from |= header_field(t) == Some("from");
                    lines.push(t.to_owned());
                }
                j += 1;
            }
            if from {
                out.push(Block { level: l.level, kind: Kind::Forward, text: lines.join("\n") });
                i = j;
                continue;
            }
        }
        let span = attribution(ls, i).filter(|&s| i + s <= range.end);
        let quoted_attribution = l.level > 0 && wrote(l.t()) && has_digit(l.t());
        let (kind, take) = match span {
            Some(s) => (Kind::Attribution, s),
            None if quoted_attribution => (Kind::Attribution, 1),
            None => (Kind::Text, 1),
        };
        let text = if kind == Kind::Attribution { (i..i + take).map(|j| ls[j].t()).collect::<Vec<_>>().join(" ") } else { ls[i].text.clone() };
        match out.last_mut() {
            Some(b) if b.level == l.level && b.kind == Kind::Text && kind == Kind::Text => {
                // A blank line before this one is a paragraph break; a soft line break
                // (format=flowed) joins the lines.
                let br = if i > range.start && ls[i - 1].blank() {
                    "\n\n"
                } else if i > range.start && ls[i - 1].soft && ls[i - 1].level == l.level {
                    " "
                } else {
                    "\n"
                };
                b.text.push_str(br);
                b.text.push_str(&text);
            }
            _ => out.push(Block { level: l.level, kind, text }),
        }
        i += take;
    }
    out.into_iter().flat_map(refine).collect()
}

/// A text block's paragraphs, each as it should be set: a table or diagram as fixed-width
/// lines of its own, a hard-wrapped paragraph (lines cut at 60 to 80 characters by the sender's
/// program) joined into one, anything else as written.
fn refine(b: Block) -> Vec<Block> {
    if b.kind != Kind::Text {
        return vec![b];
    }
    let mut out: Vec<Block> = Vec::new();
    for para in b.text.split("\n\n") {
        let lines: Vec<&str> = para.split('\n').collect();
        if preformatted(&lines) {
            let text = lines.iter().map(|l| expand_tabs(l)).collect::<Vec<_>>().join("\n");
            out.push(Block { level: b.level, kind: Kind::Pre, text });
            continue;
        }
        let text = if hard_wrapped(&lines) { lines.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ") } else { lines.iter().map(|l| l.replace('\t', "    ")).collect::<Vec<_>>().join("\n") };
        match out.last_mut() {
            Some(last) if last.kind == Kind::Text => {
                last.text.push_str("\n\n");
                last.text.push_str(&text);
            }
            _ => out.push(Block { level: b.level, kind: Kind::Text, text }),
        }
    }
    out
}

/// Tabs to the next of every eighth column, as a terminal sets them.
fn expand_tabs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut col = 0;
    for c in line.chars() {
        if c == '\t' {
            let n = 8 - col % 8;
            out.extend(std::iter::repeat_n(' ', n));
            col += n;
        } else {
            out.push(c);
            col += 1;
        }
    }
    out
}

/// Lines whose spacing carries meaning: box-drawing characters, an ASCII table's borders, tabs
/// or runs of spaces lining up columns over several lines, or an indented block of code.
fn preformatted(lines: &[&str]) -> bool {
    if lines.len() < 2 {
        return false;
    }
    let boxy = |c: char| ('\u{2500}'..='\u{259f}').contains(&c);
    if lines.iter().filter(|l| l.chars().any(boxy)).count() >= 2 {
        return true;
    }
    let border = |l: &&&str| {
        let t = l.trim();
        t.len() >= 3 && (t.starts_with('|') || t.starts_with('+')) && (t.ends_with('|') || t.ends_with('+'))
    };
    if lines.iter().filter(border).count() >= 2 {
        return true;
    }
    // Tabs after the start of a line, on two lines or more: columns.
    if lines.iter().filter(|l| l.trim_start().contains('\t')).count() >= 2 {
        return true;
    }
    // Runs of two or more spaces inside lines that end at the same column on two lines or more.
    let mut stops: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for l in lines {
        let e = expand_tabs(l);
        let chars: Vec<char> = e.chars().collect();
        let start = chars.iter().position(|c| !c.is_whitespace()).unwrap_or(chars.len());
        let mut k = start;
        let mut seen = std::collections::HashSet::new();
        while k < chars.len() {
            if chars[k] == ' ' && chars.get(k + 1) == Some(&' ') {
                let mut j = k;
                while j < chars.len() && chars[j] == ' ' {
                    j += 1;
                }
                if j < chars.len() && seen.insert(j) {
                    *stops.entry(j).or_default() += 1;
                }
                k = j;
            } else {
                k += 1;
            }
        }
    }
    if stops.values().any(|&n| n >= 2) && lines.len() >= 2 {
        return true;
    }
    // Three or more lines all indented four spaces or more: code.
    lines.len() >= 3 && lines.iter().all(|l| l.starts_with("    ") || l.starts_with('\t'))
}

/// A paragraph a sender's program cut into lines of 60 to 80 characters: every line but the
/// last that long, none starting like a list item or indented.
fn hard_wrapped(lines: &[&str]) -> bool {
    if lines.len() < 2 {
        return false;
    }
    let listy = |l: &str| {
        let t = l.trim_start();
        l.starts_with([' ', '\t']) || t.starts_with(['-', '*', '•', '>', '|']) || t.split_once(['.', ')']).is_some_and(|(n, _)| !n.is_empty() && n.len() <= 3 && n.chars().all(|c| c.is_ascii_digit()))
    };
    let n = lines.len();
    lines[..n - 1].iter().all(|l| (55..=80).contains(&l.chars().count())) && lines[n - 1].chars().count() <= 80 && !lines.iter().any(|l| listy(l))
}

/// Keeps a code-like token (an address, a URL, a timestamp, a phone number, a path) whole on
/// its line: a word joiner after each hyphen, dot, slash and the like inside it, so a line never
/// ends at "2026-11-" or "name@my-". A token too long for any line instead gets break chances
/// after its slashes, question marks, ampersands and equals signs (and the text wraps anywhere as
/// a last resort). `line` is how many characters fit a line. Link ranges move with the text.
pub fn keep_tokens(text: &str, links: &mut [(Range<usize>, String)], line: usize) -> String {
    const JOIN: char = '\u{2060}';
    const BREAK: char = '\u{200b}';
    let mut out = String::with_capacity(text.len() + 16);
    // New position of every old byte position.
    let mut map = vec![0usize; text.len() + 1];
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < text.len() {
        if bytes[i].is_ascii_whitespace() || text[i..].starts_with(char::is_whitespace) {
            let c = text[i..].chars().next().unwrap_or(' ');
            for k in 0..c.len_utf8() {
                map[i + k] = out.len();
            }
            out.push(c);
            i += c.len_utf8();
            continue;
        }
        let end = text[i..].find(char::is_whitespace).map_or(text.len(), |e| i + e);
        let token = &text[i..end];
        let chars = token.chars().count();
        let code = code_like(token);
        let mut j = i;
        for (n, c) in token.chars().enumerate() {
            for k in 0..c.len_utf8() {
                map[j + k] = out.len();
            }
            out.push(c);
            j += c.len_utf8();
            let inside = n + 1 < chars;
            if !inside || !code {
                continue;
            }
            if chars <= line {
                if matches!(c, '-' | '.' | '/' | ':' | '@' | '?' | '=' | '&' | '_' | '+' | '#' | '~' | ',') {
                    out.push(JOIN);
                }
            } else if matches!(c, '/' | '?' | '&' | '=') {
                out.push(BREAK);
            }
        }
        i = end;
    }
    map[text.len()] = out.len();
    for (r, _) in links.iter_mut() {
        *r = map[r.start.min(text.len())]..map[r.end.min(text.len())];
    }
    out
}

/// A token that isn't a word: it has an @, a scheme, a path, digits joined by punctuation
/// (dates, times, phone numbers, versions), an underscore, or two dots or more (a host name).
fn code_like(t: &str) -> bool {
    let digits = t.chars().any(|c| c.is_ascii_digit());
    let joined = |p: char| t.char_indices().any(|(k, c)| c == p && k > 0 && t[..k].chars().last().is_some_and(char::is_alphanumeric) && t[k + 1..].chars().next().is_some_and(char::is_alphanumeric));
    t.contains('@') || t.contains("://") || t.starts_with("www.") || t.contains('_') || joined('/') || t.matches('.').count() >= 2 || (digits && (joined('-') || joined(':') || joined('.') || joined('/')))
}

fn letters(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Reads a message's text: what shows and what folds.
pub fn split(text: &str) -> Split {
    let mut ls = lines(text);
    // Link references at the end ("[1]: https://…") stay as written: their URLs are links where
    // they stand.
    while ls.last().is_some_and(Line::blank) {
        ls.pop();
    }
    let refs = Vec::new();
    let n = ls.len();
    let authored_before = |at: usize| ls[..at].iter().any(|l| !l.blank() && l.level == 0);

    // The quoted history: the earliest of an attribution over the rest, an Outlook header, and
    // a trailing run of quoted lines.
    let mut history: Option<usize> = None;
    let mut i = 0;
    while i < n && history.is_none() {
        if let Some(span) = attribution(&ls, i) {
            let after = &ls[i + span..];
            let quoted = after.iter().any(|l| l.level > 0);
            // The person's own text set between the quoted lines (an answer under each
            // question) keeps the quote in place.
            // (A rule like "---" between quoted lines isn't anyone's text.)
            let interleaved = quoted && after.iter().enumerate().any(|(k, l)| l.level == 0 && l.text.chars().any(char::is_alphanumeric) && (k == 0 || after[k - 1].blank()) && after[..k].iter().any(|x| x.level > 0));
            if after.iter().any(|l| !l.blank()) && !interleaved {
                history = Some(i);
            }
        } else if let Some(at) = outlook(&ls, i) {
            history = Some(at);
        } else if separator(&ls[i].text) && ls[i].t().to_lowercase().contains("original message") {
            history = Some(i);
        }
        i += 1;
    }
    // A trailing run where every line is quoted, with the attribution just over it.
    let mut tail = n;
    while tail > 0 && (ls[tail - 1].blank() || ls[tail - 1].level > 0) {
        tail -= 1;
    }
    while tail < n && ls[tail].blank() {
        tail += 1;
    }
    if tail < n && ls[tail..].iter().filter(|l| l.level > 0 && !l.blank()).count() >= 2 {
        let mut at = tail;
        let mut j = tail;
        while j > 0 && ls[j - 1].blank() {
            j -= 1;
        }
        for back in 1..=3 {
            if j < back {
                break;
            }
            let k = j - back;
            if attribution(&ls, k).is_some_and(|span| k + span == j) || (back == 1 && ls[k].level == 0 && wrote(ls[k].t())) {
                at = k;
                break;
            }
        }
        history = Some(history.map_or(at, |h| h.min(at)));
    }
    let history = history.filter(|&h| authored_before(h) && ls[h..].iter().filter(|l| !l.blank()).count() >= 2);
    let end = history.unwrap_or(n);

    // A signature after "-- ", short, with the person's text above it.
    let signature = (0..end).rev().find(|&j| ls[j].level == 0 && ls[j].text.trim_end() == "--").filter(|&j| {
        let below = &ls[j + 1..end];
        let lines = below.iter().filter(|l| !l.blank()).count();
        (1..=15).contains(&lines) && below.iter().all(|l| l.text.chars().count() <= 120) && authored_before(j)
    });
    // A legal notice: the last paragraph, long, opening like one.
    let mut p = signature.unwrap_or(end);
    while p > 0 && ls[p - 1].blank() {
        p -= 1;
    }
    let last = p;
    while p > 0 && !ls[p - 1].blank() && ls[p - 1].level == 0 {
        p -= 1;
    }
    let paragraph: String = ls[p..last].iter().map(Line::t).collect::<Vec<_>>().join(" ");
    let opening = paragraph.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let notice = (last > p && paragraph.len() >= 140 && NOTICES.iter().any(|x| opening.starts_with(x)) && authored_before(p)).then(|| {
        // A rule just above it goes with it.
        let mut q = p;
        while q > 0 && ls[q - 1].blank() {
            q -= 1;
        }
        if q > 0 && separator(&ls[q - 1].text) { q - 1 } else { p }
    });

    let fold = if history.is_some() {
        Some(Fold::Quote)
    } else if signature.is_some() {
        Some(Fold::Signature)
    } else if notice.is_some() {
        Some(Fold::Notice)
    } else {
        None
    };
    let cut = [history, signature, notice].into_iter().flatten().min().unwrap_or(n);
    let own = letters(&ls[..end].iter().map(Line::t).collect::<Vec<_>>().join(" "));
    let history_at = history.map_or(0, |h| blocks(&ls, cut..h).len());
    Split { shown: blocks(&ls, 0..cut), fold, folded: blocks(&ls, cut..n), refs, own, history_at }
}

/// A run of text with the ranges that are links, and where each goes.
pub struct Linked {
    pub text: String,
    pub links: Vec<(Range<usize>, String)>,
}

fn url_end(s: &str) -> usize {
    let mut end = s.find(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == '"').unwrap_or(s.len());
    // Trailing punctuation belongs to the sentence; a closing bracket only when it opened in it.
    loop {
        let t = &s[..end];
        let Some(c) = t.chars().last() else { break };
        let unopened = |o: char, cl: char| t.matches(o).count() < t.matches(cl).count();
        if ".,;:!?'*".contains(c) || (c == ')' && unopened('(', ')')) || (c == ']' && unopened('[', ']')) {
            end -= c.len_utf8();
        } else {
            break;
        }
    }
    end
}

/// An email address around the "@" at byte at.
fn email_at(s: &str, at: usize) -> Option<Range<usize>> {
    let b = s.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || b"._%+-".contains(&c);
    let mut a = at;
    while a > 0 && word(b[a - 1]) {
        a -= 1;
    }
    let mut z = at + 1;
    while z < b.len() && (b[z].is_ascii_alphanumeric() || b"-.".contains(&b[z])) {
        z += 1;
    }
    while z > at + 1 && b[z - 1] == b'.' {
        z -= 1;
    }
    let domain = &s[at + 1..z];
    (a < at && domain.contains('.') && !domain.starts_with('.')).then_some(a..z)
}

/// Finds the links in plain text: "[label](https://…)" and "[label][1]" from an HTML
/// converter (shown as their label), bare web addresses, and email addresses ("name@x.com
/// (mailto:name@x.com)" loses the repeat).
pub fn linkify(s: &str, refs: &[(String, String)]) -> Linked {
    let mut text = String::with_capacity(s.len());
    let mut links = Vec::new();
    let mut i = 0;
    let b = s.as_bytes();
    while i < s.len() {
        let rest = &s[i..];
        // Only what can't change the text if it's wrong: bare addresses (an angle-bracketed one
        // keeps its brackets as written). "[label](url)" and "[1]" references stay as the sender
        // wrote them; their URLs are links where they stand.
        let _ = refs;
        if (rest.starts_with("https://") || rest.starts_with("http://") || rest.starts_with("www.")) && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) {
            let end = url_end(rest);
            if end > 8 {
                let url = &rest[..end];
                let at = text.len();
                text.push_str(url);
                let target = if url.starts_with("www.") { format!("https://{url}") } else { url.to_owned() };
                links.push((at..text.len(), target));
                i += end;
                continue;
            }
        }
        if b[i] == b'@'
            && let Some(r) = email_at(s, i)
            && text.ends_with(&s[r.start..i])
            && !links.last().is_some_and(|(l, _): &(Range<usize>, String)| l.end > text.len() - (i - r.start))
        {
            // The address's local part is already in the text: link from there.
            let at = text.len() - (i - r.start);
            text.push_str(&s[i..r.end]);
            let address = s[r.start..r.end].to_owned();
            links.push((at..text.len(), format!("mailto:{address}")));
            i = r.end;
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        text.push(c);
        i += c.len_utf8();
    }
    Linked { text, links }
}

/// Cuts a reply's HTML where its mail program marked the quoted history (docs/html.md section
/// 11: Gmail, Apple Mail, Outlook in its three forms, Thunderbird, Yahoo, Proton, Fastmail,
/// Samsung, Spark, Zoho, GMX), with the attribution line over it ("On …, X wrote:"): the HTML up
/// to there, or None when there's no mark or the cut could lose the person's own words. With the
/// same message's text (`split`) showing quoted history, the HTML before the cut must end with
/// the person's text; without it, nothing but a line of signature may follow a quote that has an
/// end (an answer under the quote keeps the message whole).
pub fn trim_html(html: &[u8], split: Option<&Split>) -> Option<Vec<u8>> {
    // When the plain text already says there's no quoted history, skip the full HTML lowercase scan.
    if split.is_some_and(|sp| !sp.history() || sp.own.chars().count() < 2) {
        return None;
    }
    let s = std::str::from_utf8(html).ok()?;
    let lower = s.to_ascii_lowercase();
    let (mut cut, to_end) = quote_mark(&lower)?;
    let mark = cut;
    // The wrapper's end (and of the quotes right after it: iPhone Mail sends its attribution and
    // the quote as two), before the attribution moves the cut up.
    let mut end = if to_end { None } else { element_end(&lower, cut) };
    while let Some(e) = end {
        let rest = &lower[e..];
        let gap = rest.len() - rest.trim_start_matches(|c: char| c.is_whitespace()).len();
        let mut at = e + gap;
        // Over closing tags and breaks.
        while lower[at..].starts_with("</") || lower[at..].starts_with("<br") {
            at += lower[at..].find('>').map_or(lower.len() - at, |x| x + 1);
            at += lower[at..].len() - lower[at..].trim_start().len();
        }
        if lower[at..].starts_with("<blockquote") {
            end = element_end(&lower, at);
        } else {
            break;
        }
    }
    cut = climb(&lower, cut);
    cut = attribution_start(s, &lower, cut);
    // The text says there's no quoted history (a forward is the message itself): nothing goes.
    if split.is_some_and(|sp| !sp.history() || sp.own.chars().count() < 2) {
        return None;
    }
    let head: String = visible_text(&s[cut..s.floor_char_boundary(s.len().min(cut + 600))]).to_lowercase();
    if head.contains("forwarded message") {
        return None;
    }
    // Answers written inside the quote (Gmail's inline replies: the person's lines between the
    // quoted parts, inside its wrapper but outside every blockquote): the message stays whole.
    if let Some(end) = end
        && answers_inside(&lower, s, mark, end)
    {
        return None;
    }
    let kept = trim_end(&s[..cut]);
    let html_own: Vec<char> = letters(&visible_text(kept)).chars().collect();
    if html_own.len() < 2 {
        return None;
    }
    match split {
        // The text agrees: the HTML before the cut holds the person's text and ends with it.
        Some(sp) => {
            let own: Vec<char> = sp.own.chars().collect();
            let tail: String = own[own.len().saturating_sub(24)..].iter().collect();
            let html_tail: String = html_own[html_own.len().saturating_sub(240)..].iter().collect();
            if html_own.len() < own.len() / 2 || !html_tail.contains(&tail) {
                return None;
            }
        }
        // No text to agree with: only a quote with an end, and nothing at all after it (an
        // answer under the quote, however short, keeps the message whole). A mark that runs to
        // the end of the message can't show there's no answer inside it: no fold.
        None => {
            let Some(end) = end.filter(|_| !to_end) else { return None };
            if !letters(&visible_text(&s[end.min(s.len())..])).is_empty() {
                return None;
            }
        }
    }
    Some(kept.as_bytes().to_vec())
}

/// Whether the quoted region `mark..end` holds words outside its blockquotes after the first of
/// them (before it is the attribution, "On Mon, Sam wrote:").
fn answers_inside(lower: &str, s: &str, mark: usize, end: usize) -> bool {
    let end = end.min(s.len());
    // Yahoo's and GMX's wrappers hold the old message itself, with no blockquote of their own:
    // a blockquote inside is the old message's quote, and words after it are the old message's.
    let opener = &lower[mark..lower[mark..].find('>').map_or(end, |i| mark + i)];
    if opener.contains("yahoo_quoted") || opener.contains("quoted-content") {
        return false;
    }
    let Some(first) = lower[mark..end].find("<blockquote").map(|i| mark + i) else { return false };
    let mut outside = String::new();
    let mut at = first;
    while at < end {
        match lower[at..end].find("<blockquote").map(|i| at + i) {
            Some(q) => {
                outside.push_str(&s[at..q]);
                at = element_end(lower, q).unwrap_or(end).max(q + 1);
            }
            None => {
                outside.push_str(&s[at..end]);
                break;
            }
        }
    }
    !letters(&visible_text(&outside)).is_empty()
}

/// The earliest quote mark: where its element starts, and whether the quoted history runs to the
/// end of the message (Outlook's and Samsung's headers have no wrapper) rather than to the end of
/// a wrapping element.
fn quote_mark(lower: &str) -> Option<(usize, bool)> {
    // (pattern, runs to the end)
    const MARKS: [(&str, bool); 16] = [
        ("class=\"gmail_quote", false),
        ("<blockquote type=\"cite\"", false),
        ("class=\"moz-cite-prefix\"", false),
        ("id=\"appendonsend\"", true),
        ("id=\"divrplyfwdmsg\"", true),
        ("id=\"mail-editor-reference-message-container\"", true),
        ("yahoo_quoted", false),
        ("class=\"protonmail_quote", false),
        ("<blockquote id=\"qt\"", false),
        ("<div id=\"qt\"", false),
        ("name=\"messagereplysection\"", false),
        ("class=\"zmail_extra_hr\"", true),
        ("class=\"zmail_extra\"", false),
        ("class=\"outlookmessageheader\"", true),
        ("id=\"stopspelling\"", true),
        ("name=\"quoted-content\"", false),
    ];
    let mut best: Option<(usize, bool)> = None;
    let mut consider = |at: usize, to_end: bool| {
        if best.is_none_or(|(b, _)| at < b) {
            best = Some((at, to_end));
        }
    };
    for (m, to_end) in MARKS {
        if let Some(at) = lower.find(m)
            && let Some(start) = lower[..at + 1].rfind('<')
        {
            // GMX: the left-bordered box around the quote and its Gesendet/Von lines.
            let start = if m == "name=\"quoted-content\"" { bordered_box(lower, start).unwrap_or(start) } else { start };
            consider(start, to_end);
        }
    }
    // Outlook's plain "-----Original Message-----" line, to the end.
    if let Some(at) = lower.find("-----original message-----")
        && let Some(start) = lower[..at].rfind('<')
    {
        consider(start, true);
    }
    // Outlook for Windows and Mac: everything after a box with a top rule in its colours.
    for colour in ["#e1e1e1", "#b5c4df"] {
        let mut from = 0;
        while let Some(at) = lower[from..].find(colour).map(|i| from + i) {
            if let Some(start) = lower[..at].rfind('<')
                && lower[start..at].starts_with("<div")
                && lower[start..at].contains("border-top")
                && !lower[start..at].contains('>')
            {
                consider(start, true);
                break;
            }
            from = at + colour.len();
        }
    }
    // Samsung Email, and others that write the line: "-------- Original message --------".
    if let Some(at) = lower.find("-------- original message --------")
        && let Some(start) = lower[..at].rfind('<')
    {
        consider(start, true);
    }
    best
}

/// The nearest box around `at` (up to four boxes up) whose own tag draws a left border.
fn bordered_box(lower: &str, at: usize) -> Option<usize> {
    let mut end = at;
    for _ in 0..4 {
        let d = lower[..end].rfind("<div")?;
        let tag = &lower[d..d + lower[d..].find('>')?];
        if tag.contains("border-left") {
            return Some(d);
        }
        end = d;
    }
    None
}

/// Up over opening tags with nothing between them and the cut (the boxes a quote's wrapper sits
/// in), so nothing empty of the quote's is left at the end of what shows.
fn climb(lower: &str, mut cut: usize) -> usize {
    loop {
        let before = lower[..cut].trim_end();
        if !before.ends_with('>') {
            return cut;
        }
        let Some(open) = before.rfind('<') else { return cut };
        let tag = &before[open..];
        let name: String = tag[1..].chars().take_while(char::is_ascii_alphanumeric).collect();
        if tag.starts_with("</") || !matches!(name.as_str(), "div" | "span" | "font" | "p") {
            return cut;
        }
        cut = open;
    }
}

/// The attribution just above the cut, if there is one: a line "On Tue, …, Robin wrote:" ("---- On
/// … wrote ---"), or a header block a mail program writes over its quote with no mark ("From:"
/// through "Subject:", perhaps under "Replying to …"): the cut moves up to its start.
fn attribution_start(s: &str, lower: &str, cut: usize) -> usize {
    let before = &lower[..cut];
    let mut at = cut;
    let mut best = cut;
    let (mut from, mut subject) = (false, false);
    for _ in 0..12 {
        let Some(b) = ["<div", "<p", "<br", "<span", "<tr"].iter().filter_map(|t| before[..at].rfind(t)).max() else { break };
        let text = visible_text(&s[b..at]);
        at = b;
        let t = text.trim().trim_end_matches(['-', ' ']).trim();
        if t.is_empty() {
            continue;
        }
        let l = t.to_lowercase();
        if wrote(t) || (l.ends_with("wrote") && has_digit(t)) {
            return climb(lower, at);
        }
        let field = ["from:", "to:", "cc:", "date:", "sent:", "subject:"].iter().find(|f| l.starts_with(**f));
        match field {
            Some(f) => {
                from |= *f == "from:";
                subject |= *f == "subject:";
                if from && subject {
                    best = at;
                }
            }
            None if from && subject && l.starts_with("replying to") => best = at,
            None => break,
        }
    }
    if best < cut { climb(lower, best) } else { cut }
}

/// Where the element starting at `start` ends (after its closing tag), counting nested ones of
/// the same name.
fn element_end(lower: &str, start: usize) -> Option<usize> {
    let name: String = lower[start + 1..].chars().take_while(char::is_ascii_alphanumeric).collect();
    if name.is_empty() {
        return None;
    }
    let open = format!("<{name}");
    let close = format!("</{name}");
    let mut depth = 0i32;
    let mut i = start;
    while i < lower.len() {
        let rest = &lower[i..];
        if rest.starts_with(&close) {
            depth -= 1;
            if depth == 0 {
                return Some(i + rest.find('>').map_or(rest.len(), |e| e + 1));
            }
            i += close.len();
        } else if rest.starts_with(&open) && rest[open.len()..].starts_with([' ', '>', '\t', '\n', '\r', '/']) {
            depth += 1;
            i += open.len();
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    None
}

/// HTML without the empty lines and spaces it ends with (the breaks a mail program leaves
/// before its quote), so nothing blank sits between the text and what folds.
fn trim_end(html: &str) -> &str {
    let mut s = html;
    loop {
        let before = s.len();
        s = s.trim_end();
        let lower = s.to_ascii_lowercase();
        if lower.ends_with("&nbsp;") {
            s = &s[..s.len() - 6];
        } else if lower.ends_with('>')
            && let Some(open) = lower.rfind('<')
        {
            let tag = &lower[open..];
            let name: String = tag.trim_start_matches(['<', '/']).chars().take_while(char::is_ascii_alphanumeric).collect();
            let closing = tag.starts_with("</");
            // A break, or an opening tag nothing follows.
            if name == "br" || (!closing && matches!(name.as_str(), "div" | "p" | "span" | "font" | "b" | "i")) {
                s = &s[..open];
            } else if closing && matches!(name.as_str(), "div" | "p" | "span" | "font") {
                // An element with nothing in it: its opening tag right before.
                let inner = &lower[..open];
                match inner.rfind('<') {
                    Some(o) if inner[o..].starts_with(&format!("<{name}")) && inner[o..].ends_with('>') => s = &s[..o],
                    _ => break,
                }
            } else {
                break;
            }
        }
        if s.len() == before {
            break;
        }
    }
    s
}

/// The text of some HTML, roughly: tags, styles, scripts and entities gone.
/// What the conversation's earlier messages said, to check a fold against (`Known::new` once
/// per check): each line as letters and digits, and all of it as one string.
pub struct Known {
    all: String,
    lines: std::collections::HashSet<String>,
}

impl Known {
    /// From the earlier messages' text and visible HTML text.
    pub fn new(earlier: &str) -> Known {
        let lines = earlier.lines().map(|l| norm(l.trim().trim_start_matches(['>', ' ']))).filter(|l| !l.is_empty()).collect();
        Known { all: norm(earlier), lines }
    }

    /// A line of the history: a short one must be a whole earlier line ("OK", "Yes, Friday" are
    /// in any long text) or, joined with the line before or after it, in the earlier text (the
    /// last words of a paragraph wrapped at another place); a longer one anywhere in it.
    fn holds(&self, line: &str, before: Option<&str>, after: Option<&str>) -> bool {
        let own = norm(line);
        if own.is_empty() || self.lines.contains(&own) {
            return true;
        }
        if own.chars().count() >= 20 {
            return self.all.contains(&own);
        }
        let joined = |a: &str, b: &str| {
            let (a, b) = (norm(a), norm(b));
            a.chars().count() + b.chars().count() >= 20 && self.all.contains(&format!("{a}{b}"))
        };
        before.is_some_and(|b| joined(b, line)) || after.is_some_and(|a| joined(line, a))
    }
}

/// A line as letters and digits, any case, without what Outlook adds to the history it quotes
/// (`<mailto:…>`, `<https://…>`, `[cid:image001.png@…]`).
fn norm(line: &str) -> String {
    let mut s = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find(['<', '[']) {
        s.push_str(&rest[..i]);
        let tail = &rest[i..];
        let lower = tail[..tail.floor_char_boundary(8)].to_ascii_lowercase();
        let close = if tail.starts_with('<') { '>' } else { ']' };
        if (lower.starts_with("<mailto:") || lower.starts_with("<http") || lower.starts_with("[cid:"))
            && let Some(e) = tail.find(close)
        {
            rest = &tail[e + 1..];
        } else {
            s.push_str(&tail[..1]);
            rest = &tail[1..];
        }
    }
    s.push_str(rest);
    letters(&s).to_lowercase()
}

/// Whether the history a fold would hide is history: every line of it with words is in what the
/// conversation's earlier messages said (`known`), past the header lines at its top. A line
/// that isn't (an answer typed between the quoted lines, the person's own words under a block
/// that looks like a header) keeps the message whole.
pub fn history_in(folded: &[Block], known: &Known) -> bool {
    let lines = folded.iter().filter(|b| matches!(b.kind, Kind::Text | Kind::Pre | Kind::Attribution | Kind::Forward)).flat_map(|b| b.text.lines());
    lines_known(lines, known)
}

/// `history_in` for an HTML cut: the visible lines of what `full` loses in `shown`.
pub fn cut_history_in(full: &[u8], shown: &[u8], known: &Known) -> bool {
    let at = full.iter().zip(shown).take_while(|(a, b)| a == b).count();
    let Ok(f) = std::str::from_utf8(full) else { return true };
    let lines = visible_lines(&f[f.floor_char_boundary(at)..]);
    lines_known(lines.iter().map(String::as_str), known)
}

fn lines_known<'a>(lines: impl Iterator<Item = &'a str>, known: &Known) -> bool {
    let ls: Vec<&str> = lines.map(|l| l.trim().trim_start_matches(['>', ' ']).trim()).filter(|t| !t.is_empty()).collect();
    for (k, t) in ls.iter().enumerate() {
        // The block's own header and attribution, at its top: the earlier message never said them.
        let header = k < 8 && (separator(t) || forward_marker(t) || wrote(t) || header_field(t).is_some_and(|f| f != "date" || has_year(t)));
        if !header && !known.holds(t, k.checked_sub(1).map(|j| ls[j]), ls.get(k + 1).copied()) {
            return false;
        }
    }
    true
}

/// An HTML fragment's visible text, a line per block (paragraphs, divisions, breaks, rows).
fn visible_lines(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut out = String::new();
    let mut i = 0;
    while i < html.len() {
        let rest = &lower[i..];
        if rest.starts_with('<') {
            for skip in ["<style", "<script", "<head", "<title"] {
                if rest.starts_with(skip)
                    && let Some(e) = rest.find(&format!("</{}", &skip[1..]))
                {
                    i += e;
                    break;
                }
            }
            let block = ["<p", "</p", "<div", "</div", "<br", "<li", "<tr", "</tr", "<blockquote", "</blockquote", "<hr", "<h1", "<h2", "<h3", "</h"].iter().any(|t| lower[i..].starts_with(t));
            match lower[i..].find('>') {
                Some(e) => i += e + 1,
                None => break,
            }
            out.push(if block { '\n' } else { ' ' });
            continue;
        }
        if rest.starts_with('&')
            && let Some(e) = rest[..rest.floor_char_boundary(10)].find(';')
        {
            i += e + 1;
            out.push(' ');
            continue;
        }
        let c = html[i..].chars().next().unwrap_or(' ');
        out.push(c);
        i += c.len_utf8();
    }
    out.lines().map(str::to_owned).collect()
}

/// An HTML page's visible text, a line per block (for comparing what's quoted with what was sent).
pub fn html_text_lines(html: &[u8]) -> String {
    visible_lines(&String::from_utf8_lossy(html)).join("\n")
}

fn visible_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::new();
    let mut i = 0;
    while i < html.len() {
        let rest = &lower[i..];
        if rest.starts_with('<') {
            for skip in ["<style", "<script", "<head", "<title"] {
                if rest.starts_with(skip)
                    && let Some(e) = rest.find(&format!("</{}", &skip[1..]))
                {
                    i += e;
                    break;
                }
            }
            match lower[i..].find('>') {
                Some(e) => i += e + 1,
                None => break,
            }
            out.push(' ');
            continue;
        }
        if rest.starts_with('&')
            && let Some(e) = rest[..rest.floor_char_boundary(10)].find(';')
        {
            i += e + 1;
            out.push(' ');
            continue;
        }
        let c = html[i..].chars().next().unwrap_or(' ');
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// Strike-through that was never meant: an `<s>`, `<strike>` or `<del>` that never closes, or
/// one whose tag appears as written in the message's own text part (a help dump's "<s>" for
/// seconds, sent unescaped in the HTML; a code host's sanitiser then closes it at the
/// paragraph's end), is the sender's text, not markup: a parser would strike every line after
/// it, and a reader would believe the sender struck them. Such an opener is shown as written and
/// its closer dropped. Every other strike stays markup, however long or wherever its source
/// lines break (Word's HTML breaks lines inside tags).
fn has_strike_tag(html: &[u8]) -> bool {
    let mut i = 0;
    let n = html.len();
    while i + 2 < n {
        if html[i] == b'<' {
            let mut j = i + 1;
            if html[j] == b'/' {
                j += 1;
            }
            if j < n {
                let c = html[j].to_ascii_lowercase();
                if c == b's' {
                    if j + 1 < n && matches!(html[j + 1], b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/') {
                        return true;
                    }
                    if j + 6 < n && html[j..j + 6].eq_ignore_ascii_case(b"strike") && matches!(html[j + 6], b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/') {
                        return true;
                    }
                } else if c == b'd' && j + 3 < n && html[j..j + 3].eq_ignore_ascii_case(b"del") && matches!(html[j + 3], b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/') {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

pub fn literal_strikes<'a>(html: &'a [u8], text: Option<&str>) -> std::borrow::Cow<'a, [u8]> {
    if !has_strike_tag(html) {
        return std::borrow::Cow::Borrowed(html);
    }
    let lower = html.to_ascii_lowercase();
    let written = |name: &str| text.is_some_and(|t| t.to_ascii_lowercase().contains(&format!("<{name}>")));
    // (offset of '<', end of the tag, name, is opener) for each strike tag, in order.
    let mut tags: Vec<(usize, usize, &'static str, bool)> = Vec::new();
    for name in ["s", "strike", "del"] {
        for (pat, opener) in [(format!("<{name}"), true), (format!("</{name}"), false)] {
            let mut at = 0;
            while let Some(i) = find(&lower[at..], pat.as_bytes()).map(|i| at + i) {
                let after = lower.get(i + pat.len()).copied();
                if matches!(after, Some(b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/')) {
                    let end = find(&lower[i..], b">").map_or(lower.len(), |e| i + e + 1);
                    tags.push((i, end, name, opener));
                }
                at = i + pat.len();
            }
        }
    }
    tags.sort();
    let mut open: Vec<(usize, usize, &str)> = Vec::new();
    let mut literal: Vec<(usize, usize)> = Vec::new();
    let mut drop: Vec<(usize, usize)> = Vec::new();
    for (i, end, name, opener) in tags {
        if opener {
            open.push((i, end, name));
        } else if let Some(p) = open.iter().rposition(|(_, _, n)| *n == name) {
            let (oi, oend, _) = open.remove(p);
            // A bare opener the text part writes out: the sender's text.
            if oend - oi == name.len() + 2 && written(name) {
                literal.push((oi, oend));
                drop.push((i, end));
            }
        }
    }
    for (i, end, _) in open {
        literal.push((i, end));
    }
    if literal.is_empty() {
        return std::borrow::Cow::Borrowed(html);
    }
    let mut edits: Vec<(usize, usize, bool)> = literal.into_iter().map(|(a, b)| (a, b, true)).chain(drop.into_iter().map(|(a, b)| (a, b, false))).collect();
    edits.sort();
    let mut out = Vec::with_capacity(html.len() + edits.len() * 8);
    let mut last = 0;
    for (a, b, escape) in edits {
        if a < last {
            continue;
        }
        out.extend_from_slice(&html[last..a]);
        if escape {
            for &c in &html[a..b] {
                match c {
                    b'<' => out.extend_from_slice(b"&lt;"),
                    b'>' => out.extend_from_slice(b"&gt;"),
                    c => out.push(c),
                }
            }
        }
        last = b;
    }
    out.extend_from_slice(&html[last..]);
    std::borrow::Cow::Owned(out)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}
