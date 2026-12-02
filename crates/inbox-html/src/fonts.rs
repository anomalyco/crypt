//! Shared font context (with platform math/symbol fallbacks) and UA default stylesheet
//! for unstyled HTML mail.

use blitz_dom::{FontContext, UserAgentStylesheet};
use fontique::{FallbackKey, Script};

/// Default typography and colors applied at User-Agent cascade origin so unstyled mail
/// (plain replies, code-host notifications) blends into the host app while author-styled
/// mail overrides every property naturally.
#[derive(Clone, Debug, PartialEq)]
pub struct BaseStyle {
    /// CSS font-family list, e.g. `"Inter, -apple-system, BlinkMacSystemFont, sans-serif"`.
    pub font_family: String,
    /// Body text size in CSS points/pixels.
    pub font_size_pt: f32,
    /// Unitless line height (e.g. `1.71`).
    pub line_height: f32,
    /// Default body ink RGBA (straight sRGB 0..=255).
    pub text_color: [u8; 4],
    /// Default link ink RGBA.
    pub link_color: [u8; 4],
    /// Card/page background RGBA (used when rendering directly on the card tone).
    pub page_bg: [u8; 4],
    /// Isolated light-paper card background RGBA (used in dark mode for light-designed mail).
    pub light_paper_bg: [u8; 4],
    /// Horizontal rule divider RGBA (straight sRGB 0..=255), from the host's `divider` role.
    pub divider_color: [u8; 4],
    /// Vertical gap between paragraphs in plain/text-like mail, in points (e.g. 16.0).
    pub paragraph_gap_pt: f32,
    /// Selected text's tint, drawn over the text (so translucent): the app's selection colour.
    pub selection_color: [u8; 4],
    /// Mail the app calls machine mail (a code host, a monitor): its code takes the fixed-width
    /// face, by the rule `set_code_rule` registers (appearance 90).
    pub machine: bool,
    /// Quoted history's ink (RGBA, straight) where the sender sets none: plain mail's `dim` or
    /// a person's reply quotes a step back from their own words. None: quotes take text's colour.
    pub quote_color: Option<[u8; 4]>,
    /// Find's marks (RGBA, straight): every match's tint, the current match's tint, and the ring
    /// around the current one. The app passes the reader's `thread::find_ink`, so formatted
    /// mail and plain text mark matches alike (the person's accent, 20% / 34% in light, 34% / 50%
    /// in dark, a 1.5 pt ring).
    pub find_ink: [[u8; 4]; 3],
}

impl BaseStyle {
    /// Neutral light defaults matching the reader's 14/24 Snow card.
    pub fn light() -> Self {
        Self {
            font_family: "Inter, -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif".into(),
            font_size_pt: 14.0,
            line_height: 1.71,
            text_color: [0x00, 0x00, 0x00, 230],
            link_color: [0x1b, 0x72, 0xa8, 0xff],
            page_bg: [0xff, 0xff, 0xff, 0xff],
            light_paper_bg: [0xff, 0xff, 0xff, 0xff],
            divider_color: [0xed, 0xed, 0xed, 0xff],
            paragraph_gap_pt: 16.0,
            selection_color: [0x3b, 0x5b, 0xd9, 0x4c],
            machine: false,
            quote_color: Some([0x00, 0x00, 0x00, 153]),
            find_ink: [[0x3b, 0x5b, 0xd9, 51], [0x3b, 0x5b, 0xd9, 87], [0x3b, 0x5b, 0xd9, 255]],
        }
    }

    /// Neutral dark defaults matching the reader's 14/24 Carbon card.
    pub fn dark() -> Self {
        Self {
            font_family: "Inter, -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif".into(),
            font_size_pt: 14.0,
            line_height: 1.71,
            text_color: [0xff, 0xff, 0xff, 230],
            link_color: [0x54, 0xac, 0xdc, 0xff],
            page_bg: [0x36, 0x3a, 0x40, 0xff],
            light_paper_bg: [0xe9, 0xea, 0xea, 0xff],
            divider_color: [0x5f, 0x61, 0x65, 0xff],
            paragraph_gap_pt: 16.0,
            selection_color: [0x6a, 0x86, 0xad, 0x5c],
            machine: false,
            quote_color: Some([0xff, 0xff, 0xff, 158]),
            find_ink: [[0x54, 0xac, 0xdc, 87], [0x54, 0xac, 0xdc, 128], [0x54, 0xac, 0xdc, 255]],
        }
    }

