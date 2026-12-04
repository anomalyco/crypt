//! Dark appearance for mail designed for a light page: instead of setting it on a light band, its
//! colours are adapted the way a careful mail app does, on the document as laid out. Light
//! backgrounds step down into the dark page's range in order (white becomes the page, a pale
//! grey or tinted box a step lighter, keeping its hue), vivid mid tones (buttons, badges) and
//! dark backgrounds stay, and any text whose colour doesn't read on what is now behind it is
//! moved in lightness, keeping its hue, until it reads at WCAG 4.5:1. Light borders dim with
//! the backgrounds. Anything painted over a picture keeps the sender's colours.

use blitz_dom::{BaseDocument, NodeId};
use blitz_html::HtmlDocument;
use markup5ever::{QualName, local_name, ns};

/// Text must read at least this well on what's behind it (WCAG AA for body text).
const CONTRAST: f32 = 4.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rgb(pub(crate) [f32; 3]);

#[derive(Clone, Copy, Debug)]
struct Lab {
    l: f32,
    a: f32,
    b: f32,
}

impl Rgb {
    pub(crate) fn from_u8(c: [u8; 4]) -> Rgb {
        Rgb([f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0])
    }
    fn lab(self) -> Lab {
        let lin = self.0.map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
        let [r, g, b] = lin;
        let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        Lab {
            l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        }
    }
    /// WCAG relative luminance.
    pub(crate) fn luminance(self) -> f32 {
        let lin = self.0.map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
        0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]
    }
    fn css(self) -> String {
        let c = self.0.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        format!("rgb({}, {}, {})", c[0], c[1], c[2])
    }
}

impl Lab {
    fn chroma(self) -> f32 {
        self.a.hypot(self.b)
    }
    fn rgb(self) -> Rgb {
        let l = self.l + 0.396_337_78 * self.a + 0.215_803_76 * self.b;
        let m = self.l - 0.105_561_346 * self.a - 0.063_854_17 * self.b;
        let s = self.l - 0.089_484_18 * self.a - 1.291_485_5 * self.b;
        let (l, m, s) = (l * l * l, m * m * m, s * s * s);
        let lin = [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ];
        Rgb(lin.map(|c| {
            let c = c.clamp(0.0, 1.0);
            if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
        }))
    }
    fn with(self, l: f32, chroma_scale: f32) -> Lab {
        Lab { l, a: self.a * chroma_scale, b: self.b * chroma_scale }
    }
}

pub(crate) fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (x, y) = (a.luminance(), b.luminance());
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// "rgb(1, 2, 3)" / "rgba(1, 2, 3, 0.5)" as a colour and its alpha; "transparent" has none.
pub(crate) fn parse(css: &str) -> Option<(Rgb, f32)> {
    let inner = css.trim().strip_prefix("rgba(").or_else(|| css.trim().strip_prefix("rgb("))?.strip_suffix(')')?;
    let parts: Vec<f32> = inner.split([',', ' ', '/']).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect();
    match parts.as_slice() {
        [r, g, b] => Some((Rgb([r / 255.0, g / 255.0, b / 255.0]), 1.0)),
        [r, g, b, a] => Some((Rgb([r / 255.0, g / 255.0, b / 255.0]), *a)),
        _ => None,
    }
}

/// The one colour of a gradient whose every stop is the same opaque colour.
fn solid_gradient(css: &str) -> Option<Rgb> {
    let mut colour: Option<Rgb> = None;
    let mut rest = css;
    while let Some(at) = rest.find("rgb") {
        let tail = &rest[at..];
        let end = tail.find(')')? + 1;
        let (c, a) = parse(&tail[..end])?;
        if a < 1.0 || colour.is_some_and(|k| k != c) {
            return None;
        }
        colour = Some(c);
        rest = &tail[end..];
    }
    colour
}

/// The colours of a gradient's stops (resolved, as rgb()/rgba()), opaque ones only; None with none.
pub(crate) fn gradient_stops(css: &str) -> Option<Vec<Rgb>> {
    let mut out = Vec::new();
    let mut rest = css;
    while let Some(at) = rest.find("rgb") {
        let tail = &rest[at..];
        let end = tail.find(')')? + 1;
        let (c, a) = parse(&tail[..end])?;
        if a >= 0.5 {
            out.push(c);
        }
        rest = &tail[end..];
    }
    (!out.is_empty()).then_some(out)
}

