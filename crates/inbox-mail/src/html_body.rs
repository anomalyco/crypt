//! MIME text decoding and local-only HTML resource references.
use encoding_rs::{Encoding, WINDOWS_1252};
use html5ever::tokenizer::{
    BufferQueue, StartTag, Token, TokenSink, TokenSinkResult, Tokenizer, states::RawKind,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
};
pub fn raster(mime: &str) -> bool {
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/bmp" | "image/avif"
    )
}
pub fn cid(raw: &str) -> Option<String> {
    let id = raw.trim().trim_start_matches('<').trim_end_matches('>');
    (!id.is_empty() && id.len() <= 256 && !id.chars().any(|c| c.is_control() || c.is_whitespace()))
        .then(|| id.to_owned())
}
pub fn charset(content_type: &str) -> Option<String> {
    content_type
        .split(';')
        .skip(1)
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("charset"))
        .map(|(_, v)| {
            v.trim()
                .trim_matches(['\'', '"'])
                .chars()
                .take(80)
                .collect()
        })
}
pub fn decode(bytes: &[u8], label: Option<&str>) -> String {
    if let Some((enc, n)) = Encoding::for_bom(bytes) {
        return enc.decode_without_bom_handling(&bytes[n..]).0.into_owned();
    }
    if let Some(enc) = label.and_then(|l| Encoding::for_label(l.as_bytes())) {
        return enc.decode_without_bom_handling(bytes).0.into_owned();
    }
    // Older caches may have no MIME label. Respect an early HTML meta declaration.
    let prefix = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]);
    if let Some(enc) = scan(&prefix)
        .meta
        .into_inner()
        .as_deref()
        .and_then(|l| Encoding::for_label(l.as_bytes()))
    {
        return enc.decode_without_bom_handling(bytes).0.into_owned();
    }
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .unwrap_or_else(|_| {
            WINDOWS_1252
                .decode_without_bom_handling(bytes)
                .0
                .into_owned()
        })
}
/// Gmail can return transcoded inline text while retaining the original MIME
/// headers. A non-ASCII, valid UTF-8 body is strong evidence of this transport
/// representation. ASCII stateful encodings (e.g. ISO-2022-JP) still use MIME.
pub fn gmail_decode(bytes: &[u8], label: Option<&str>) -> String {
    if !bytes.is_ascii()
        && Encoding::for_bom(bytes).is_none()
        && let Ok(text) = std::str::from_utf8(bytes)
    {
        return text.to_owned();
    }
    decode(bytes, label)
}
#[derive(Default)]
struct References {
    ids: RefCell<BTreeSet<String>>,
    meta: RefCell<Option<String>>,
    style: Cell<bool>,
}
impl References {
    fn uri(&self, v: &str) {
        if let Some(rest) = v.trim().get(4..)
            && v.trim()
                .get(..4)
                .is_some_and(|p| p.eq_ignore_ascii_case("cid:"))
            && let Ok(id) = percent_encoding::percent_decode_str(rest).decode_utf8()
            && let Some(id) = cid(&id)
            && self.ids.borrow().len() < 128
        {
            self.ids.borrow_mut().insert(id);
        }
    }
    fn css(&self, v: &str) {
        let mut s = v;
        while let Some(at) = s
            .as_bytes()
            .windows(4)
            .position(|p| p.eq_ignore_ascii_case(b"url("))
        {
            s = &s[at + 4..];
            let Some((url, rest)) = s.split_once(')') else {
                break;
            };
            self.uri(url.trim().trim_matches(['\'', '"']));
            s = rest;
        }
    }
}
impl TokenSink for References {
    type Handle = ();
    fn process_token(&self, t: Token, _: u64) -> TokenSinkResult<()> {
        match t {
            Token::TagToken(tag) => {
                let name = tag.name.as_ref();
                if name == "style" {
                    self.style.set(tag.kind == StartTag)
                }
                if tag.kind == StartTag {
                    for a in &tag.attrs {
                        let k = a.name.local.as_ref();
                        let v = a.value.as_ref();
                        match k {
                            "src" if matches!(name, "img" | "source" | "v:imagedata") => {
                                self.uri(v)
                            }
                            "background" => self.uri(v),
                            "srcset" if matches!(name, "img" | "source") => {
                                for url in v.split(',').filter_map(|v| v.split_whitespace().next())
                                {
                                    self.uri(url)
                                }
                            }
                            "style" => self.css(v),
                            "charset" if name == "meta" => *self.meta.borrow_mut() = Some(v.into()),
                            "content" if name == "meta" && self.meta.borrow().is_none() => {
                                *self.meta.borrow_mut() = charset(v)
                            }
                            _ => (),
                        }
                    }
                    if matches!(name, "style" | "script") {
                        return TokenSinkResult::RawData(if name == "script" {
                            RawKind::ScriptData
                        } else {
                            RawKind::Rawtext
                        });
                    }
                }
            }
            Token::CharacterTokens(s) if self.style.get() => self.css(&s),
            _ => (),
        }
        TokenSinkResult::Continue
    }
}
fn scan(html: &str) -> References {
    let tok = Tokenizer::new(References::default(), Default::default());
    let input = BufferQueue::default();
    input.push_back(html.into());
    let _done = tok.feed(&input); // the sink runs no scripts, so the result is only "done"
    tok.end();
    tok.sink
}
pub fn references(html: &str) -> BTreeSet<String> {
    scan(html).ids.into_inner()
}
