//! Mail people write to each other (replies from desktop and phone composers, notifications with
//! no design of their own): the composer's defaults give way to the reader's, so a reply chain
//! three clients deep reads as one conversation (docs/html.md, section 11).

use blitz_dom::{BaseDocument, NodeId};
use blitz_html::HtmlDocument;
use markup5ever::{QualName, local_name, ns};
use std::collections::HashMap;

/// A family that sets type apart on purpose (a plain-text quote, code): it stays.
fn monospace(family: &str) -> bool {
    let f = family.to_ascii_lowercase();
    ["monospace", "courier", "menlo", "monaco", "consolas", "sf mono", "ui-monospace", "lucida console"].iter().any(|m| f.contains(m))
}

/// Whether `id` is a heading or inside one: headings keep their size relative to the text.
fn in_heading(base: &BaseDocument, mut id: NodeId) -> bool {
    loop {
        let Some(node) = base.get_node(id) else { return false };
        if node.element_data().is_some_and(|e| matches!(e.name.local.as_ref() as &str, "h1" | "h2" | "h3" | "h4" | "h5" | "h6")) {
            return true;
        }
        match node.parent {
            Some(p) => id = p,
            None => return false,
        }
    }
}

fn px(base: &BaseDocument, id: NodeId, prop: &str) -> Option<f32> {
    base.resolved_style_value(id, prop).trim_end_matches("px").trim().parse().ok()
}

