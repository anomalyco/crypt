//! The app's tokens: one set of colours for every layout (greys on one page, one accent),
//! rune-kit's palette kit derived from them, the shared type roles and the geometry the layouts
//! share. Each layout's own row type lives with its rows (`parts::rows`); `docs/style.md` has
//! the reasoning behind each number.
//!
//! The person's appearance (theme, mode, accent, and the system's Increase Contrast) is a
//! [`Look`]. The view sets it once per run with [`begin`], and every part reads its colours from
//! [`ink`]; memos that cache drawn parts key on [`look`] so a change redraws them (the look also
//! carries the day and the clock's settings, so a list's dates redraw at midnight).
//!
//! A built-in theme ([`Theme`]: OpenCode, the default, and Slate) sets the surfaces, the greys and
//! its own accent's tuning for light and dark ([`tones`]); everything else is derived the same way
//! for each. A person's theme file (`crate::themes`, docs/themes.md) extends one and sets any of the
//! [`Ink`] tokens by name: page, sidebar and raised feed the derivation, the rest replace the
//! derived colour.
//!
//! Contrast targets, in both built-ins, on the page in light and dark and on every fill text sits on (rows
//! under the cursor, the sidebar, raised sheets, chips): text and body at least 7:1, muted and
//! faint 4.5:1 (faint never the only way to read something a person must act on), the accent 4.5:1 as
//! text and 3:1 as a dot on any row fill. Row fills step clearly by lightness: hover, the open
//! conversation's row, the cursor's. Increase Contrast darkens text and greys a step further,
//! doubles hairlines and deepens the fills.

use std::cell::Cell;

use inbox_core::themes::Token;
use inbox_core::{Accent, LocalClock, Theme, ThemeId};
use rune::{Color, Cx, El, TextStyle, el, oklch, oklcha, row, text};
use rune_kit::{Kit, PaletteFocus, PaletteSeed};

/// The theme a look draws in: a built-in, or a person's theme over the built-in it extends (its
/// place among the loaded files and that load's generation, so a changed file redraws).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ThemeRef {
    pub base: Theme,
    pub user: Option<(u32, u32)>,
}

impl ThemeRef {
    pub const fn built_in(base: Theme) -> ThemeRef {
        ThemeRef { base, user: None }
    }
}

/// How the app looks right now: light or dark, its theme and accent, whether the system
/// asks for more contrast, and the dates' day and settings (`dates`) so memos of drawn dates
/// redraw when they read differently.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    pub dark: bool,
    pub theme: ThemeRef,
    pub accent: Accent,
    /// The system's Increase Contrast (macOS Accessibility › Display).
    pub contrast: bool,
    /// The clock's local day and the zone and hour settings' generation.
    pub dates: (i64, u64),
}

thread_local! {
    static LOOK: Cell<Look> = const { Cell::new(Look { dark: false, theme: ThemeRef::built_in(Theme::OpenCode), accent: Accent::Blue, contrast: false, dates: (0, 0) }) };
}

/// Sets the look the parts draw in; the view calls it before building anything.
pub fn set(look: Look) {
    LOOK.with(|l| l.set(look));
}

/// The look for this run of the view, set for the parts: the person's mode, theme and accent,
/// the system's Increase Contrast, and the day the list's dates are read on (`clock`). Headless
/// runs reduce motion with `INBOX_REDUCE_MOTION=1` (Rune reads the system's Reduce Motion in a
/// window, and has no switch for it in captures).
pub fn begin<S>(cx: &mut Cx<S>, dark: bool, theme: &ThemeId, accent: Accent, clock: &LocalClock) -> Look {
    if reduce_motion_switch() {
        cx.reduced_motion(true);
    }
    let look = Look { dark, theme: crate::themes::resolve(theme), accent, contrast: cx.system_increased_contrast(), dates: (clock.today(), inbox_core::time::generation()) };
    set(look);
    // Whether the window is short for the composer (73), read in every view so key handlers and
    // the first reveal of a reply know it before any composer has been drawn (96).
    let _ = crate::parts::compose::short();
    look
}

fn reduce_motion_switch() -> bool {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| rune::tooling::headless_run().is_some() && std::env::var_os("INBOX_REDUCE_MOTION").is_some_and(|v| v == "1"))
}

/// The current look, for memo keys.
pub fn look() -> Look {
    LOOK.with(Cell::get)
}