/// A rule needs to be seen, not read.
const RULE: f32 = 2.0;

/// Words under this contrast with the ground the sender gave them don't read even as they
/// painted it: their colour is lifted though the ground is kept. (White on a brand orange, 2.9,
/// and on a mid green, 3.1, read and stay.)
const KEPT_FLOOR: f32 = 2.0;
/// Small type (under 14 px: fine print, footer links) needs more: dark grey at 2.2:1 on a
/// sender's black read as nothing.
const KEPT_FLOOR_SMALL: f32 = 3.0;

/// A dot, bar or track (24 px or less across one side): a dark colour there is a mark that must
/// show on the dark page, as a dark grey one does (a shipment tracker's done steps in dark green).
fn small_mark(node: &blitz_dom::Node) -> bool {
    let s = node.final_layout().size;
    s.width > 0.0 && s.height > 0.0 && s.width.min(s.height) <= 24.0
}

/// A dark grey or black (not a colour that means something).
fn neutral_dark(c: Rgb) -> bool {
    let lab = c.lab();
    lab.l < 0.5 && lab.chroma() < 0.06
}

/// Whether any text sits inside `id` (looking at most a few hundred nodes deep; a box that
/// big is assumed to hold some).
fn has_text(base: &BaseDocument, id: NodeId) -> bool {
    let mut stack = vec![id];
    let mut seen = 0;
    while let Some(n) = stack.pop() {
        seen += 1;
        if seen > 400 {
            return true;
        }
        let Some(node) = base.get_node(n) else { continue };
        if node.text_data().is_some_and(|t| !t.content.trim().is_empty()) {
            return true;
        }
        stack.extend(node.children.iter().copied());
    }
    false
}

/// Where a light background goes on the dark page; None keeps it (dark already, or a vivid
/// mid tone that carries meaning: a button, a badge).
fn background(bg: Rgb, page: Lab) -> Option<Rgb> {
    let lab = bg.lab();
    if lab.l < 0.5 {
        return None;
    }
    let c = lab.chroma();
    // A saturated yellow (a store's button) is as light as a pale tint but carries meaning.
    if (c >= 0.09 && lab.l <= 0.78) || (c >= 0.14 && lab.l <= 0.93) {
        return None;
    }
    // White lands on the page itself; each step darker in the light design is a step lighter
    // here, so cards and wells keep their order. Colour stays as a tint.
    Some(lab.with(page.l + (1.0 - lab.l) * 0.9, 0.45).rgb())
}

/// Text that doesn't read on `bg` moved in lightness (its hue kept) until it does. `top` is the
/// lightness of the app's own ink on the dark page: black text lands on it, greys below it in
/// order.
fn ink(text: Rgb, bg: Rgb, top: f32) -> Option<Rgb> {
    ink_at(text, bg, top, CONTRAST)
}

/// Graphics (a chart's bars, a progress track, a rule) need less than text to be seen
/// (WCAG 1.4.11 asks 3:1 of them).
const MARK: f32 = 3.0;

/// `ink` to a contrast of `target`.
fn ink_at(text: Rgb, bg: Rgb, top: f32, target: f32) -> Option<Rgb> {
    if contrast(text, bg) >= target {
        return None;
    }
    let lab = text.lab();
    let up = bg.luminance() < 0.18;
    // Text: a first guess mirrors the lightness (dark grey becomes light grey), then it steps.
    // Marks and rules start from where they are and stop at the least that's seen, so a chart
    // stays quieter than the words around it.
    let mut l = if target < CONTRAST {
        lab.l
    } else if up {
        (top - lab.l * 0.45).max(lab.l)
    } else {
        (lab.l * 0.6).min(lab.l)
    };
    for _ in 0..30 {
        let c = lab.with(l.clamp(0.0, 1.0), if up { 0.8 } else { 1.0 }).rgb();
        if contrast(c, bg) >= target || !(0.0..=1.0).contains(&l) {
            return Some(c);
        }
        l += if up { 0.03 } else { -0.03 };
    }
    Some(lab.with(l.clamp(0.0, 1.0), 0.8).rgb())
}

