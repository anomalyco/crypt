//! Find in a prepared message: its laid-out text searched without regard to case or accents,
//! across inline elements but not across blocks (as browsers do), never in text nobody sees.
//! Matches come back in reading order; the marks are painted over the tiles in a quiet and a
//! strong tint chosen for the ground each match sits on.

use blitz_dom::{BaseDocument, NodeId};

use crate::{ground, inline_roots};

/// At most this many matches per message.
const MAX_MATCHES: usize = 1000;

/// A match: the inline root it is in and its byte range in that root's text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark {
    pub node: NodeId,
    pub start: usize,
    pub end: usize,
    pub ink: Ink,
}

/// The tints for one match, picked for its ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ink {
    pub quiet: [u8; 4],
    pub strong: [u8; 4],
    pub ring: [u8; 4],
    /// The tint wouldn't show on this ground: ring every match, no tint.
    pub ring_only: bool,
}

/// Lowercased, accents gone, runs of white space as one space, invisible characters dropped.
/// Each byte of the result maps to the source byte range of the character it came from.
fn fold(s: &str) -> (String, Vec<(usize, usize)>) {
    let mut out = String::with_capacity(s.len());
    let mut map = Vec::with_capacity(s.len());
    let mut last_space = false;
    for (at, c) in s.char_indices() {
        let end = at + c.len_utf8();
        if matches!(c, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{ad}' | '\u{34f}' | '\u{847}') || ('\u{300}'..='\u{36f}').contains(&c) {
            // Invisible or a combining accent: belongs to the character before.
            if let Some(&(s0, _)) = map.last() {
                for m in map.iter_mut().rev().take_while(|m| m.0 == s0) {
                    m.1 = end;
                }
            }
            continue;
        }
        if c.is_whitespace() {
            if last_space {
                if let Some(m) = map.last_mut() {
                    m.1 = end;
                }
            } else {
                out.push(' ');
                map.push((at, end));
                last_space = true;
            }
            continue;
        }
        last_space = false;
        for l in c.to_lowercase() {
            let base = base_of(l);
            match base {
                Some(b) => {
                    for _ in 0..b.len() {
                        map.push((at, end));
                    }
                    out.push_str(b);
                }
                None if ('\u{300}'..='\u{36f}').contains(&l) => {}
                None => {
                    for _ in 0..l.len_utf8() {
                        map.push((at, end));
                    }
                    out.push(l);
                }
            }
        }
    }
    (out, map)
}

/// The letters a lowercase accented Latin letter (or a typographic quote) reads as.
fn base_of(c: char) -> Option<&'static str> {
    const TABLE: &[(&str, &str)] = &[
        ("àáâãäåāăąǎạảấầẩẫậắằẳẵặ", "a"),
        ("çćĉċč", "c"),
        ("ďđ", "d"),
        ("èéêëēĕėęěẹẻẽếềểễệ", "e"),
        ("ĝğġģ", "g"),
        ("ĥħ", "h"),
        ("ìíîïĩīĭįıỉị", "i"),
        ("ĵ", "j"),
        ("ķ", "k"),
        ("ĺļľŀł", "l"),
        ("ñńņňŉ", "n"),
        ("òóôõöøōŏőơọỏốồổỗộớờởỡợ", "o"),
        ("ŕŗř", "r"),
        ("śŝşšș", "s"),
        ("ţťŧț", "t"),
        ("ùúûüũūŭůűųưụủứừửữự", "u"),
        ("ŵ", "w"),
        ("ýÿŷỳỵỷỹ", "y"),
        ("źżž", "z"),
        ("ß", "ss"),
        ("æ", "ae"),
        ("œ", "oe"),
        ("‘’‚‛′", "'"),
        ("“”„‟″", "\""),
        ("‐‑‒–—", "-"),
    ];
    TABLE.iter().find(|(set, _)| set.contains(c)).map(|(_, b)| *b)
}

/// Text nobody sees: hidden, squeezed to nothing, fully transparent, or the colour of its ground.
fn unseen(base: &BaseDocument, root: NodeId, ground: [u8; 3]) -> bool {
    if base.resolved_style_value(root, "visibility") == "hidden" {
        return true;
    }
    // Type too small to read (preheader padding set at 1 px).
    if base.resolved_style_value(root, "font-size").trim_end_matches("px").trim().parse::<f32>().is_ok_and(|s| s < 4.0) {
        return true;
    }
    let mut at = Some(root);
    while let Some(id) = at {
        let Some(node) = base.get_node(id) else { break };
        if node.is_element() {
            if base.resolved_style_value(id, "opacity").trim().parse::<f32>().is_ok_and(|o| o < 0.05) {
                return true;
            }
            if base.resolved_style_value(id, "overflow-y") == "hidden" && node.final_layout().size.height < 1.0 {
                return true;
            }
        }
        at = node.parent.or_else(|| node.layout_parent.get());
    }
    let ink = base.resolved_style_value(word_holder(base, root), "color");
    match ground::solid(&ink) {
        Some(c) => c.iter().zip(ground).all(|(a, b)| a.abs_diff(b) <= 6),
        // Transparent ink.
        None => true,
    }
}