/// The colours for one appearance. Greys carry the hierarchy; the accent marks only unread,
/// keyboard focus and text selection.
#[derive(Clone, Copy, Debug)]
pub struct Ink {
    /// The page every list and conversation sits on.
    pub page: Color,
    /// The right column's ground: a step off the page.
    pub sidebar: Color,
    /// Overlays (menus, settings, the notice): lighter than the page in dark mode too.
    pub raised: Color,
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    /// Message text, a touch softer than `text` in dark mode.
    pub body: Color,
    pub rule: Color,
    /// A raised surface's hairline edge.
    pub edge: Color,
    pub hover: Color,
    /// The cursor's row while keys act elsewhere.
    pub selected: Color,
    /// The mail list's cursor row while keys act on the list: its one sign (no bar), so a clear
    /// step past `selected`.
    pub list_cursor: Color,
    /// The cursor's row while keys act on the list.
    pub cursor: Color,
    /// The conversation shown in the reader, in the list beside it: a clear step past hover.
    pub selection: Color,
    pub pressed: Color,
    /// Keycaps and account chips.
    pub chip: Color,
    /// An open bundle's tray.
    pub tray: Color,
    /// Initials avatars and bundle marks.
    pub avatar: Color,
    pub avatar_text: Color,
    pub accent: Color,
    /// A segmented control's track: a step below the page (92).
    pub track: Color,
    /// Its chosen segment: a step above, with `chosen_edge` round it and its label in full ink.
    pub chosen: Color,
    pub chosen_edge: Color,
    /// The one solid action of a surface (Send, Add your mail): ink with the page's colour on it
    /// in light; in dark a raised surface with full-ink label, never a white slab (100).
    pub primary: Color,
    pub on_primary: Color,
    pub primary_edge: Color,
}

/// One mode of a built-in: its surfaces and greys as oklch (lightness, chroma, hue), and its accent.
#[derive(Clone, Copy, Debug)]
struct Tones {
    page: (f32, f32, f32),
    /// The right column's ground (and the drawer's).
    sidebar: (f32, f32, f32),
    /// Overlays: menus, Settings, the notice.
    raised: (f32, f32, f32),
    /// The greys' chroma and hue, so they sit on the page.
    grey: (f32, f32),
    text: f32,
    body: f32,
    muted: f32,
    faint: f32,
    /// What row fills, hairlines and chips are made of, laid over their ground at the alphas in
    /// [`palette`]: ink in light, white in dark.
    over: (f32, f32, f32),
    /// The tuning of the accent the theme comes with.
    own: (f32, f32, f32),
    /// How far any other accent's lightness moves on these grounds to hold its contrast.
    shift: f32,
}

/// A built-in's tones in a mode. Each meets the module's contrast targets on every ground (the
/// themes kit's design.py models these numbers; the app's own trees confirm them).
fn tones(theme: Theme, dark: bool) -> Tones {
    let t = |page, sidebar, raised, grey, [text, body, muted, faint]: [f32; 4], over, own, shift| Tones { page, sidebar, raised, grey, text, body, muted, faint, over, own, shift };
    match (theme, dark) {
        // Superhuman's classic pair, measured (ref-superhuman/live): a white list and a blue-white
        // side, a sky blue; in dark the #27292d list over a deeper #18191a side, the blue at #72c0ea.
        (Theme::Slate, false) => t((1.0, 0.0, 0.0), (0.988, 0.004, 255.0), (1.0, 0.0, 0.0), (0.006, 260.0), [0.24, 0.25, 0.46, 0.50], (0.22, 0.02, 262.0), (0.51, 0.12, 242.0), -0.015),
        (Theme::Slate, true) => t((0.28, 0.008, 265.0), (0.205, 0.004, 260.0), (0.325, 0.012, 262.0), (0.006, 265.0), [0.955, 0.925, 0.835, 0.755], (1.0, 0.0, 0.0), (0.80, 0.10, 235.0), 0.07),
        // OpenCode's desktop theme (oc-2): white and #fafafa, #161616 ink, its blue-600; in dark
        // #161616 over a deeper #0a0a0a side, #a2bcff. Its faint grey (#808080) is raised to 4.5:1.
        (Theme::OpenCode, false) => t((1.0, 0.0, 0.0), (0.985, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 0.0), [0.2, 0.2, 0.47, 0.50], (0.16, 0.0, 0.0), (0.53, 0.22, 266.0), -0.015),
        (Theme::OpenCode, true) => t((0.2, 0.0, 0.0), (0.145, 0.0, 0.0), (0.245, 0.0, 0.0), (0.0, 0.0), [0.965, 0.93, 0.77, 0.685], (1.0, 0.0, 0.0), (0.80, 0.10, 268.0), 0.02),
    }
}

/// An accent, tuned for each mode: deep enough to read as text (links, "2 unread") at 4.5:1 on
/// the light page and to hold 3:1 as the unread dot on any row fill; light enough to
/// glow a little on a dark one; at about the same visual weight across hues. In the current
/// look's theme, which tunes its own accent (a theme file may set it) and moves the others to
/// suit its grounds.
pub fn accent(accent: Accent, dark: bool) -> Color {
    accent_in(look().theme, accent, dark)
}

/// [`accent`] in a given theme.
pub fn accent_in(theme: ThemeRef, accent: Accent, dark: bool) -> Color {
    if let Some(c) = crate::themes::with_user(theme, |u| if accent == u.accent { u.tokens(dark).get(&Token::Accent).copied() } else { None }).flatten() {
        return c;
    }
    let (l, c, h) = accent_lch(theme.base, accent, dark);
    oklch(l, c, h)
}