/// Adapts the document's colours for the dark page `page` and the app's ink `text` (see the
/// module); with `images_blocked`, boxes whose only pictures are remote ones are adapted too. Returns how many
/// elements changed; the caller resolves styles again when any did.
/// Whether `id` contains at least one blocked-image placeholder and no real visible text of its own.
fn holds_only_blocked_imgs(base: &BaseDocument, id: NodeId) -> bool {
    let mut stack = vec![id];
    let mut found_blocked = false;
    let mut seen = 0;
    while let Some(n) = stack.pop() {
        seen += 1;
        if seen > 400 {
            return false;
        }
        let Some(node) = base.get_node(n) else { continue };
        if let Some(el) = node.element_data() {
            if el.attr(markup5ever::LocalName::from("data-inbox-blocked-img")).is_some() || el.attr(markup5ever::LocalName::from("data-inbox-pending-img")).is_some() {
                found_blocked = true;
                // Do not descend into the placeholder's own alt caption.
                continue;
            }
            if matches!(el.name.local.as_ref(), "img" | "svg" | "video" | "canvas" | "input" | "button") {
                return false;
            }
        } else if node.text_data().is_some_and(|t| !t.content.chars().all(|c| c.is_whitespace() || c == '\u{a0}')) {
            return false;
        }
        stack.extend(node.children.iter().copied());
    }
    found_blocked
}

