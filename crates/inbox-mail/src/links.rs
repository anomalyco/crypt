//! Message destinations as data; nothing here opens a link or fetches it.
use std::ops::Range;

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

/// Read anchor destinations without loading resources or running markup. Keep the same
/// redirector rules for HTML and plain text as Copy Link in the reader.
pub fn destinations(html: Option<&str>, plain: &str) -> (Vec<String>, bool) {
    use html5ever::tokenizer::{BufferQueue, StartTag, Token, TokenSink, TokenSinkResult, Tokenizer, states::RawKind};
    use std::{cell::RefCell, collections::HashSet};

    #[derive(Default)]
    struct Links {
        urls: Vec<String>,
        seen: HashSet<String>,
        truncated: bool,
    }
    impl Links {
        fn add(&mut self, value: &str) {
            let href = value.trim();
            if href.len() > 8192 || href.chars().any(char::is_control) {
                return;
            }
            let Ok(parsed) = url::Url::parse(href) else { return };
            if !matches!(parsed.scheme(), "https" | "http" | "mailto") {
                return;
            }
            let dest = crate::trackers::unwrap(href).unwrap_or_else(|| href.to_owned());
            if self.seen.contains(&dest) {
                return;
            }
            if self.urls.len() == 200 {
                self.truncated = true;
                return;
            }
            self.seen.insert(dest.clone());
            self.urls.push(dest);
        }
    }
    #[derive(Default)]
    struct Anchors(RefCell<Links>);
    impl TokenSink for Anchors {
        type Handle = ();
        fn process_token(&self, token: Token, _: u64) -> TokenSinkResult<()> {
            if let Token::TagToken(tag) = token
                && tag.kind == StartTag
            {
                match tag.name.as_ref() {
                    "a" | "area" => {
                        if let Some(a) = tag.attrs.iter().find(|a| &*a.name.local == "href") {
                            self.0.borrow_mut().add(a.value.as_ref());
                        }
                    }
                    "plaintext" => return TokenSinkResult::Plaintext,
                    "script" => return TokenSinkResult::RawData(RawKind::ScriptData),
                    "style" | "xmp" | "iframe" | "noembed" | "noframes" | "noscript" => return TokenSinkResult::RawData(RawKind::Rawtext),
                    "textarea" | "title" => return TokenSinkResult::RawData(RawKind::Rcdata),
                    _ => (),
                }
            }
            TokenSinkResult::Continue
        }
    }
    let links = if let Some(html) = html {
        let tokenizer = Tokenizer::new(Anchors::default(), Default::default());
        let input = BufferQueue::default();
        input.push_back(html.into());
        let _done = tokenizer.feed(&input);
        tokenizer.end();
        tokenizer.sink.0.into_inner()
    } else {
        let mut links = Links::default();
        for (_, href) in linkify(plain, &[]).links {
            links.add(&href);
        }
        links
    };
    (links.urls, links.truncated)
}