fn accent_lch(theme: Theme, accent: Accent, dark: bool) -> (f32, f32, f32) {
    let t = tones(theme, dark);
    if accent == theme.accent() {
        return t.own;
    }
    let (l, c, h) = base_accent(accent, dark);
    ((l + t.shift).clamp(0.2, 0.92), c, h)
}

fn base_accent(accent: Accent, dark: bool) -> (f32, f32, f32) {
    match (accent, dark) {
        (Accent::Indigo, false) => (0.515, 0.15, 268.0),
        (Accent::Indigo, true) => (0.72, 0.12, 268.0),
        (Accent::Blue, false) => (0.51, 0.134, 247.0),
        (Accent::Blue, true) => (0.73, 0.13, 245.0),
        (Accent::Teal, false) => (0.50, 0.085, 196.0),
        (Accent::Teal, true) => (0.75, 0.10, 192.0),
        (Accent::Green, false) => (0.495, 0.125, 150.0),
        (Accent::Green, true) => (0.75, 0.14, 150.0),
        (Accent::Amber, false) => (0.515, 0.115, 62.0),
        (Accent::Amber, true) => (0.80, 0.135, 74.0),
        (Accent::Vermilion, false) => (0.53, 0.18, 36.0),
        (Accent::Vermilion, true) => (0.72, 0.16, 40.0),
        (Accent::Rose, false) => (0.53, 0.178, 8.0),
        (Accent::Rose, true) => (0.73, 0.14, 5.0),
        (Accent::Violet, false) => (0.525, 0.17, 302.0),
        (Accent::Violet, true) => (0.73, 0.14, 302.0),
        (Accent::Ink, false) => (0.30, 0.005, 285.0),
        (Accent::Ink, true) => (0.88, 0.004, 285.0),
    }
}

/// The page colour in a mode, in the current look's theme.
pub fn page(dark: bool) -> Color {
    palette(Look { dark, ..look() }).page
}

/// A colour as oklch (lightness, chroma, hue), for a theme file's page to feed the derivation.
fn lch_of(c: Color) -> (f32, f32, f32) {
    let [l, a, b, _] = c.to_oklab();
    let chroma = (a * a + b * b).sqrt();
    (l, chroma, if chroma < 1e-4 { 0.0 } else { b.atan2(a).to_degrees().rem_euclid(360.0) })
}

/// The colours for a look. The numbers meet the targets in the module's notes;
/// `docs/style.md` has the table, and the ratios were measured from the app's own trees.
pub fn palette(look: Look) -> Ink {
    crate::themes::with_user(look.theme, |u| derive(look, Some(u.tokens(look.dark)), u.accent)).unwrap_or_else(|| derive(look, None, look.theme.base.accent()))
}

/// A theme file's palette in a mode, as drawn (for its contrast check).
pub(crate) fn file_ink(base: Theme, tokens: &std::collections::BTreeMap<Token, Color>, own: Accent, dark: bool) -> Ink {
    derive(Look { dark, theme: ThemeRef::built_in(base), accent: own, contrast: false, dates: (0, 0) }, Some(tokens), own)
}