pub(crate) fn adapt(doc: &mut HtmlDocument, page: [u8; 4], text: [u8; 4], images_blocked: bool, sender_dark: bool) -> usize {
    // A design dark in its own colours keeps its dark palette intact; we still clear any
    // opaque light/white cell behind blocked-only image placeholders (never a white bar on a
    // dark newsletter) and lift illegible text/links.
    let own = !sender_dark && own_dark(doc);
    let sender_dark = sender_dark || own;
    let top = Rgb::from_u8(text).lab().l;
    let page_rgb = Rgb::from_u8(page);
    let page_lab = page_rgb.lab();
    let base: &BaseDocument = doc;
    let Some(root) = base.try_root_element() else { return 0 };
    let mut changes: Vec<(NodeId, String)> = Vec::new();
    // (node, what's behind it now, what was behind it as the sender painted it)
    // A sender's own dark design was painted for a dark page; a light design for a white one.
    let sent_page = if sender_dark { page_rgb } else { Rgb([1.0; 3]) };
    let mut stack: Vec<(NodeId, Rgb, Rgb)> = vec![(root.id, page_rgb, sent_page)];
    while let Some((id, behind, sent_behind)) = stack.pop() {
        let Some(node) = base.get_node(id) else { continue };
        let Some(el) = node.element_data() else { continue };
        if node.primary_styles().is_none() {
            continue;
        }
        let tag: &str = &el.name.local;
        // A small dark logo on a transparent ground (a wordmark made for a white page, at the top
        // or in a signature) vanished on the dark one: it gets a quiet light plate reaching
        // `PLATE_PAD` past the picture, drawn as a spread shadow so nothing moves.
        if !sender_dark && tag == "img" && el.attr(markup5ever::LocalName::from("data-inbox-pending-img")).is_none() && behind.luminance() < 0.15 && sent_behind.luminance() > 0.4 && dark_logo(base, id, node) {
            let old = el.attr(local_name!("style")).unwrap_or("").trim().trim_end_matches(';').to_owned();
            let sep = if old.is_empty() { "" } else { ";" };
            let spread = plate_spread(node);
            // The same outer corner, however far the plate reaches past the picture.
            let radius = (6.0 - spread).max(1.0);
            let shadow = if spread > 0.0 { format!("box-shadow:0 0 0 {spread:.1}px {PLATE} !important;") } else { String::new() };
            changes.push((id, format!("{old}{sep}background-color:{PLATE} !important;{shadow}border-radius:{radius:.1}px !important")));
            continue;
        }
        if matches!(tag, "head" | "style" | "script" | "title" | "img" | "svg" | "video" | "picture" | "canvas") {
            continue;
        }
        // Painted over a picture: the sender's colours stay. A remote picture that's blocked
        // isn't there, and the box is adapted like any other.
        let picture = base.resolved_style_value(id, "background-image");
        let remote_only = picture.split("url(").skip(1).all(|u| {
            let u = u.trim_start_matches(['"', '\'']);
            u.starts_with("http://") || u.starts_with("https://") || u.starts_with("//")
        });
        // A gradient alone isn't a picture (a faint tint over a product's well): the box is
        // adapted like any other.
        if picture.contains("url(") && !(images_blocked && remote_only) {
            continue;
        }
        let mut style = String::new();
        let mut here = behind;
        // A solid light gradient (`linear-gradient(#fff, #fff)`, a well behind a product photo)
        // is a background colour; with the photo blocked there's nothing to sit on it, and it's
        // adapted like one.
        if images_blocked
            && picture.contains("gradient(")
            && let Some(well) = solid_gradient(&picture)
            && let Some(dark) = background(well, page_lab)
        {
            here = dark;
            style.push_str(&format!("background-image:none !important;background-color:{} !important;", dark.css()));
        }
        // A gradient of light colours only (a soft band, a pale bar) steps down as its lightest
        // stop would: left as painted it was a light slab on the dark page.
        if picture.contains("gradient(")
            && !picture.contains("url(")
            && solid_gradient(&picture).is_none()
            && let Some(stops) = gradient_stops(&picture)
            && stops.iter().all(|c| c.lab().l >= 0.5)
            && let Some(dark) = stops.iter().filter_map(|c| background(*c, page_lab)).next()
        {
            here = dark;
            style.push_str(&format!("background-image:none !important;background-color:{} !important;", dark.css()));
        }
        let mut sent_here = sent_behind;
        if let Some((bg, _)) = parse(&base.resolved_style_value(id, "background-color")).filter(|(_, a)| *a >= 0.5) {
            here = bg;
            sent_here = bg;
            // A light ground steps down; in a sender's own dark design keep intentional light
            // cards/controls, EXCEPT a cell holding only blocked images (never a white bar behind
            // hidden images in a dark newsletter) or an uncovered slab in a dark-aware email.
            let size = node.final_layout().size;
            let page_w = base.try_root_element().map_or(f32::MAX, |r| r.final_layout().size.width);
            let blocked_img_cell = images_blocked && holds_only_blocked_imgs(base, id);
            if blocked_img_cell && bg.luminance() > 0.45 {
                here = behind;
                style.push_str("background-color:transparent !important;background-image:none !important;");
            } else {
            let slab = !own && (size.height >= 120.0 || (size.width >= page_w * 0.6 && size.height >= 60.0));
            if let Some(dark) = background(bg, page_lab).filter(|_| !sender_dark || slab).filter(|_| !tint_of_kept(base, id, bg, sent_behind, page_lab))
                // A small control in a light brand colour (a social chip's #7AC4F7, a pink call to
                // action) keeps it, as its neighbours in deeper colours do; its words are lifted
                // below if they don't read on it.
                .filter(|_| !(size.width <= 240.0 && size.height <= 64.0 && bg.lab().chroma() >= 0.06 && (has_text(base, id) || holds_picture(base, id))))
            {
                here = dark;
                style.push_str(&format!("background-color:{} !important;", dark.css()));
            } else if !sender_dark
                && (neutral_dark(bg) || (bg.lab().l < 0.5 && small_mark(node)))
                && sent_behind.luminance() > 0.5
                && !has_text(base, id)
                // A mark is thin (a bar, a track); a dark card or band that holds only pictures
                // (a header whose logo didn't load, a hero's fallback) is a ground, kept dark.
                && size.width.min(size.height) <= 40.0
                && !holds_picture(base, id)
                // ...and stands alone: a spacer cell in its label cell's colour is part of that box.
                && !node.parent.and_then(|p| base.get_node(p)).is_some_and(|p| {
                    p.children.iter().any(|&c| c != id && parse(&base.resolved_style_value(c, "background-color")).is_some_and(|(o, a)| a >= 0.5 && o.css() == bg.css()))
                })
                && let Some(lifted) = ink_at(bg, behind, top, MARK)
            {
                // A dark mark drawn on the sender's light page (a chart's bar, a progress
                // track) would vanish on the dark one: it turns light, as text does.
                here = lifted;
                style.push_str(&format!("background-color:{} !important;", lifted.css()));
            }
            }
        }
        // A dark button on what's now as dark around it (a black button designed for a white page,
        // a dark pill on a dark band) showed only its label: it keeps an edge, a 1 px inset line
        // a rule's contrast lighter than the page (an inset shadow, so nothing moves and it
        // follows the button's corners).
        if !sender_dark
            && let Some((bg, _)) = parse(&base.resolved_style_value(id, "background-color")).filter(|(_, a)| *a >= 0.5)
            && here == bg
            && bg.luminance() < 0.08
            && contrast(bg, behind) < 1.4
            // A fill that stood out in the sender's design (a black button on their white page),
            // not a cell in the colour of the band it sits in (a logo cell in a dark header); or
            // the link filling such a button's cell in its colour, which painted over the cell's
            // edge.
            && (contrast(bg, sent_behind) >= 1.4
                || node.parent.is_some_and(|p| {
                    changes.iter().any(|(i, s)| *i == p && s.contains("box-shadow:inset 0 0 0 1px"))
                        && base.get_node(p).is_some_and(|pn| node.final_layout().size.width >= pn.final_layout().size.width * 0.8)
                }))
            && has_text(base, id)
            // One with its own border shows its edge already (a description chip, an outlined pill).
            && { let b = node.final_layout().border; b.top + b.right + b.bottom + b.left == 0.0 }
            && !el.attrs().iter().any(|a| &*a.name.local == "data-inbox-blocked-img")
        {
            let size = node.final_layout().size;
            let page_w = base.try_root_element().map_or(f32::MAX, |r| r.final_layout().size.width);
            if size.height < 80.0 && size.height > 0.0 && size.width < page_w * 0.7
                && let Some(edge) = ink_at(bg, bg, top, RULE)
            {
                style.push_str(&format!("box-shadow:inset 0 0 0 1px {} !important;", edge.css()));
            }
        }
        // Text's colour is checked where the text is: an element's colour can come from its own
        // rule or its parent's, and only the element holding the words says which reads.
        // A list item's number or bullet is drawn in its own colour, words or not.
        let words = tag == "li" || node.children.iter().any(|&c| base.get_node(c).and_then(|n| n.text_data()).is_some_and(|t| !t.content.trim().is_empty()));
        // Words on a background the sender painted and this pass kept (a button's fill, a dark
        // band) keep the colour the sender chose for it: white on a green button reads as they
        // meant it, and lifting it to 4.5:1 turned the label dark grey.
        // Unless they don't read even as the sender painted them (dark grey fine print on their
        // black, white on a mint button): under `KEPT_FLOOR` they're lifted like any other.
        let kept = here == sent_here;
        let sent_ink = parse(&base.resolved_style_value(id, "color")).map(|(c, _)| c);
        let small = base.resolved_style_value(id, "font-size").trim_end_matches("px").trim().parse::<f32>().is_ok_and(|s| s < 14.0);
        // In a sender's own dark design their ink stands unless it's nearly invisible (dim fine
        // print is theirs to choose); links always meet a readable contrast floor.
        let floor = if tag == "a" { 3.5 } else if sender_dark { 1.6 } else if small { KEPT_FLOOR_SMALL } else { KEPT_FLOOR };
        let illegible = sent_ink.is_some_and(|c| contrast(c, here) < floor);
        let mut lifted_ink = false;
        if words
            && (!kept || illegible)
            && let Some(c) = sent_ink
            && let Some(lifted) = ink(c, here, top)
        {
            // A sender's `-webkit-text-fill-color` paints over `color`; it follows the lift as
            // `currentcolor`, which each element inherits as itself: a colour would paint every
            // link in the paragraph in the paragraph's ink.
            style.push_str(&format!("color:{} !important;-webkit-text-fill-color:currentcolor !important;", lifted.css()));
            lifted_ink = true;
        }
        // An underline in a colour of its own (`text-decoration-color`) is lifted like a rule;
        // one in the text's colour follows the text.
        if let Some((c, _)) = parse(&base.resolved_style_value(id, "text-decoration-color")) {
            if lifted_ink && Some(c) == sent_ink {
                style.push_str("text-decoration-color:currentcolor !important;");
            } else if sent_here.luminance() > 0.5
                && let Some(lifted) = ink_at(c, here, top, MARK)
            {
                style.push_str(&format!("text-decoration-color:{} !important;", lifted.css()));
            }
        }
        let border = node.final_layout().border;
        for (side, w) in [("top", border.top), ("right", border.right), ("bottom", border.bottom), ("left", border.left)] {
            // A cell's border in a collapsed table is painted by the table (its layout border is
            // 0): its computed width and style say it's there.
            let drawn = !sender_dark
                && (w > 0.0
                || (base.resolved_style_value(id, &format!("border-{side}-style")) != "none"
                    && base.resolved_style_value(id, &format!("border-{side}-width")).trim_end_matches("px").trim().parse::<f32>().is_ok_and(|v| v > 0.0)));
            if !drawn {
                continue;
            }
            let prop = format!("border-{side}-color");
            let Some((c, _)) = parse(&base.resolved_style_value(id, &prop)) else { continue };
            // A border in the text's own colour (a link underlined with `border-bottom: 1px
            // solid currentColor`) follows the text: dimmed as a rule it faded away.
            if lifted_ink && Some(c) == sent_ink {
                style.push_str(&format!("{prop}:currentcolor !important;"));
                continue;
            }
            // An outlined pill or button (words in a small box with no fill of its own): its outline
            // is the control's edge, kept as visible as a rule rather than dimmed into the page.
            let outlined = has_text(base, id)
                && node.final_layout().size.height < 80.0
                && parse(&base.resolved_style_value(id, "background-color")).is_none_or(|(_, a)| a < 0.5);
            if outlined
                && background(c, page_lab).is_some()
                && let Some(edge) = ink_at(c, here, top, RULE)
            {
                style.push_str(&format!("{prop}:{} !important;", edge.css()));
            } else if let Some(dim) = background(c, page_lab) {
                // A hairline a little lighter than a well, so it still separates.
                let lab = dim.lab();
                style.push_str(&format!("{prop}:{} !important;", lab.with((lab.l + 0.06).min(1.0), 1.0).rgb().css()));
            } else if c.lab().l < 0.5
                && sent_here.luminance() > 0.5
                && let Some(lifted) = ink_at(c, here, top, RULE)
            {
                // A dark rule on the sender's light page stays a visible rule, grey or coloured
                // (a shipment tracker's done steps drawn as a dark green line).
                style.push_str(&format!("{prop}:{} !important;", lifted.css()));
            }
        }
        if !style.is_empty() {
            let old = el.attr(local_name!("style")).unwrap_or("").trim().trim_end_matches(';').to_owned();
            let joined = if old.is_empty() { style } else { format!("{old};{style}") };
            changes.push((id, joined));
        }
        for &c in node.children.iter() {
            stack.push((c, here, sent_here));
        }
    }
    if changes.is_empty() {
        return 0;
    }
    // Restyling an element snaps its borders to whole device pixels at the ratio it's laid out at,
    // which a scaled-down design makes fractional (2 x 0.9375): a 1px card edge became 0.53px
    // and went faint or vanished in dark only, the light layout keeping the width it had. Each
    // restyled border keeps at least the device pixels it covered (1px -> 2 at 1.875).
    let dpr = doc.viewport().scale().max(0.1);
    let changes: Vec<(NodeId, String)> = {
        let base: &BaseDocument = doc;
        changes
            .into_iter()
            .map(|(id, mut style)| {
                for side in ["top", "right", "bottom", "left"] {
                    if matches!(base.resolved_style_value(id, &format!("border-{side}-style")).as_str(), "none" | "hidden" | "") {
                        continue;
                    }
                    let Ok(w) = base.resolved_style_value(id, &format!("border-{side}-width")).trim_end_matches("px").trim().parse::<f32>() else { continue };
                    let device = w * dpr;
                    if w > 0.0 && (device - device.round()).abs() > 0.01 {
                        let css = (device.ceil().max(1.0) + 0.01) / dpr;
                        style.push_str(&format!(";border-{side}-width:{css:.4}px !important"));
                    }
                }
                (id, style)
            })
            .collect()
    };
    // Attributes of HTML elements have no namespace.
    let qual = QualName::new(None, ns!(), local_name!("style"));
    let mut m = doc.mutate();
    for (id, style) in &changes {
        m.set_attribute(*id, qual.clone(), style);
    }
    drop(m);
    changes.len()
}

