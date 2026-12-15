//! schema.org markup in a message's HTML, read as inert data: the text of JSON-LD blocks and
//! microdata items (itemscope, itemtype, itemprop). html5ever's tokenizer only: nothing is run,
//! fetched, laid out or built into a tree, and every count and size has a ceiling, so hostile
//! mail (docs/html.md section 10) costs at most a bounded scan.
use html5ever::tokenizer::{
    BufferQueue, EndTag, StartTag, Token, TokenSink, TokenSinkResult, Tokenizer, states::RawKind,
};
use std::cell::RefCell;

/// A JSON-LD block longer than this is dropped whole.
pub const MAX_BLOCK: usize = 64 * 1024;
/// At most this many JSON-LD blocks, and microdata items, per message.
pub const MAX_BLOCKS: usize = 8;
pub const MAX_ITEMS: usize = 64;
/// Elements deeper than this are read as if flat; a property's text keeps this many chars.
const MAX_DEPTH: usize = 64;
const MAX_TEXT: usize = 512;
/// Properties read per item (the review: 8 MB of meta itemprop in one item; only 64 are walked).
pub const MAX_PROPS: usize = 64;
/// HTML longer than this isn't scanned.
pub const MAX_HTML: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MicroValue {
    Text(String),
    /// Another item (its index in `Markup::items`).
    Item(usize),
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MicroItem {
    /// itemtype as written (URLs), split on spaces.
    pub types: Vec<String>,
    pub props: Vec<(String, MicroValue)>,
    /// Not another item's property.
    pub top: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Markup {
    pub json_ld: Vec<String>,
    pub items: Vec<MicroItem>,
}

struct Frame {
    name: String,
    item: Option<usize>,
}
#[derive(Default)]
struct Sink {
    out: RefCell<Markup>,
    stack: RefCell<Vec<Frame>>,
    /// Inside a quote (the stack depth where it began): what an earlier message said, not this
    /// one: blockquote, Gmail's gmail_quote, Yahoo's yahoo_quoted, Apple's and Thunderbird's
    /// cite. After Outlook's reply header (divRplyFwdMsg, appendonsend) the rest is quoted.
    quote: std::cell::Cell<Option<usize>>,
    rest_quoted: std::cell::Cell<bool>,
    /// The JSON-LD block being read (None: not in one; Some(None): over MAX_BLOCK).
    block: RefCell<Option<Option<String>>>,
    /// Text properties being read: (stack depth they close at, item, name, text).
    texts: RefCell<Vec<(usize, usize, String, String)>>,
}
const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];
impl Sink {
    fn owner(&self) -> Option<usize> {
        self.stack.borrow().iter().rev().find_map(|f| f.item)
    }
    fn quoted(&self) -> bool {
        self.rest_quoted.get() || self.quote.get().is_some()
    }
    fn close_to(&self, depth: usize) {
        if self.quote.get().is_some_and(|q| q > depth) {
            self.quote.set(None);
        }
        let mut stack = self.stack.borrow_mut();
        while stack.len() > depth {
            stack.pop();
        }
        let mut texts = self.texts.borrow_mut();
        let mut out = self.out.borrow_mut();
        while texts.last().is_some_and(|t| t.0 > depth) {
            let (_, item, name, text) = texts.pop().unwrap_or_default();
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if let Some(i) = out.items.get_mut(item)
                && i.props.len() < MAX_PROPS
            {
                i.props.push((name, MicroValue::Text(text)));
            }
        }
    }
}
impl TokenSink for Sink {
    type Handle = ();
    fn process_token(&self, t: Token, _: u64) -> TokenSinkResult<()> {
        match t {
            Token::TagToken(tag) if tag.kind == StartTag => {
                let name = str::to_ascii_lowercase(&tag.name);
                let attr_has = |k: &str, words: &[&str]| tag.attrs.iter().any(|a| &*a.name.local == k && words.iter().any(|w| a.value.to_ascii_lowercase().split_whitespace().any(|v| v == *w)));
                if attr_has("id", &["divrplyfwdmsg", "appendonsend"]) {
                    self.rest_quoted.set(true);
                }
                if self.quote.get().is_none() && (name == "blockquote" || attr_has("class", &["gmail_quote", "yahoo_quoted", "moz-cite-prefix"]) || attr_has("type", &["cite"])) {
                    self.quote.set(Some(self.stack.borrow().len() + 1));
                }
                if name == "script" || name == "style" {
                    let json = name == "script" && !self.quoted() && tag.attrs.iter().any(|a| &*a.name.local == "type" && a.value.to_ascii_lowercase().contains("ld+json"));
                    if json && self.out.borrow().json_ld.len() < MAX_BLOCKS {
                        *self.block.borrow_mut() = Some(Some(String::new()));
                    }
                    return TokenSinkResult::RawData(if name == "script" { RawKind::ScriptData } else { RawKind::Rawtext });
                }
                // As a browser's tokenizer: these hold text, not tags (the review: a textarea of
                // fake microdata must not become an item). noscript as with scripting on.
                match name.as_str() {
                    "title" | "textarea" => return TokenSinkResult::RawData(RawKind::Rcdata),
                    "xmp" | "iframe" | "noembed" | "noframes" | "noscript" => return TokenSinkResult::RawData(RawKind::Rawtext),
                    "plaintext" => return TokenSinkResult::Plaintext,
                    _ => {}
                }
                let attr = |k: &str| tag.attrs.iter().find(|a| &*a.name.local == k).map(|a| a.value.to_string());
                let prop = attr("itemprop").map(|p| p.split_whitespace().next().unwrap_or("").chars().take(64).collect::<String>()).filter(|p| !p.is_empty());
                let owner = self.owner();
                let mut item = None;
                if !self.quoted() && tag.attrs.iter().any(|a| &*a.name.local == "itemscope") && self.out.borrow().items.len() < MAX_ITEMS {
                    let mut out = self.out.borrow_mut();
                    out.items.push(MicroItem {
                        types: attr("itemtype").unwrap_or_default().split_whitespace().take(4).map(|t| t.chars().take(128).collect()).collect(),
                        props: vec![],
                        top: prop.is_none() || owner.is_none(),
                    });
                    let i = out.items.len() - 1;
                    if let (Some(p), Some(o)) = (&prop, owner)
                        && out.items[o].props.len() < MAX_PROPS
                    {
                        out.items[o].props.push((p.clone(), MicroValue::Item(i)));
                    }
                    item = Some(i);
                }
                let void = VOID.contains(&name.as_str()) || tag.self_closing || self.stack.borrow().len() >= MAX_DEPTH;
                if let (Some(p), Some(o), None) = (&prop, owner, item) {
                    // A value from an attribute, else the element's text.
                    let v = match name.as_str() {
                        "meta" => attr("content"),
                        "a" | "link" | "area" => attr("href"),
                        "time" => attr("datetime"),
                        "data" | "meter" => attr("value"),
                        _ => None,
                    };
                    if let Some(v) = v {
                        let v: String = v.chars().take(4096).collect();
                        if let Some(i) = self.out.borrow_mut().items.get_mut(o)
                            && i.props.len() < MAX_PROPS
                        {
                            i.props.push((p.clone(), MicroValue::Text(v)));
                        }
                    } else if !void {
                        let depth = self.stack.borrow().len() + 1;
                        self.texts.borrow_mut().push((depth, o, p.clone(), String::new()));
                    }
                }
                if !void {
                    self.stack.borrow_mut().push(Frame { name, item });
                }
            }
            Token::TagToken(tag) if tag.kind == EndTag => {
                let name = str::to_ascii_lowercase(&tag.name);
                if name == "script" {
                    if let Some(Some(b)) = self.block.borrow_mut().take() {
                        self.out.borrow_mut().json_ld.push(b);
                    }
                    return TokenSinkResult::Continue;
                }
                let at = self.stack.borrow().iter().rposition(|f| f.name == name);
                if let Some(at) = at {
                    self.close_to(at);
                }
            }
            Token::CharacterTokens(s) => {
                let mut block = self.block.borrow_mut();
                if let Some(b) = block.as_mut() {
                    if let Some(text) = b.as_mut() {
                        if text.len() + s.len() > MAX_BLOCK {
                            *b = None;
                        } else {
                            text.push_str(&s);
                        }
                    }
                } else {
                    for t in self.texts.borrow_mut().iter_mut() {
                        if t.3.len() < MAX_TEXT * 4 {
                            t.3.extend(s.chars().take(MAX_TEXT));
                        }
                    }
                }
            }
            _ => (),
        }
        TokenSinkResult::Continue
    }
}

/// Whether the HTML names schema.org at all (cheap: most mail doesn't, and isn't scanned).
pub fn mentions_schema(html: &str) -> bool {
    html.as_bytes().windows(10).any(|w| w.eq_ignore_ascii_case(b"schema.org"))
}

/// The JSON-LD blocks' text (as written: the caller parses it as data) and the microdata items.
pub fn extract(html: &str) -> Markup {
    if html.len() > MAX_HTML || !mentions_schema(html) {
        return Markup::default();
    }
    let tok = Tokenizer::new(Sink::default(), Default::default());
    let input = BufferQueue::default();
    input.push_back(html.into());
    let _done = tok.feed(&input); // the sink runs no scripts, so the result is only "done"
    tok.end();
    tok.sink.close_to(0);
    tok.sink.out.into_inner()
}

/// HTML character references in a JSON-LD block some senders escape (&quot;), decoded once.
pub fn unescape(s: &str) -> String {
    html_escape::decode_html_entities(s).into_owned()
}