/// The palette of `look`'s built-in, with a theme file's tokens (`file`, for the look's mode) over
/// it: page, sidebar and raised before the derivation; text also carries body, primary and dark's
/// on_primary unless they're set; every other token replaces its derived colour. `own` is the
/// accent the theme comes with: the file's accent token stands for it. Increase Contrast moves the
/// built-in's numbers only; a file's colours are drawn as written.
fn derive(look: Look, file: Option<&std::collections::BTreeMap<Token, Color>>, own: Accent) -> Ink {
    let mut m = tones(look.theme.base, look.dark);
    let set = |t: Token| file.and_then(|f| f.get(&t).copied());
    if let Some(c) = set(Token::Page) {
        m.page = lch_of(c);
    }
    let (gc, gh) = m.grey;
    let grey = |l: f32| oklch(l.clamp(0.0, 1.0), gc, gh);
    let (pl, pc, ph) = m.page;
    let tinted = |l: f32| oklch(l.clamp(0.0, 1.0), pc, ph);
    let lch = |(l, c, h): (f32, f32, f32)| oklch(l, c, h);
    // Increase Contrast: the second of each pair.
    let v = |base: f32, more: f32| if look.contrast { more } else { base };
    let (ol, oc, oh) = m.over;
    let fill = |a: f32| oklcha(ol, oc, oh, a);
    let (al, ac, ah) = accent_lch(look.theme.base, look.accent, look.dark);
    let accent = if look.contrast {
        // A step further from the page, chroma kept inside sRGB by the lightness move.
        if look.dark { oklch((al + 0.06).min(0.92), ac * 0.9, ah) } else { oklch((al - 0.06).max(0.2), ac, ah) }
    } else {
        oklch(al, ac, ah)
    };
    let mut ink = if look.dark {
        Ink {
            page: tinted(pl),
            sidebar: lch(m.sidebar),
            // Overlays a clear step up from the scrimmed page, with an edge to match (D5).
            raised: lch(m.raised),
            text: grey(v(m.text, (m.text + 0.045).min(0.985))),
            // Muted holds 4.5:1 for a keycap's letters on the command menu's chosen row.
            muted: grey(v(m.muted, m.muted + 0.06)),
            // Superhuman's quiet text is white at 50%; each theme's faint is the least lightness that
            // holds 4.5:1 on the cursor's row (white at 11%). With Increase Contrast 4.5:1 even on a
            // pressed row over a raised panel (the switcher's count, 70).
            faint: grey(v(m.faint, m.faint + 0.12)),
            body: grey(v(m.body, (m.body + 0.06).min(0.97))),
            rule: fill(v(0.08, 0.17)),
            edge: fill(v(0.13, 0.24)),
            hover: fill(v(0.045, 0.06)),
            selected: fill(v(0.075, 0.105)),
            list_cursor: fill(v(0.11, 0.145)),
            cursor: fill(v(0.095, 0.13)),
            selection: fill(v(0.125, 0.17)),
            pressed: fill(v(0.13, 0.18)),
            chip: fill(v(0.07, 0.09)),
            tray: fill(v(0.035, 0.06)),
            avatar: tinted(pl + v(0.112, 0.16)),
            avatar_text: grey(v(0.82, 0.92)),
            accent,
            track: tinted(pl - v(0.033, 0.038)),
            chosen: tinted(pl + v(0.132, 0.152)),
            chosen_edge: fill(v(0.18, 0.40)),
            // Capped, so its 72% keycaps hold 4.5:1 on a lighter dark page (Slate's).
            primary: tinted((pl + v(0.182, 0.222)).min(v(0.41, 0.45))),
            on_primary: grey(v(m.text, (m.text + 0.045).min(0.985))),
            primary_edge: fill(v(0.10, 0.22)),
        }
    } else {
        Ink {
            page: tinted(pl),
            sidebar: lch(m.sidebar),
            raised: lch(m.raised),
            text: grey(v(m.text, m.text - 0.065)),
            muted: grey(v(m.muted, m.muted - 0.055)),
            // 4.5:1 on the cursor's row (ink at 11%).
            faint: grey(v(m.faint, m.faint - 0.035)),
            body: grey(v(m.body, m.body - 0.065)),
            rule: fill(v(0.085, 0.17)),
            edge: fill(v(0.09, 0.22)),
            hover: fill(v(0.04, 0.055)),
            selected: fill(v(0.075, 0.10)),
            list_cursor: fill(v(0.11, 0.14)),
            cursor: fill(v(0.09, 0.125)),
            selection: fill(v(0.125, 0.16)),
            pressed: fill(v(0.13, 0.17)),
            chip: fill(v(0.05, 0.08)),
            tray: fill(v(0.03, 0.05)),
            avatar: tinted(pl - v(0.048, 0.08)),
            avatar_text: grey(v(0.47, 0.36)),
            accent,
            track: fill(v(0.07, 0.08)),
            chosen: lch(m.raised),
            chosen_edge: fill(v(0.35, 0.62)),
            primary: grey(v(m.text, m.text - 0.065)),
            on_primary: tinted(pl),
            primary_edge: rune::Color::TRANSPARENT,
        }
    };
    let Some(file) = file else { return ink };
    // A file's text carries the words that follow it, unless the file sets them too.
    if let Some(c) = set(Token::Text) {
        for (t, slot) in [(Token::Body, &mut ink.body), (Token::Primary, &mut ink.primary)] {
            if !file.contains_key(&t) && (t != Token::Primary || !look.dark) {
                *slot = c;
            }
        }
        if look.dark && !file.contains_key(&Token::OnPrimary) {
            ink.on_primary = c;
        }
    }
    if let Some(c) = set(Token::Raised)
        && !look.dark
        && !file.contains_key(&Token::Chosen)
    {
        ink.chosen = c;
    }
    for (&t, &c) in file {
        let slot = match t {
            Token::Page => &mut ink.page,
            Token::Sidebar => &mut ink.sidebar,
            Token::Raised => &mut ink.raised,
            Token::Text => &mut ink.text,
            Token::Body => &mut ink.body,
            Token::Muted => &mut ink.muted,
            Token::Faint => &mut ink.faint,
            // The file's accent stands for the theme's own; another chosen accent keeps its tuning.
            Token::Accent if look.accent == own => &mut ink.accent,
            Token::Accent => continue,
            Token::Rule => &mut ink.rule,
            Token::Edge => &mut ink.edge,
            Token::Hover => &mut ink.hover,
            Token::Selected => &mut ink.selected,
            Token::ListCursor => &mut ink.list_cursor,
            Token::Cursor => &mut ink.cursor,
            Token::Selection => &mut ink.selection,
            Token::Pressed => &mut ink.pressed,
            Token::Chip => &mut ink.chip,
            Token::Tray => &mut ink.tray,
            Token::Avatar => &mut ink.avatar,
            Token::AvatarText => &mut ink.avatar_text,
            Token::TurnTint => continue, // Resolved per person in turn_tint.
            Token::Track => &mut ink.track,
            Token::Chosen => &mut ink.chosen,
            Token::ChosenEdge => &mut ink.chosen_edge,
            Token::Primary => &mut ink.primary,
            Token::OnPrimary => &mut ink.on_primary,
            Token::PrimaryEdge => &mut ink.primary_edge,
        };
        *slot = c;
    }
    ink
}