/// A light tint of a brand colour that stays (a light-gold frame around a gold panel, a peach well
/// in an orange card): kept with it, as the sender paired them. Stepped down alone, it drew a
/// dark outline inside the kept panel. The colour it's on, or a cell of its own table, is a kept
/// colour within 30 degrees of its hue, on a panel (60 px tall or more): a progress bar's pale
/// track beside its thin fill still steps down, quieter than the fill.
fn tint_of_kept(base: &BaseDocument, id: NodeId, bg: Rgb, behind: Rgb, page: Lab) -> bool {
    let lab = bg.lab();
    if lab.chroma() < 0.05 {
        return false;
    }
    let hue = |l: Lab| l.b.atan2(l.a).to_degrees();
    let kin = |c: Rgb| {
        let k = c.lab();
        k.l >= 0.5 && k.chroma() >= 0.09 && background(c, page).is_none() && {
            let d = (hue(k) - hue(lab)).abs() % 360.0;
            d.min(360.0 - d) <= 30.0
        }
    };
    // The box the colour behind it is painted on: its nearest ancestor with a ground.
    let behind_panel = {
        let mut up = base.get_node(id).and_then(|n| n.parent);
        let mut tall = false;
        while let Some(p) = up {
            let Some(pn) = base.get_node(p) else { break };
            if parse(&base.resolved_style_value(p, "background-color")).is_some_and(|(_, a)| a >= 0.5) {
                tall = pn.final_layout().size.height >= 60.0;
                break;
            }
            up = pn.parent;
        }
        tall
    };
    if kin(behind) && behind_panel {
        return true;
    }
    // The nearest table around it, its cells (a bounded look).
    let mut up = base.get_node(id).and_then(|n| n.parent);
    while let Some(p) = up {
        let Some(pn) = base.get_node(p) else { break };
        if pn.element_data().is_some_and(|e| &*e.name.local == "table") {
            let mut stack: Vec<NodeId> = pn.children.iter().copied().collect();
            let mut seen = 0;
            while let Some(n) = stack.pop() {
                seen += 1;
                if seen > 400 {
                    break;
                }
                let Some(nn) = base.get_node(n) else { continue };
                if n != id && nn.element_data().is_some_and(|e| matches!(&*e.name.local, "td" | "th"))
                    && nn.final_layout().size.height >= 60.0
                    && parse(&base.resolved_style_value(n, "background-color")).is_some_and(|(c, a)| a >= 0.5 && kin(c))
                {
                    return true;
                }
                stack.extend(nn.children.iter().copied());
            }
            break;
        }
        up = pn.parent;
    }
    false
}