    /// Cache key for sharing parsed UA stylesheets across documents.
    pub(crate) fn ua_cache_key(&self, light_surface: bool, unstyled: bool) -> String {
        let (text, link, divider) = self.effective_inks(light_surface);
        let key = format!(
            "{}|{:.2}|{:.2}|{:.2}|{:02x}{:02x}{:02x}{:02x}|{:02x}{:02x}{:02x}{:02x}|{:02x}{:02x}{:02x}{:02x}|{}",
            self.font_family,
            self.font_size_pt,
            self.line_height,
            self.paragraph_gap_pt,
            text[0],
            text[1],
            text[2],
            text[3],
            link[0],
            link[1],
            link[2],
            link[3],
            divider[0],
            divider[1],
            divider[2],
            divider[3],
            u8::from(unstyled)
        );
        match self.quote_ink(light_surface) {
            Some(q) => format!("{key}|q{:02x}{:02x}{:02x}{:02x}", q[0], q[1], q[2], q[3]),
            None => key,
        }
    }

    /// `quote_color`, unless the message is drawn on light paper in dark mode (its quotes then
    /// keep the paper's ink).
    fn quote_ink(&self, light_surface: bool) -> Option<[u8; 4]> {
        self.quote_color.filter(|_| !(light_surface && luminance(self.text_color) > 0.55))
    }

    fn effective_inks(&self, light_surface: bool) -> ([u8; 4], [u8; 4], [u8; 4]) {
        if light_surface && luminance(self.text_color) > 0.55 {
            // Host passed dark-mode light ink, but this message renders on an isolated light paper card
            // (Superhuman .isMarketing: 90% black text, AA blue links, light divider).
            ([0x00, 0x00, 0x00, 230], [0x1b, 0x72, 0xa8, 0xff], [0xed, 0xed, 0xed, 0xff])
        } else {
            (self.text_color, self.link_color, self.divider_color)
        }
    }

    /// Build a User-Agent origin stylesheet applying the host's base typography and colors without
    /// overriding author styles. For plain and text-like mail (`unstyled == true`), applies the
    /// reader's prose rules (14/24 weight 400, paragraph gap, link/divider/quote roles, pre 14/20
    /// mono -0.02em, img max-width 100%, hr 1 pt ±10 px); designed HTML keeps Chrome-standard UA
    /// defaults for p/img/hr.
    pub(crate) fn build_ua_sheet(&self, light_surface: bool, unstyled: bool) -> UserAgentStylesheet {
        let (text, link, divider) = self.effective_inks(light_surface);
        let css_rgba = |c: [u8; 4]| {
            if c[3] == 255 {
                format!("rgb({}, {}, {})", c[0], c[1], c[2])
            } else {
                format!("rgba({}, {}, {}, {:.3})", c[0], c[1], c[2], f32::from(c[3]) / 255.0)
            }
        };
        // Strip braces/semicolons from caller-supplied font_family to keep CSS well-formed.
        let safe_family: String = self
            .font_family
            .chars()
            .filter(|c| !matches!(c, '{' | '}' | ';'))
            .collect();
        let family = if safe_family.trim().is_empty() {
            "sans-serif"
        } else {
            safe_family.trim()
        };
        let size = self.font_size_pt.clamp(10.0, 32.0);
        let lh = self.line_height.clamp(1.1, 2.4);
        let gap = self.paragraph_gap_pt.clamp(8.0, 32.0);
        let text_css = css_rgba(text);
        let link_css = css_rgba(link);
        let hr_css = css_rgba(divider);
        let plain_rules = if unstyled {
            format!(
                "p {{ margin: {gap:.2}px 0; }}
             body > p:first-child {{ margin-top: 0; }}
             body > p:last-child {{ margin-bottom: 0; }}
             img {{ max-width: 100%; }}
             hr {{ border: 0; border-top: 1px solid {hr_css}; margin: 10px 0; }}
             pre {{ font-size: 14px; line-height: 20px; letter-spacing: -0.02em; white-space: pre-wrap !important; overflow-wrap: anywhere !important; }}
             blockquote {{ margin: 8px 0 8px 0; padding-left: 16px; border-left: 1px solid {hr_css}; }}"
            )
        } else {
            "pre { white-space: pre-wrap !important; overflow-wrap: anywhere !important; }
             blockquote { margin: 8px 0 8px 0; padding-left: 12px; border-left: 2px solid rgba(128,128,128,0.35); }"
                .to_owned()
        };
        let css = format!(
            "html, body {{
             font-family: {family};
             font-size: {size:.2}px;
             font-weight: 400;
             line-height: {lh:.2};
             color: {text_css};
             margin: 0;
             overflow-wrap: break-word;
             }}
             a:any-link {{ color: {link_css}; }}
             center {{ display: block; text-align: -moz-center; }}
             table[align='center' i] {{ margin-left: auto; margin-right: auto; }}
             table[align='right' i] {{ margin-left: auto; margin-right: 0; }}
             pre, code {{ font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; }}
             {plain_rules}
"
        );
        // Quoted history a step back (an author's own colour still wins).
        let css = match self.quote_ink(light_surface) {
            Some(q) => format!("{css}             blockquote {{ color: {}; }}
", css_rgba(q)),
            None => css,
        };
        UserAgentStylesheet::parse(&css)
    }
}