/// The colours for the current look in light or dark (`dark` is the kit's, which always
/// matches the look the view set).
pub fn ink(dark: bool) -> Ink {
    palette(Look { dark, ..look() })
}

/// A person's face in a conversation's turns (their initials when there's no picture): a flat
/// fill and letters in the person's own hue, the letters at well over WCAG AA on the fill in
/// either look (Turns; mail/faces.rs gives the hue).
pub fn face(dark: bool, hue: f32) -> (Color, Color) {
    let (fill, letters) = if dark { (oklch(0.42, 0.07, hue), oklch(0.94, 0.03, hue)) } else { (oklch(0.88, 0.06, hue), oklch(0.36, 0.09, hue)) };
    crate::themes::with_user(look().theme, |theme| {
        let tokens = theme.tokens(dark);
        (tokens.get(&Token::Avatar).copied().unwrap_or(fill), tokens.get(&Token::AvatarText).copied().unwrap_or(letters))
    })
    .unwrap_or((fill, letters))
}

/// The light fill under the person's own turns, in their hue: a few percent over the page, so
/// text keeps the page's contrast (Turns).
pub fn turn_tint(dark: bool, hue: f32) -> Color {
    crate::themes::with_user(look().theme, |theme| theme.tokens(dark).get(&Token::TurnTint).copied())
        .flatten()
        .unwrap_or_else(|| if dark { oklcha(0.82, 0.045, hue, 0.075) } else { oklcha(0.58, 0.08, hue, 0.07) })
}

/// One set of curves and durations for every motion in the app (80–180 ms, bounce 0,
/// interruptible from the current value; Rune reduces travel to snaps and keeps short fades
/// under Reduce Motion).
pub mod motion {
    use rune::{Anim, Curve, Easing, Spring};

    /// Hover highlight arrives on the pointer's frame, and leaves over 100 ms ease-out.
    pub const HOVER_IN: Anim = Anim::INSTANT;
    pub const HOVER_OUT: Anim = Anim::new(Curve::tween(0.10, Easing::EASE_OUT));
    /// Small control state changes (segmented control thumb, toggles): 100 ms, no bounce.
    pub const FAST: Spring = Spring::new(0.10, 0.0);
    /// Scrim fades and overlay opacity: 120 ms, no bounce.
    pub const OVERLAY: Spring = Spring::new(0.12, 0.0);
    /// Continuity growth (inline Remove confirm, sheet height between Settings and Add account):
    /// 150 ms, no bounce.
    pub const STANDARD: Spring = Spring::new(0.15, 0.0);
    /// Cuts (place swaps, key-repeat actions).
    pub const INSTANT: Spring = Spring::NONE;
}

/// rune-kit's palette kit for a look, retinted with these colours so the kit's own controls
/// (segmented controls, text fields, scroll bars) sit on the same page.
pub fn kit(look: Look) -> Kit {
    let i = palette(look);
    let mut k = Kit::from_palette_focus(PaletteSeed { bg: i.page, fg: i.text, accent: i.accent }, PaletteFocus::Accent);
    let c = &mut k.c;
    c.page = i.page;
    c.bg_base = i.page;
    c.bg_deep = i.sidebar;
    c.layer_01 = i.raised;
    c.layer_02 = i.chip;
    c.surface_raised = i.raised;
    c.surface_raised_base = i.raised;
    c.bg_button_neutral = i.raised;
    c.text_base = i.text;
    c.text_strong = i.text;
    c.text_muted = i.muted;
    c.text_weak = i.muted;
    c.text_faint = i.faint;
    c.icon_base = i.text;
    c.icon_muted = i.muted;
    c.icon_faint = i.faint;
    c.icon_weaker = i.faint;
    c.border_muted = i.rule;
    c.border_weak = i.rule;
    c.border_strong = i.rule;
    c.hover = i.hover;
    c.surface_hover = i.hover;
    c.pressed = i.pressed;
    c.bg_accent = i.accent;
    c.text_accent = i.accent;
    c.icon_accent = i.accent;
    c.border_focus = i.accent;
    c.border_active = i.accent;
    // An overlay's scrim is one clear step over the page in either mode.
    c.scrim = if look.dark { oklcha(0.0, 0.0, 0.0, 0.42) } else { oklcha(0.18, 0.01, 285.0, 0.14) };
    k.radius.md = 8.0;
    k.radius.lg = 12.0;
    k.motion.control = motion::FAST;
    k.motion.overlay = motion::OVERLAY;
    k.motion.disclosure = motion::STANDARD;
    k
}