/// Whether `id` holds a picture (shown or a blocked one's stand-in).
fn holds_picture(base: &BaseDocument, id: NodeId) -> bool {
    let mut stack = vec![id];
    while let Some(n) = stack.pop() {
        let Some(node) = base.get_node(n) else { continue };
        if n != id && node.element_data().is_some_and(|e| &*e.name.local == "img" || e.attr(markup5ever::LocalName::from("data-inbox-blocked-img")).is_some()) {
            return true;
        }
        stack.extend(node.children.iter().copied());
    }
    false
}

/// The light plate behind a dark logo on the dark page: quiet, a little below white.
pub(crate) const PLATE: &str = "#d4d7dc";
/// How much plate a logo's ink has around it, in CSS px: a wordmark cropped to its letters had
/// them touching the plate's edge (Ryan, 2026-12-02: the Vuori logo).
pub(crate) const PLATE_PAD: f32 = 6.0;

/// How far the plate reaches past the picture (a spread shadow) so its ink has `PLATE_PAD` of
/// plate on every side: a logo drawn with transparent margins of its own needs less, none when
/// they're that wide already (a signature's logo reached the line above it).
pub(crate) fn plate_spread(node: &blitz_dom::Node) -> f32 {
    let size = node.final_layout().size;
    let Some(img) = node.element_data().and_then(|e| e.raster_image_data()) else { return PLATE_PAD };
    let (w, h) = (img.width as usize, img.height as usize);
    let data: &[u8] = img.data.as_ref();
    if w == 0 || h == 0 || data.len() < w * h * 4 || size.width <= 0.0 || size.height <= 0.0 {
        return PLATE_PAD;
    }
    // The ink's box in the picture's pixels, read on a grid of at most about 20,000 points.
    let step = ((w * h) as f32 / 20_000.0).sqrt().ceil().max(1.0) as usize;
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            if data[(y * w + x) * 4 + 3] > 40 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x0 > x1 || y0 > y1 {
        return PLATE_PAD;
    }
    let (sx, sy) = (size.width / w as f32, size.height / h as f32);
    let margin = [x0 as f32 * sx, (w - 1 - x1) as f32 * sx, y0 as f32 * sy, (h - 1 - y1) as f32 * sy].into_iter().fold(f32::INFINITY, f32::min);
    // An icon in a line of words (a padlock beside a sentence) gets a key cap's edge, not a logo's
    // margin: six pixels reached over the next word.
    let pad = if size.width.max(size.height) <= ICON { ICON_PAD } else { PLATE_PAD };
    (pad - margin).clamp(0.0, pad)
}