fn luminance(rgba: [u8; 4]) -> f32 {
    (0.2126 * rgba[0] as f32 + 0.7152 * rgba[1] as f32 + 0.0722 * rgba[2] as f32) / 255.0
}

/// Build the shared `FontContext` once per engine, appending platform-shipped math and symbol
/// fallback families after each OS default script fallback list so Unicode Mathematical
/// Alphanumeric Symbols (U+1D400..U+1D7FF) render instead of `.notdef` boxes without altering
/// primary CSS font resolution.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn build_font_context() -> FontContext {
    // One collection and one source cache for every document (each prepares with a clone): an
    // unshared clone opened every font file again, so each kept document held its own mapping
    // of the system font (15 copies of SFNS, 48 MB resident, after sixty steps).
    let mut font_ctx = FontContext {
        collection: fontique::Collection::new(fontique::CollectionOptions { shared: true, system_fonts: true }),
        source_cache: fontique::SourceCache::new_shared(),
    };
    let candidate_families = [
        // macOS & iOS
        "STIX Two Math",
        "Apple Symbols",
        "Apple Color Emoji",
        // Windows
        "Cambria Math",
        "Segoe UI Symbol",
        "Segoe UI Emoji",
        // Linux
        "Noto Sans Math",
        "Noto Sans Symbols 2",
        "DejaVu Sans",
        "FreeSerif",
    ];
    let mut ids = Vec::new();
    for name in candidate_families {
        if let Some(id) = font_ctx.collection.family_id(name) {
            ids.push(id);
        }
    }
    if !ids.is_empty() {
        for tag in [*b"Zyyy", *b"Latn", *b"Zinh", *b"Hani"] {
            let key = FallbackKey::new(Script::from_bytes(tag), None);
            let mut combined: Vec<_> = font_ctx.collection.fallback_families(key).collect();
            for &id in &ids {
                if !combined.contains(&id) {
                    combined.push(id);
                }
            }
            font_ctx.collection.set_fallbacks(key, combined.into_iter());
        }
    }
    // Register explicit script fallbacks across macOS, Linux, and Windows so mixed-script
    // emails (Emoji, Arabic, Hebrew, CJK, Korean, Devanagari, Thai) render cleanly even when
    // the sender's font-family names only a Latin typeface.
    let script_groups: &[(&[[u8; 4]], &[&str])] = &[
        (&[*b"Zsye"], &["Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji"]),
        (&[*b"Arab"], &["Geeza Pro", "SF Arabic", "Segoe UI", "Tahoma", "Noto Naskh Arabic", "DejaVu Sans"]),
        (&[*b"Hebr"], &["Arial Hebrew", "SF Hebrew", "Segoe UI", "Arial", "Noto Sans Hebrew", "DejaVu Sans"]),
        (&[*b"Hani", *b"Hira", *b"Kana"], &["PingFang SC", "Hiragino Sans", "Microsoft YaHei", "Yu Gothic", "SimSun", "Noto Sans CJK SC", "Noto Sans CJK JP"]),
        (&[*b"Hang"], &["Apple SD Gothic Neo", "Malgun Gothic", "Noto Sans CJK KR"]),
        (&[*b"Deva"], &["Kohinoor Devanagari", "Nirmala UI", "Noto Sans Devanagari"]),
        (&[*b"Thai"], &["Thonburi", "Leelawadee UI", "Noto Sans Thai"]),
    ];
    for &(tags, names) in script_groups {
        let fids: Vec<_> = names
            .iter()
            .filter_map(|name| font_ctx.collection.family_id(name))
            .collect();
        if fids.is_empty() {
            continue;
        }
        for &tag in tags {
            let key = FallbackKey::new(Script::from_bytes(tag), None);
            let mut combined: Vec<_> = font_ctx.collection.fallback_families(key).collect();
            for &id in &fids {
                if !combined.contains(&id) {
                    combined.push(id);
                }
            }
            font_ctx.collection.set_fallbacks(key, combined.into_iter());
        }
    }
    font_ctx
}