/// The element whose colour the root's first words are painted in: the first one holding words
/// directly (dark mode lifts the ink there, not on a cell around a span). An anonymous box keeps
/// the styles it was made with, so its element's stand for it.
fn word_holder(base: &BaseDocument, root: NodeId) -> NodeId {
    let has_words = |id: NodeId| base.get_node(id).is_some_and(|n| n.children.iter().any(|&c| base.get_node(c).and_then(|t| t.text_data()).is_some_and(|t| !t.content.trim().is_empty())));
    let mut stack = vec![root];
    let mut seen = 0;
    while let Some(id) = stack.pop() {
        seen += 1;
        if seen > 200 {
            break;
        }
        let Some(node) = base.get_node(id) else { continue };
        if node.is_element() && !node.is_anonymous() && has_words(id) {
            return id;
        }
        let kids: Vec<NodeId> = match node.layout_children.borrow().as_ref() {
            Some(l) if node.is_anonymous() => l.to_vec(),
            _ => node.children.to_vec(),
        };
        stack.extend(kids.into_iter().filter(|&k| base.get_node(k).is_some_and(|n| n.is_element())).rev());
    }
    let mut el = root;
    while let Some(n) = base.get_node(el).filter(|n| n.is_anonymous()) {
        match n.layout_parent.get() {
            Some(p) => el = p,
            None => break,
        }
    }
    el
}

/// The colour behind `id`: its nearest ancestor's solid background, else the page.
fn ground_of(base: &BaseDocument, id: NodeId, page: [u8; 3]) -> [u8; 3] {
    let mut at = Some(id);
    while let Some(n) = at {
        let Some(node) = base.get_node(n) else { break };
        if node.is_element()
            && let Some(c) = ground::solid(&base.resolved_style_value(n, "background-color"))
        {
            return c;
        }
        at = node.parent.or_else(|| node.layout_parent.get());
    }
    page
}

/// The app's marks (`BaseStyle::find_ink`: the person's accent, as the reader marks plain text)
/// on `ground`. Where every match's tint would barely change the ground (a sender's ground near
/// the accent), the tint is dropped and the matches are ringed in white or near-black.
fn ink_for(ground: [u8; 3], [quiet, strong, ring]: [[u8; 4]; 3]) -> Ink {
    let a = f32::from(quiet[3]) / 255.0;
    let shift: f32 = (0..3).map(|i| {
        let g = f32::from(ground[i]);
        let blended = f32::from(quiet[i]) * a + g * (1.0 - a);
        (blended - g).powi(2)
    }).sum::<f32>().sqrt();
    if shift >= 18.0 {
        return Ink { quiet, strong, ring, ring_only: false };
    }
    // A ring in the accent would vanish there too: white or near-black, whichever stands out.
    let lum = (0.2126 * f32::from(ground[0]) + 0.7152 * f32::from(ground[1]) + 0.0722 * f32::from(ground[2])) / 255.0;
    let ring = if lum < 0.5 { [255, 255, 255, 255] } else { [20, 20, 24, 255] };
    Ink { quiet, strong, ring, ring_only: true }
}

/// Every match of `query` in reading order; `page` is the ground outside the mail's own boxes.
pub(crate) fn find(base: &BaseDocument, query: &str, page: [u8; 3], marks: [[u8; 4]; 3]) -> Vec<Mark> {
    let (q, _) = fold(query.trim());
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let roots = inline_roots(base);
    for root in roots {
        let Some(text) = base.get_node(root).and_then(|n| n.element_data()).and_then(|e| e.inline_layout_data.as_ref()).map(|t| t.text.as_str()) else { continue };
        let (folded, map) = fold(text);
        if !folded.contains(q.as_str()) {
            continue;
        }
        let ground = ground_of(base, root, page);
        if unseen(base, root, ground) {
            continue;
        }
        let ink = ink_for(ground, marks);
        for (at, m) in folded.match_indices(q.as_str()) {
            let (start, end) = (map[at].0, map[at + m.len() - 1].1);
            out.push(Mark { node: root, start, end, ink });
            if out.len() >= MAX_MATCHES {
                return out;
            }
        }
    }
    out
}