/// A picture this small (CSS px, its longer side) is an icon...
const ICON: f32 = 24.0;
/// ...and its plate reaches this far past its ink.
const ICON_PAD: f32 = 2.0;

/// A picture that is a logo drawn dark on a transparent ground, anywhere in the mail (a
/// signature's wordmark at the foot vanished as a header's did): at most 360 by 120 CSS px, at
/// least a fifth of it transparent, and what isn't transparent dark (mean luminance under 0.2).
fn dark_logo(base: &BaseDocument, id: NodeId, node: &blitz_dom::Node) -> bool {
    let size = node.final_layout().size;
    if size.width <= 0.0 || size.height <= 0.0 || size.width > 360.0 || size.height > 120.0 {
        return false;
    }
    if base.get_client_bounding_rect(id).is_none() {
        return false;
    }
    let Some(img) = node.element_data().and_then(|e| e.raster_image_data()) else { return false };
    let data: &[u8] = img.data.as_ref();
    let pixels = data.len() / 4;
    if pixels == 0 {
        return false;
    }
    let step = (pixels / 20_000).max(1);
    let (mut clear, mut solid, mut lum) = (0usize, 0usize, 0.0f32);
    for p in data.as_chunks::<4>().0.iter().step_by(step) {
        if p[3] < 40 {
            clear += 1;
        } else if p[3] > 200 {
            solid += 1;
            lum += Rgb::from_u8([p[0], p[1], p[2], 255]).luminance();
        }
    }
    let n = pixels.div_ceil(step);
    solid > 0 && clear * 5 >= n && solid * 30 >= n && (lum / solid as f32) < 0.2
}