/// A face for what the app's own don't cover, fetched by the host only when a message has it.
#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WebFace {
    Emoji,
    Arabic,
    Hebrew,
    Thai,
    Devanagari,
    /// Chinese and Japanese.
    Cjk,
    Korean,
}

#[cfg(target_arch = "wasm32")]
impl WebFace {
    const ALL: [WebFace; 7] = [WebFace::Emoji, WebFace::Arabic, WebFace::Hebrew, WebFace::Thai, WebFace::Devanagari, WebFace::Cjk, WebFace::Korean];

    fn of(c: u32) -> Option<WebFace> {
        Some(match c {
            0x0590..=0x05ff | 0xfb1d..=0xfb4f => WebFace::Hebrew,
            0x0600..=0x06ff | 0x0750..=0x077f | 0x08a0..=0x08ff | 0xfb50..=0xfdff | 0xfe70..=0xfefc => WebFace::Arabic,
            0x0900..=0x097f => WebFace::Devanagari,
            0x0e00..=0x0e7f => WebFace::Thai,
            0x1100..=0x11ff | 0x3130..=0x318f | 0xa960..=0xa97f | 0xac00..=0xd7ff => WebFace::Korean,
            0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef | 0x20000..=0x2fa1f => WebFace::Cjk,
            0x1f000..=0x1faff | 0x2600..=0x27bf | 0x231a | 0x231b | 0x23e9..=0x23f3 | 0x2b50 | 0x2b55 | 0xfe0f | 0x20e3 => WebFace::Emoji,
            _ => return None,
        })
    }

    fn scripts(self) -> &'static [&'static [u8; 4]] {
        match self {
            WebFace::Emoji => &[b"Zsye"],
            WebFace::Arabic => &[b"Arab"],
            WebFace::Hebrew => &[b"Hebr"],
            WebFace::Thai => &[b"Thai"],
            WebFace::Devanagari => &[b"Deva"],
            WebFace::Cjk => &[b"Hani", b"Hira", b"Kana", b"Bopo"],
            WebFace::Korean => &[b"Hang"],
        }
    }

    /// The faces a message's HTML calls for: its characters, written as themselves or as
    /// numeric references.
    pub fn needed(html: &[u8]) -> Vec<WebFace> {
        let mut found: Vec<WebFace> = Vec::new();
        let mut note = |c: u32| {
            if let Some(face) = WebFace::of(c)
                && !found.contains(&face)
            {
                found.push(face);
            }
        };
        let text = String::from_utf8_lossy(html);
        for c in text.chars().filter(|c| !c.is_ascii()) {
            note(u32::from(c));
        }
        for (at, _) in text.match_indices("&#") {
            let rest = &text.as_bytes()[at + 2..];
            let (digits, radix) = match rest.first() {
                Some(b'x' | b'X') => (&rest[1..], 16),
                _ => (rest, 10),
            };
            let end = digits.iter().take(8).position(|b| !char::from(*b).is_digit(radix)).unwrap_or(digits.len().min(8));
            if let Some(c) = std::str::from_utf8(&digits[..end]).ok().and_then(|d| u32::from_str_radix(d, radix).ok()) {
                note(c);
            }
        }
        found
    }
}