/// One idea of "chosen" for every segmented control, in both themes (92): equal segments on a
/// track a step below the page; the chosen one a step above it (`Ink::chosen`), edged
/// (`chosen_edge`: 3:1 or more against the track with Increase Contrast), its label in full ink
/// at 600, the others in the secondary tone. The chosen cell slides between segments. One Tab
/// stop; the arrows move and pick. Settings' choices and the add-account form's Security use it;
/// search's scope draws its two words with the same colours (`chosen_style`).
pub struct Segmented {
    labels: Vec<String>,
    selected: Option<usize>,
    width: Option<f32>,
    label: Option<String>,
    pick: Option<SegmentPick>,
    /// The arrows only move; Space or a click picks.
    pressed: bool,
}

type SegmentPick = Box<dyn Fn(usize) -> Box<dyn FnOnce(El) -> El>>;

/// The track's inset round the segments.
const SEG_INSET: f32 = 2.0;
const SEG_H: f32 = 30.0;

impl Segmented {
    pub fn new<S: AsRef<str>>(labels: &[S], selected: Option<usize>) -> Segmented {
        Segmented { labels: labels.iter().map(|l| l.as_ref().to_owned()).collect(), selected, width: Some(232.0), label: None, pick: None, pressed: false }
    }
    /// For a choice an arrow key shouldn't make (one that opens the mail to other devices): the
    /// arrows only move, Space or a click picks.
    pub fn picked_by_pressing(mut self) -> Self {
        self.pressed = true;
        self
    }
    /// The choice's accessible name ("Mode").
    pub fn label(mut self, l: impl Into<String>) -> Self {
        self.label = Some(l.into());
        self
    }
    /// Width in points; `None` fills the parent.
    pub fn width(mut self, w: Option<f32>) -> Self {
        self.width = w;
        self
    }
    pub fn on_pick<S: 'static>(mut self, f: impl Fn(&mut S, usize, &mut rune::Tx) + Clone + 'static) -> Self {
        self.pick = Some(Box::new(move |i| {
            let f = f.clone();
            Box::new(move |e: El| e.on_press_tx(move |s: &mut S, tx: &mut rune::Tx| f(s, i, tx)))
        }));
        self
    }
    pub fn build(self, k: &Kit) -> El {
        let i = ink(k.dark);
        let n = self.labels.len().max(1);
        let mut root = row().role(if self.pressed { "group" } else { "radiogroup" }).focus_group().h(SEG_H).padding(SEG_INSET).center_y().radius(8.0).fill(i.track);
        if let Some(l) = self.label {
            root = root.label(l);
        }
        root = match self.width {
            Some(w) => root.w(w),
            None => root.w_full(),
        };
        let cell = SEG_H - 2.0 * SEG_INSET;
        // The chosen cell slides between segments where the width is known; else each chosen
        // segment carries it.
        let sliding = self.width.zip(self.selected).map(|(w, sel)| {
            let seg = (w - 2.0 * SEG_INSET) / n as f32;
            el().key("indicator").w(seg).h(cell).absolute(SEG_INSET + seg * sel as f32, SEG_INSET).radius(6.0).fill(i.chosen).border(1.0, i.chosen_edge).token_motion(k.motion.control).a11y_hidden()
        });
        root = root.children(sliding);
        let slides = self.width.is_some();
        for (n_at, l) in self.labels.into_iter().enumerate() {
            let on = self.selected == Some(n_at);
            let (font, color) = chosen_style(on);
            let mut label = text(l.clone()).key("label").font(font).color(color).truncate().a11y_hidden();
            if !on {
                label = label.group_color(i.text);
            }
            let mut seg = row()
                .key(format!("segment{n_at}"))
                .role(if self.pressed { "button" } else { "radio" })
                .label(l)
                .checked(on)
                .position_in_set(n_at + 1, n)
                .focusable(true)
                .focus_selected(on)
                .focus_ring(2.0, 1.0, i.accent)
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .h(cell)
                .px(10.0)
                .center()
                .radius(6.0)
                .cursor(rune::Cursor::Pointer)
                .child(label);
            if on && !slides {
                seg = seg.fill(i.chosen).border(1.0, i.chosen_edge);
            }
            if !on {
                seg = seg.hover(i.hover).press(i.pressed);
            }
            if let Some(p) = &self.pick {
                seg = p(n_at)(seg);
            }
            root = root.child(seg);
        }
        root
    }
}

/// A choice's words, chosen or not: full ink at 600, or the secondary tone at 400 (92).
pub fn chosen_style(on: bool) -> (TextStyle, Color) {
    let i = ink(look().dark);
    if on { (weight(ty::UI, 600.0), i.text) } else { (ty::UI, i.muted) }
}

/// The type roles every layout shares, in the system font (SF on macOS, Segoe UI on Windows,
/// Inter where there's none).
pub mod ty {
    use rune::TextStyle;