/// Whether at least 70% of the mail's words sit on a dark ground of its own (luminance under
/// 0.04, painted by the mail, not the page), and its light paint is at most a quarter of its
/// dark: a dark design.
pub(crate) fn own_dark(doc: &HtmlDocument) -> bool {
    let base: &BaseDocument = doc;
    let (mut on_dark, mut total) = (0usize, 0usize);
    for (_, node) in base.tree().iter() {
        let Some(t) = node.text_data() else { continue };
        let n = t.content.chars().filter(|c| !c.is_whitespace()).count();
        if n == 0 {
            continue;
        }
        let mut up = node.parent;
        let mut ground = None;
        while let Some(p) = up {
            let Some(pn) = base.get_node(p) else { break };
            if let Some(el) = pn.element_data() {
                if matches!(el.name.local.as_ref() as &str, "style" | "script" | "title" | "head") {
                    ground = Some(None);
                    break;
                }
                if matches!(el.name.local.as_ref() as &str, "html" | "body") {
                    break;
                }
                if pn.primary_styles().is_some()
                    && let Some((c, _)) = parse(&base.resolved_style_value(p, "background-color")).filter(|(_, a)| *a >= 0.5)
                {
                    ground = Some(Some(c));
                    break;
                }
            }
            up = pn.parent;
        }
        match ground {
            Some(None) => continue,
            Some(Some(c)) if c.luminance() < 0.04 => on_dark += n,
            _ => {}
        }
        total += n;
    }
    if total == 0 || on_dark * 10 < total * 7 {
        return false;
    }
    // And little light paint: a light design with a long dark footer has most of its words (the
    // footer's small print) on dark, and its body light.
    let (mut dark, mut light) = (0.0f32, 0.0f32);
    for (id, node) in base.tree().iter() {
        let Some(el) = node.element_data() else { continue };
        if node.primary_styles().is_none() || matches!(el.name.local.as_ref() as &str, "html" | "body") {
            continue;
        }
        let Some((c, _)) = parse(&base.resolved_style_value(id, "background-color")).filter(|(_, a)| *a >= 0.5) else { continue };
        let size = node.final_layout().size;
        let l = c.luminance();
        if l < 0.04 {
            dark += size.width * size.height;
        } else if l > 0.2 {
            light += size.width * size.height;
        }
    }
    light <= dark * 0.25
}