/// The browser's: the faces the host handed over (`set_fonts`) stand for every family mail asks
/// for, by the generic the name falls to; `extras` (`add_font`) are the scripts' they are for.
#[cfg(target_arch = "wasm32")]
pub(crate) fn build_font_context(faces: &[&'static [u8]], extras: &[(WebFace, &'static [u8])]) -> FontContext {
    use fontique::GenericFamily;
    let mut font_ctx = FontContext {
        collection: fontique::Collection::new(fontique::CollectionOptions { shared: true, system_fonts: false }),
        source_cache: fontique::SourceCache::new_shared(),
    };
    let register = |ctx: &mut FontContext, bytes: &'static [u8]| -> Vec<fontique::FamilyId> { ctx.collection.register_fonts(peniko::Blob::new(std::sync::Arc::new(bytes)), None).into_iter().map(|(id, _)| id).collect() };
    let (mut sans, mut mono) = (Vec::new(), Vec::new());
    for face in faces {
        for id in register(&mut font_ctx, face) {
            let is_mono = font_ctx.collection.family_name(id).is_some_and(|n| n.to_ascii_lowercase().contains("mono"));
            let list = if is_mono { &mut mono } else { &mut sans };
            if !list.contains(&id) {
                list.push(id);
            }
        }
    }
    if mono.is_empty() {
        mono.clone_from(&sans);
    }
    for g in [GenericFamily::SansSerif, GenericFamily::Serif, GenericFamily::SystemUi, GenericFamily::UiSansSerif, GenericFamily::UiSerif, GenericFamily::UiRounded, GenericFamily::Cursive, GenericFamily::Fantasy, GenericFamily::Math, GenericFamily::FangSong] {
        font_ctx.collection.set_generic_families(g, sans.iter().copied());
    }
    for g in [GenericFamily::Monospace, GenericFamily::UiMonospace] {
        font_ctx.collection.set_generic_families(g, mono.iter().copied());
    }
    let own: Vec<_> = sans.iter().chain(&mono).copied().collect();
    let mut every = own.clone();
    for face in WebFace::ALL {
        let ids: Vec<_> = extras.iter().filter(|(f, _)| *f == face).flat_map(|(_, bytes)| register(&mut font_ctx, bytes)).collect();
        for tag in face.scripts() {
            let script = Script::from_bytes(**tag);
            font_ctx.collection.set_fallbacks(FallbackKey::new(script, None), ids.iter().chain(&own).copied());
            // Text in a named language (lang="ja") looks under the script and the language.
            for lang in ["ja", "ko", "zh-CN", "zh-TW", "zh-HK", "zh-MO", "zh-SG", "fa", "ur", "ps-AF", "ug", "sd", "mr", "sa", "yi"] {
                if let Ok(lang) = fontique::Language::parse(lang) {
                    font_ctx.collection.set_fallbacks(FallbackKey::new(script, Some(&lang)), ids.iter().chain(&own).copied());
                }
            }
        }
        if face == WebFace::Emoji {
            font_ctx.collection.set_generic_families(GenericFamily::Emoji, ids.iter().chain(&sans).copied());
        }
        every.extend(ids);
    }
    for tag in [*b"Zyyy", *b"Zinh", *b"Latn", *b"Grek", *b"Cyrl"] {
        font_ctx.collection.set_fallbacks(FallbackKey::new(Script::from_bytes(tag), None), every.iter().copied());
    }
    font_ctx
}