    /// Controls and secondary lines.
    pub const UI: TextStyle = TextStyle::new(13.5, 400.0).lh(19.0);
    pub const UI_MEDIUM: TextStyle = TextStyle::new(13.5, 520.0).lh(19.0);
    /// Words in a bar or menu: a step up from UI.
    pub const CONTROL: TextStyle = TextStyle::new(14.0, 450.0).lh(20.0);
    /// Section headings (a list's days).
    pub const HEADING: TextStyle = TextStyle::new(13.0, 600.0).lh(18.0);
    /// Dates, counts and quiet labels.
    pub const META: TextStyle = TextStyle::new(13.0, 400.0).lh(17.0).features("'tnum' 1");
    /// The navigation's rows, and the current one.
    pub const NAV: TextStyle = TextStyle::new(14.0, 450.0).lh(20.0);
    pub const NAV_CURRENT: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0);
    /// The list's name over it ("Inbox").
    pub const TITLE: TextStyle = TextStyle::new(19.0, 680.0).lh(24.0).tracking(-0.2);
    /// The start of a conversation's newest message under its subject.
    pub const PREVIEW: TextStyle = TextStyle::new(14.0, 400.0).lh(20.0);
    /// Keycaps.
    pub const KEY: TextStyle = TextStyle::new(11.0, 520.0).lh(12.0);
    /// The command menu's search line.
    pub const SEARCH: TextStyle = TextStyle::new(16.0, 400.0).lh(22.0);
    /// A conversation row's sender and subject.
    pub const ROW: TextStyle = TextStyle::new(14.5, 400.0).lh(20.0);
    /// The inbox's splits in the band, and the one on screen (or a place's name).
    pub const TAB: TextStyle = TextStyle::new(15.0, 450.0).lh(20.0);
    pub const TAB_ON: TextStyle = TextStyle::new(15.0, 620.0).lh(20.0);
}

pub fn weight(style: TextStyle, weight: f32) -> TextStyle {
    TextStyle { weight, ..style }
}

/// Every layout's top band: the macOS traffic lights centre in it.
pub const BAND: f32 = 52.0;
/// The frame's band: the traffic lights' strip, then its row of controls.
pub const HEAD: f32 = 84.0;
/// The traffic lights' strip over it.
pub const LIGHTS: f32 = 40.0;

/// The frame's measures, in zoomed points: the list's edges and columns at this frame's width
/// (set by the view before anything is built), and the right column's.
pub mod frame {

    /// The right column comes in at this window width, at least this wide.
    pub const SIDE_FROM: f32 = 1080.0;
    pub const SIDE: f32 = 280.0;
    /// Its share of the window past that, as Superhuman's context pane keeps about a quarter, up to
    /// a width its lines still fill.
    pub const SIDE_SHARE: f32 = 0.25;
    pub const SIDE_MAX: f32 = 400.0;
    /// The right column's width in a window this wide (where it shows).
    pub fn side(window: f32) -> f32 {
        (window * SIDE_SHARE).floor().clamp(SIDE, SIDE_MAX)
    }
    pub const SIDE_PAD: f32 = 20.0;
    /// Below this width rows take two lines (a phone's browser).
    pub const PHONE: f32 = 520.0;