/// After styles, for simple mail: the size most of its words are set in becomes `reading_px`
/// (every size the mail sets scaled by the same factor, so a heading or small print keeps its
/// place), the faces the composer set give way to the reader's (monospace stays), and quote bars
/// take one quiet colour, `rule`. Returns how many elements changed; the caller resolves again
/// when any did.
pub(crate) fn normalize(doc: &mut HtmlDocument, reading_px: f32, rule: [u8; 4]) -> usize {
    let mut changes: Vec<(NodeId, String)> = Vec::new();
    {
        let base: &BaseDocument = doc;
        let Some(root) = base.try_root_element() else { return 0 };
        // The size most words are in, weighted by their characters.
        let mut weight: HashMap<i32, usize> = HashMap::new();
        for (_, node) in base.tree().iter() {
            let Some(t) = node.text_data() else { continue };
            let n = t.content.chars().filter(|c| !c.is_whitespace()).count();
            if n == 0 {
                continue;
            }
            let Some(p) = node.parent.filter(|&p| base.get_node(p).is_some_and(|n| n.primary_styles().is_some())) else { continue };
            if matches!(base.get_node(p).and_then(|n| n.element_data()).map(|e| e.name.local.to_string()).as_deref(), Some("style" | "title" | "script")) {
                continue;
            }
            // Headings don't say what size the mail's text is: a mail of only headings keeps them.
            if in_heading(base, p) {
                continue;
            }
            if let Some(s) = px(base, p, "font-size") {
                *weight.entry((s * 2.0).round() as i32).or_default() += n;
            }
        }
        // Ties go to the larger size, the same every run (a HashMap's order isn't).
        let dominant = weight.iter().max_by(|a, b| a.1.cmp(b.1).then(a.0.cmp(b.0))).map(|(s, _)| *s as f32 / 2.0);
        // Within half a pixel is the reading size already; the factor is held to what a composer's
        // default could be (9 to 24 px read as the body text).
        let factor = dominant.filter(|d| (d - reading_px).abs() > 0.5 && (8.0..=26.0).contains(d)).map(|d| reading_px / d);
        let rule_css = format!("rgba({},{},{},{:.2})", rule[0], rule[1], rule[2], f32::from(rule[3]) / 255.0);
        // The sizes given so far (parents are visited before their children).
        let mut given: HashMap<NodeId, f32> = HashMap::new();
        let mut stack = vec![root.id];
        while let Some(id) = stack.pop() {
            let Some(node) = base.get_node(id) else { continue };
            stack.extend(node.children.iter().copied());
            let Some(el) = node.element_data() else { continue };
            if node.primary_styles().is_none() || matches!(el.name.local.as_ref(), "style" | "title" | "script" | "head") {
                continue;
            }
            let parent = node.parent.filter(|&p| base.get_node(p).is_some_and(|n| n.is_element() && n.primary_styles().is_some()));
            let mut add = String::new();
            // A size set here (by its own style, a <font>, or a style sheet's class): a composer's
            // default (12 to 17 px: 10 to 12 pt, 13 or 14 px, <font size=2>) is the reading size;
            // any other is scaled with the rest.
            if let Some(own) = px(base, id, "font-size") {
                let inherited = parent.and_then(|p| px(base, p, "font-size"));
                if id == root.id || inherited.is_none_or(|i| (i - own).abs() > 0.01) {
                    let heading = in_heading(base, id);
                    let to = if (12.0..17.0).contains(&own) && !heading { Some(reading_px) } else { factor.map(|f| own * f) };
                    if let Some(to) = to.filter(|t| (t - own).abs() > 0.01) {
                        add.push_str(&format!("font-size:{to:.2}px !important;"));
                        // Preserve explicit pixel line-height proportionally when scaling font-size up.
                        if to > own
                            && el.attr(local_name!("style")).is_some_and(|s| s.to_ascii_lowercase().contains("line-height"))
                            && let Some(lh) = px(base, id, "line-height")
                            && lh > 0.0
                            && lh < to * 1.25
                        {
                            let scaled_lh = lh * (to / own);
                            add.push_str(&format!("line-height:{scaled_lh:.2}px !important;"));
                        }
                        given.insert(id, to);
                    }
                } else if let Some(&to) = parent.and_then(|p| given.get(&p))
                    && el.attr(local_name!("style")).is_some_and(|s| s.to_ascii_lowercase().contains("font-size"))
                    // Only words on the parent's own line: an inline child of a box with words.
                    && base.resolved_style_value(id, "display") == "inline"
                    && parent.and_then(|p| base.get_node(p)).is_some_and(|pn| pn.children.iter().any(|&c| base.get_node(c).and_then(|n| n.text_data()).is_some_and(|t| !t.content.trim().is_empty())))
                {
                    // Its own style restates its parent's size (a footer cell's 12px and its link's
                    // 12px): it follows the parent's new size, or the two came apart on one line.
                    add.push_str(&format!("font-size:{to:.2}px !important;"));
                    given.insert(id, to);
                }
            }
            if !given.contains_key(&id) && let Some(&to) = parent.and_then(|p| given.get(&p)) && px(base, id, "font-size").zip(parent.and_then(|p| px(base, p, "font-size"))).is_some_and(|(a, b)| (a - b).abs() <= 0.01) {
                // Inherits it: its children see the parent's new size through it.
                given.insert(id, to);
            }
            // A face set here, not monospace: the reader's, from the page.
            let family = base.resolved_style_value(id, "font-family");
            if let Some(p) = parent
                && family != base.resolved_style_value(p, "font-family")
                && !monospace(&family)
                && !matches!(el.name.local.as_ref(), "pre" | "code" | "tt" | "kbd" | "samp")
            {
                add.push_str("font-family:inherit !important;");
            }
            // A quote's bar (a left border and nothing else): one quiet colour for every client.
            let b = node.final_layout().border;
            if b.left > 0.0 && b.top == 0.0 && b.right == 0.0 && b.bottom == 0.0 {
                add.push_str(&format!("border-left-color:{rule_css} !important;"));
            }
            if !add.is_empty() {
                let old = el.attr(local_name!("style")).unwrap_or("").trim().trim_end_matches(';').to_owned();
                let sep = if old.is_empty() { "" } else { ";" };
                changes.push((id, format!("{old}{sep}{add}")));
            }
        }
    }
    let n = changes.len();
    if n > 0 {
        let mut m = doc.mutate();
        for (id, style) in changes {
            m.set_attribute(id, QualName::new(None, ns!(), local_name!("style")), &style);
        }
        drop(m);
    }
    n
}