    thread_local! {
        static WIDTH: std::cell::Cell<f32> = const { std::cell::Cell::new(1000.0) };
    }
    /// The list's width this frame; the view sets it before building anything.
    pub fn set_width(w: f32) {
        WIDTH.set(w);
    }
    pub fn width() -> f32 {
        WIDTH.get()
    }
    pub fn phone() -> bool {
        width() < PHONE
    }
    thread_local! {
        static TOUCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    /// The pointer is a finger (a page on a phone or a tablet): nothing can be hovered.
    pub fn set_touch(on: bool) {
        TOUCH.set(on);
    }
    /// No pointer to hover with, and no keys to show.
    pub fn touch() -> bool {
        phone() || TOUCH.get()
    }
    /// The pointer is a finger, whatever the width: a narrow window on a computer still has keys.
    pub fn finger() -> bool {
        TOUCH.get()
    }
    thread_local! {
        static SAFE: std::cell::Cell<[f32; 4]> = const { std::cell::Cell::new([0.0; 4]) };
    }
    /// What a phone's status bar, home indicator and corners take of the window: top, right,
    /// bottom, left (zero on a Mac).
    pub fn set_safe(insets: [f32; 4]) {
        SAFE.set(insets);
    }
    pub fn safe() -> [f32; 4] {
        SAFE.get()
    }
    thread_local! {
        static CARET: std::cell::Cell<Option<[f32; 4]>> = const { std::cell::Cell::new(None) };
    }
    /// The composer's caret in the window, as last drawn, on a page with a keyboard that comes up
    /// over it.
    pub fn set_caret(at: Option<[f32; 4]>) {
        CARET.set(at);
    }
    pub fn caret() -> Option<[f32; 4]> {
        CARET.get()
    }
    /// A control's square, and the band's row: a finger's on a phone's width or a touch screen.
    pub fn target() -> f32 {
        if touch() { 40.0 } else { 32.0 }
    }
    thread_local! {
        static LIGHTS: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    }
    /// Whether the macOS traffic lights sit over the content this frame (not in full screen,
    /// where the band needs no strip of their own over its controls).
    pub fn set_lights(on: bool) {
        LIGHTS.set(on);
    }
    pub fn lights() -> bool {
        LIGHTS.get()
    }
    thread_local! {
        static BODY: std::cell::Cell<f32> = const { std::cell::Cell::new(800.0) };
    }
    /// The height under the band this frame.
    pub fn set_body(h: f32) {
        BODY.set(h);
    }
    pub fn body() -> f32 {
        BODY.get()
    }
    /// Between a row's fill and the list's edges.
    pub fn inset() -> f32 {
        if phone() { 6.0 } else if width() < 760.0 { 10.0 } else { 16.0 }
    }
    /// A row's own padding, inside its fill: before the unread dot's column, and at its end.
    pub fn pad() -> f32 {
        if phone() { 6.0 } else { 8.0 }
    }
    /// The unread dot's column.
    pub fn dot() -> f32 {
        if phone() { 20.0 } else if width() < 760.0 { 30.0 } else { 36.0 }
    }
    /// The dot's centre from the list's edge: the band's first glyph stands over it.
    pub fn dot_x() -> f32 {
        inset() + pad() + dot() / 2.0
    }
    /// Where a row's text starts, from the list's edge: headings and the band's words too.
    pub fn text_x() -> f32 {
        inset() + pad() + dot()
    }
    /// From a row's last character to the list's edge.
    pub fn end() -> f32 {
        if phone() { 16.0 } else if width() < 760.0 { 24.0 } else { 34.0 }
    }
    /// The sender's column: about a fifth of the list, as Superhuman's (188 px of a 918 px list,
    /// 402 of 1,890), held between 132 and 320.
    pub fn sender() -> f32 {
        (width() * 0.21).clamp(132.0, 320.0).floor()
    }
}

pub fn measured(inner: El, measure: f32, side: f32) -> El {
    row()
        .w_full()
        .px(side)
        .child(el().grow(1.0).a11y_hidden())
        .child(inner.w_full().max_w(measure + 24.0))
        .child(el().grow(1.0).a11y_hidden())
}

// ---------------------------------------------------------------------------------------------
// Reading (ui/reader-craft): the conversation reader's own sizes. Every layout's reader takes its
// body type and measure from here, by the width of the pane it's given; the layouts keep their
// own titles and sender type (`layout::ReaderLook`).

/// The reader's sizes.
pub mod reading {
    use rune::TextStyle;

    /// Message text where the pane has room: 15/24, about 80 characters to a line at `MEASURE`
    /// (Text size zooms it: 13.5, 15, 17 and 18.75 points; Larger is 17/28, the old default,
    /// through `BODY_LARGER`).
    pub const BODY: TextStyle = TextStyle::new(15.0, 400.0).lh(24.0);
    /// The body at Text size Larger, so the 1.1 zoom gives exactly 17/28.
    pub const BODY_LARGER: TextStyle = TextStyle::new(15.5, 400.0).lh(25.5);
    /// Message text in a narrow pane (under `NARROW` points of text).
    pub const BODY_NARROW: TextStyle = TextStyle::new(14.5, 400.0).lh(23.0);
    /// Quoted history, once unfolded: a step down and back.
    pub const QUOTE: TextStyle = TextStyle::new(14.0, 400.0).lh(22.0);
    pub const QUOTE_NARROW: TextStyle = TextStyle::new(13.5, 400.0).lh(21.0);
    /// The text measure where the pane has room, at every width past that: Superhuman's own
    /// (its thread is 640 px + 8rem, a card 640 px + 4rem with 2rem of padding: part 1's
    /// superhuman.md), so a 600 point newsletter sits in it with air either side and prose runs
    /// about 85 characters.
    pub const MEASURE: f32 = 640.0;
    /// The least margin either side of the reading column, which is centred in the reader pane:
    /// 48, 32 under 760 points of pane, 20 under 560. The list's text edge and the band take
    /// the same (docs/style.md, "Gutter").
    pub const GUTTER: f32 = 48.0;
    pub const GUTTER_MID: f32 = 32.0;
    /// Text narrower than this takes the narrow body.
    pub const NARROW: f32 = 560.0;
    /// The title in a narrow pane.
    pub const TITLE_NARROW: TextStyle = TextStyle::new(19.0, 400.0).lh(28.0);
    /// A message's sender.
    pub const SENDER: TextStyle = TextStyle::new(14.5, 600.0).lh(21.0);
    /// A folded message's line.
    pub const FOLDED: TextStyle = TextStyle::new(14.0, 400.0).lh(20.0);
    /// The space between paragraphs, as a share of the body's line height.
    pub const PARAGRAPH: f32 = 0.5;
    /// The page's margins either side of the text column, at least and at most.
    pub const MARGIN_MIN: f32 = 20.0;
}
