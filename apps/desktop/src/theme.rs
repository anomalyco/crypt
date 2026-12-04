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
//!
//! The layout is Superhuman-informed and the identity is Crypt's own (Ryan, 2026-12-01): Slate's
//! grounds are the measured pair it started from (dark #27292D over #18191A, light white over
//! #FAFCFF) with Increase Contrast off, its tones are raised where WCAG AA needs it (the table
//! above [`tones`]), and focus, switches and the one solid action use Crypt's own roles (the
//! accent, `primary`). OpenCode keeps its palette on the same roles.

use std::cell::{Cell, RefCell};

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
    // Tooltips in the look's own mode (`tip` / `on_tip`: the raised surface in dark, the text's
    // ink in light), 12/20 at 600, radius 4, 8 from their element, fading in over 200 ms and gone
    // at once. Rune's padding is symmetric, so Superhuman's 6 / 7 / 3 is 7 by 4.5 (the same height).
    let i = palette(look);
    let (cap, on_cap) = if dark { (i.chip, Color::WHITE.alpha(0.9)) } else { (i.chip, i.text) };
    cx.help_look(
        rune::HelpLook::system(dark)
            .fill(i.tip)
            .ink(i.on_tip)
            .ring(0.0, Color::TRANSPARENT)
            .radius(radius::CARD)
            .padding(7.0, 4.5)
            .font(ty::TIP)
            .gap(8.0)
            .fade(0.2, 0.0, 1.0)
            .shadows(shadow::menu().to_vec())
            .keycaps(cap, on_cap, ty::KEY, false),
    );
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
/// keyboard focus and text selection. In Slate the text and glyph tones are white (dark) or black
/// (light) at Superhuman's alphas, so they hold on every ground they're drawn on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ink {
    /// The page every list and conversation sits on (list, reader, header).
    pub page: Color,
    /// The right column's ground: a step off the page (right pane, shortcuts pane).
    pub sidebar: Color,
    /// Overlays (menus, settings, the notice): lighter than the page in dark mode too.
    pub raised: Color,
    /// Subjects and titles (Superhuman's 90).
    pub text: Color,
    /// Secondary words (65).
    pub muted: Color,
    /// The quietest words: the AA floor that stands in for Superhuman's 50, 40, 35, 30 and 25.
    pub faint: Color,
    /// Message text (90).
    pub body: Color,
    /// Hairlines between sections.
    pub rule: Color,
    /// A raised surface's hairline edge.
    pub edge: Color,
    pub hover: Color,
    /// The cursor's row while keys act elsewhere.
    pub selected: Color,
    /// The mail list's cursor fill (Superhuman's cursor; menus' chosen row too).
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
    /// A message card, the folded message under the pointer, the round Back button's ground.
    pub card: Color,
    /// The command menu's panel (dark in either mode).
    pub panel: Color,
    /// Sheets' and dialogs' fill: the mode's `raised` surface ([`dialog_ink`]).
    pub dialog: Color,
    /// Menus and dropdowns (their chosen row is `list_cursor`).
    pub menu: Color,
    /// The notice (toast).
    pub toast: Color,
    /// The notice's 3 pt bar for news, which also colours its action's words.
    pub toast_info: Color,
    /// The notice's bar for a problem.
    pub toast_problem: Color,
    /// The notice's bar once mail is sent.
    pub toast_sent: Color,
    /// The notice's bar when something is done.
    pub toast_done: Color,
    /// A tooltip's fill.
    pub tip: Color,
    /// A tooltip's words.
    pub on_tip: Color,
    /// Keyboard focus: focus rings and a field's underline while the keys are in it (the accent).
    pub bar: Color,
    /// The keys' underline under a message's word action (the accent).
    pub focus_bar: Color,
    /// Picked rows' fill (their words are white).
    pub picked: Color,
    /// Picked rows' bar.
    pub picked_bar: Color,
    /// Links in mail and in the app.
    pub link: Color,
    /// Rules in mail and menu dividers (heavier than `rule`, the hairline).
    pub divider: Color,
    /// A column's quiet edge (white or black at 9%).
    pub rail_edge: Color,
    /// Selected text's highlight.
    pub highlight: Color,
    /// A draft's mark.
    pub draft: Color,
    /// A reminder's (snoozed) mark.
    pub remind: Color,
    /// Errors: failed sends, a field's error bar, an address that isn't one.
    pub danger: Color,
    /// Words on a `danger` fill.
    pub on_danger: Color,
    /// List senders, the active tab, headings (Superhuman's 85).
    pub strong: Color,
    /// A message's sender in a conversation (80).
    pub name: Color,
    /// A folded message's sender and start (60).
    pub dim: Color,
    /// Glyphs at rest (Superhuman's 30, raised to 3:1).
    pub glyph: Color,
    /// Glyphs under the pointer (50).
    pub glyph_on: Color,
    /// A dialog's primary button and a checked box: `primary`.
    pub button: Color,
    /// Their words and check: `on_primary`.
    pub on_button: Color,
    /// A switch's track when on: the accent.
    pub switch_on: Color,
    /// A switch's track when off.
    pub switch_off: Color,
    /// A switch's thumb: the page's colour, 3:1 or more on either track.
    pub thumb: Color,
    /// A radio's dot and a check mark on the page: the accent.
    pub check: Color,
    /// A checkbox's frame.
    pub check_frame: Color,
    /// A field's underline at rest (`bar` when the keys are in it, `danger` on an error).
    pub underline: Color,
    /// A recipient under the pointer.
    pub chip_hover: Color,
    /// A recipient's edge.
    pub chip_edge: Color,
    /// An active filter chip: the `selected` step.
    pub filter_on: Color,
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

// Slate's inks against WCAG AA (contract.md): text 4.5:1, glyphs and focus signs (*) 3:1, on the
// page, a card, the sidebar and the list cursor's fill. Alphas are of white (dark) or black
// (light), blended in sRGB as Rune's windows (and the browser) do. Superhuman's tones under AA keep
// its fill and take the nearest passing tone; picked rows in light (white words on #54ACDC, 2.5:1)
// move the fill to #1A7CAA (4.7:1). Contrast: page / card / sidebar / cursor.
//
// role           Carbon   used      dark contrast        | Snow     used      light contrast
// text, body     .90      .90       12.1  9.6 14.4  7.5  | .90      .90       17.6 17.6 17.1 16.3
// strong         .85      .85       10.9  8.8 12.9  6.9  | .85      .85       15.1 15.1 14.7 14.2
// name           .80      .80        9.8  8.0 11.5  6.3  | .80      .80       12.6 12.6 12.5 12.0
// muted          .65      .65        7.0  5.9  8.0  4.8  | .65      .65        7.0  7.0  6.9  6.8
// dim            .60      .62        6.6  5.5  7.4  4.6  | .60      .60        5.7  5.7  5.7  5.6
// faint          .50-.25  .55        5.4  4.7  6.1  3.9† | .50-.25  .55        4.7  4.7  4.8  4.7
// († quiet text on the cursor's fill takes dim: Ryan asked for the least raise, about 55%.)
// glyph *        .30      .43        3.9  3.5  4.2  3.0  | .30      .43        3.2  3.2  3.1  3.1
// glyph_on *     .50      .50        4.8  4.2  5.2  3.6  | .50      .50        3.9  3.9  4.0  3.9
// accent (own)   #72C0EA  #72C0EA    7.2  5.7  8.8  4.4  | AA blue  #036CA4    5.7  5.7  5.5  5.3
// link           #54ACDC  #54ACDC    5.8  4.5  7.0  --   | AA blue  #036CA4    5.7  5.7  5.5  5.3
// draft          #6EBD77  #7CCC85    7.5  5.9  9.1  4.5  | #6EBD77  #30803E    4.9  4.9  4.8  4.5
// remind         #CE9ECE  #DBABDB    7.5  5.9  9.1  4.5  | #CE9ECE  #8E618E    4.9  4.9  4.8  4.6
// danger         #EF8E8E  #FFA1A0    7.5  5.9  9.1  4.5  | #EF8E8E  #AF5557    4.9  4.9  4.8  4.6
// bar, focus_bar, check * are the accent (rows above): Crypt's sign for keyboard focus.
// check_frame *  #999999  #999999    5.1  4.0  6.2  3.1  | #999999  #8E8E8E    3.3  3.3  3.2  3.0
//
// The accent holds 4.4:1 on the cursor fill as the unread dot (3:1); links never sit on it. On
// their own fills: keycaps' 80 on chip #555B64 5.1, on #ABB7C5 7.6; picked rows' white on
// rgba(57,97,132,.4) over the page 10.8; on_danger #27292D on #FFA1A0 7.5, white on #AF5557 4.9
// (white on #EF8E8E 2.4); the notice's 70 on #464B53 5.3, its action toast_info #54ACDC ->
// #6DC4F5 4.5 (light #1E7EAC on white 4.5), its bars 3:1 on the notice (light problem #EF8E8E ->
// #D8797A, sent #AC88E6 -> #A783E1, done #6AC692 -> #49A674).
// Crypt's own roles: dialogs and sheets on `raised` (#363A40 in dark, white in light), so the
// dark inks hold there as on a card (text 9.6, muted 5.9, faint 4.7, glyph 3.5, the accent 5.7,
// check_frame 4.0); faint under a row's hover (#3F4349) is 4.3, so quiet words on a hovered row
// take dim. Buttons are `primary`: dark #484A4F with on_primary #EEF0F4 7.8 (text .90 on it 7.6),
// light #1E1F22 with white 16.5. Switches: the accent with a thumb in the page's colour, #27292D
// on #72C0EA 7.3 and on the off track #8F969A 4.9; white on #036CA4 5.7 and on #8F969A 3.0.
// Tooltips: text .90 on #363A40 9.6; white on light's #1A1A1A 17.6. filter_on is `selected`
// (white 7.5% over the page, #37393D: faint 4.8; ink 7.5% in light, #EEEEEF: faint 4.6).
// Increase Contrast raises each tone (dark text .96, muted .75, faint .72, glyph .55; light text
// .95, muted .72, faint .65, glyph .55), steps each colour 0.06 of oklch lightness away from the
// grounds, doubles the hairlines and moves the cursor fill to #4D525B / #E9EDF5.

/// A built-in's tones in a mode. Each meets the module's contrast targets on every ground (the
/// themes kit's design.py models these numbers; the app's own trees confirm them).
fn tones(theme: Theme, dark: bool) -> Tones {
    let t = |page, sidebar, raised, grey, [text, body, muted, faint]: [f32; 4], over, own, shift| Tones { page, sidebar, raised, grey, text, body, muted, faint, over, own, shift };
    match (theme, dark) {
        // Superhuman's classic pair, measured (ref-superhuman/live): a white list and a blue-white
        // #fafcff side, a sky blue; in dark the #27292d list over a deeper #18191a side, the blue
        // at #72c0ea. [`superhuman`] puts each measured role on its exact sRGB value.
        (Theme::Slate, false) => t((1.0, 0.0, 0.0), (0.9904, 0.0045, 258.3), (1.0, 0.0, 0.0), (0.006, 260.0), [0.24, 0.25, 0.46, 0.50], (0.22, 0.02, 262.0), (0.51, 0.12, 242.0), -0.015),
        (Theme::Slate, true) => t((0.2805, 0.0079, 264.4), (0.2127, 0.0025, 247.9), (0.347, 0.0118, 258.4), (0.006, 265.0), [0.955, 0.925, 0.835, 0.755], (1.0, 0.0, 0.0), (0.7734, 0.0978, 233.5), 0.07),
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
            ..Ink::default()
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
            ..Ink::default()
        }
    };
    // The roles Superhuman's layout adds (contract.md), from the theme's own palette: surfaces a
    // step off its page, marks in its own accent's family, text tones between its greys.
    let d = look.dark;
    let pick = |dark: Color, light: Color| if d { dark } else { light };
    let (_, _, oh) = m.own;
    let family = |l: f32, c: f32| oklch(l, c, oh);
    let mark = |l: f32, c: f32, h: f32| more(look.contrast, oklch(l, c, h), d);
    let (tl, ml, fl) = (lch_of(ink.text).0, lch_of(ink.muted).0, lch_of(ink.faint).0);
    // Glyphs at rest hold 3:1 on the cursor's row; under the pointer, halfway to muted.
    let gl = if d { fl - v(0.11, 0.0) } else { fl + v(0.10, 0.0) };
    ink.card = pick(tinted(pl + 0.065), tinted(pl));
    ink.panel = pick(tinted(pl + 0.25), lch(tones(look.theme.base, true).page));
    ink.dialog = ink.raised;
    ink.menu = ink.raised;
    ink.toast = ink.raised;
    // Tooltips in the look's own mode: the raised surface with text in dark; in light the text's
    // ink as a fill with the page's colour on it.
    ink.tip = pick(ink.raised, grey(tl));
    ink.on_tip = pick(ink.text, tinted(pl));
    // Keyboard focus is the accent (Crypt's rule: it marks unread, keyboard focus and selection).
    ink.bar = ink.accent;
    ink.focus_bar = ink.accent;
    ink.picked = pick(oklcha(0.45, 0.07, oh, 0.4), family(0.55, 0.11));
    ink.picked_bar = pick(family(0.55, 0.108), family(0.46, 0.10));
    ink.link = ink.accent;
    ink.divider = pick(grey(pl + 0.22), tinted(pl - 0.048));
    ink.rail_edge = fill(v(0.09, 0.18));
    ink.highlight = ink.accent.alpha(0.3);
    ink.draft = pick(mark(0.70, 0.127, 147.0), mark(0.48, 0.127, 147.0));
    ink.remind = pick(mark(0.72, 0.086, 326.0), mark(0.50, 0.086, 326.0));
    ink.danger = pick(mark(0.72, 0.118, 20.0), mark(0.50, 0.118, 20.0));
    ink.on_danger = pick(tinted(pl), oklch(1.0, 0.0, 0.0));
    ink.toast_info = ink.accent;
    ink.toast_problem = ink.danger;
    ink.toast_sent = pick(mark(0.70, 0.12, 300.0), mark(0.55, 0.15, 300.0));
    ink.toast_done = ink.draft;
    ink.strong = grey(ml + (tl - ml) * 0.8);
    ink.name = grey(ml + (tl - ml) * 0.6);
    ink.dim = grey(fl + (ml - fl) * 0.4);
    ink.glyph = grey(gl);
    ink.glyph_on = grey((gl + ml) / 2.0);
    ink.button = ink.primary;
    ink.on_button = ink.on_primary;
    // On is the accent; the thumb is the page's colour, dark on dark's light accents and white on
    // light's deep ones, so it holds 3:1 on either track (more contrast moves the off track away).
    ink.switch_on = ink.accent;
    ink.switch_off = grey(if d { v(0.65, 0.71) } else { v(0.65, 0.59) });
    ink.thumb = ink.page;
    ink.check = ink.accent;
    ink.check_frame = grey(if d { v(0.62, 0.70) } else { v(0.62, 0.55) });
    ink.underline = fill(v(0.10, 0.20));
    ink.chip_hover = pick(tinted(pl + 0.19), tinted(pl - 0.02));
    ink.chip_edge = pick(tinted(pl + 0.235), tinted(pl - 0.035));
    ink.filter_on = ink.selected;
    if look.theme.base == Theme::Slate {
        superhuman(&mut ink, look, file.is_none_or(|f| !f.contains_key(&Token::Page)));
    }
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
        // The text tones Superhuman adds between text and muted follow it too.
        ink.strong = c;
        ink.name = c;
    }
    if let Some(c) = set(Token::Muted) {
        ink.dim = c;
    }
    // Overlays: the dialog's fill (a file's dialogs keep its own look), menus and the notice.
    if let Some(c) = set(Token::Raised) {
        ink.dialog = c;
        ink.menu = c;
        ink.toast = c;
    }
    if let Some(c) = set(Token::Accent)
        && look.accent == own
    {
        ink.link = c;
        ink.toast_info = c;
        ink.check = c;
        ink.highlight = c.alpha(0.3);
        ink.bar = c;
        ink.focus_bar = c;
        ink.switch_on = c;
    }
    if let Some(c) = set(Token::Page) {
        ink.thumb = c;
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

/// A colour as measured, `0xRRGGBB` in sRGB at alpha `a`: drawn, it lands on the same 8-bit value.
fn srgb(hex: u32, a: f32) -> Color {
    let ch = |shift: u32| rune::color::srgb_decode(((hex >> shift) & 0xff) as f32 / 255.0);
    Color { r: ch(16), g: ch(8), b: ch(0), a }
}

/// Increase Contrast's step for a coloured ink (`on`): 0.06 of oklch lightness further from the
/// grounds, lighter or darker, its chroma and alpha kept.
fn more(on: bool, c: Color, lighter: bool) -> Color {
    if !on {
        return c;
    }
    let (l, ch, h) = lch_of(c);
    oklcha(if lighter { (l + 0.06).min(0.97) } else { (l - 0.06).max(0.2) }, ch, h, c.a)
}

/// Slate's measured roles: Superhuman's Carbon in dark and Snow in light (contract.md, spec.md
/// §4.3–4.4, spec-gaps.md), each on its exact sRGB value with Increase Contrast off, except the
/// tones AA raises (the table above [`tones`]). Focus, buttons, switches and tooltips are Crypt's own
/// roles (the accent, `primary`, the raised surface), not Superhuman's lavender and light dialogs.
/// `surfaces`: false when a theme file moved the page, so the fills a step off it keep the
/// derivation's.
fn superhuman(ink: &mut Ink, look: Look, surfaces: bool) {
    let d = look.dark;
    let up = look.contrast;
    let v = |base: f32, more: f32| if up { more } else { base };
    let pick = |dark: u32, light: u32| srgb(if d { dark } else { light }, 1.0);
    // Coloured inks: Increase Contrast moves them a step away from the grounds.
    let mark = |dark: u32, light: u32| more(up, pick(dark, light), d);
    // Text and glyph tones: white (dark) or black (light) at Superhuman's alphas.
    let over = if d { Color::WHITE } else { Color::BLACK };
    let tone = |dark: (f32, f32), light: (f32, f32)| {
        let (base, more) = if d { dark } else { light };
        over.alpha(v(base, more))
    };
    if surfaces {
        ink.page = pick(0x27292D, 0xFFFFFF);
        ink.sidebar = pick(0x18191A, 0xFAFCFF);
        // Raised surfaces (dialogs and sheets, tooltips in dark) at the card's step: one clear
        // step off the page, and off the page under the dialog's scrim (#141516).
        ink.raised = pick(0x363A40, 0xFFFFFF);
        ink.dialog = ink.raised;
        ink.thumb = ink.page;
        ink.card = pick(0x363A40, 0xFFFFFF);
        ink.panel = pick(0x686D77, 0x1A1A1A);
        ink.chip = pick(0x555B64, 0xABB7C5);
        ink.list_cursor = if up { pick(0x4D525B, 0xE9EDF5) } else { pick(0x464B53, 0xF4F6FB) };
        ink.menu = pick(0x27292D, 0xFFFFFF);
        ink.toast = pick(0x464B53, 0xFFFFFF);
        ink.chip_hover = pick(0x555B64, 0xFAFAFA);
        ink.chip_edge = pick(0x636973, 0xF3F3F3);
        ink.picked = if d { srgb(0x396184, 0.4) } else { srgb(0x1A7CAA, 1.0) };
    }
    ink.text = tone((0.90, 0.96), (0.90, 0.95));
    ink.body = ink.text;
    ink.strong = tone((0.85, 0.93), (0.85, 0.92));
    ink.name = tone((0.80, 0.90), (0.80, 0.90));
    ink.muted = tone((0.65, 0.75), (0.65, 0.72));
    ink.dim = tone((0.62, 0.72), (0.60, 0.68));
    // 55% holds 4.5:1 on the page, a card and the sidebar; on the list cursor's fill (the cursor's
    // row, the notice) quiet text takes `dim`, which holds it there.
    ink.faint = tone((0.55, 0.72), (0.55, 0.65));
    ink.glyph = tone((0.43, 0.55), (0.43, 0.55));
    ink.glyph_on = tone((0.50, 0.70), (0.50, 0.70));
    ink.rule = if d { over.alpha(v(0.086, 0.172)) } else { srgb(if up { 0xDBDBDB } else { 0xEDEDED }, 1.0) };
    ink.divider = mark(0x5F6165, 0xEDEDED);
    ink.rail_edge = over.alpha(v(0.09, 0.18));
    ink.underline = over.alpha(v(0.10, 0.20));
    // Slate's own accent is Superhuman's blue (light keeps Slate's AA blue); another chosen
    // accent keeps its tuning, and links follow it.
    if look.accent == Theme::Slate.accent() {
        if d {
            ink.accent = mark(0x72C0EA, 0x72C0EA);
        }
        ink.link = if d { mark(0x54ACDC, 0x54ACDC) } else { ink.accent };
    } else {
        ink.link = ink.accent;
    }
    ink.highlight = if d { srgb(0x6A86AD, 0.996) } else { ink.accent.alpha(0.3) };
    ink.bar = ink.accent;
    ink.focus_bar = ink.accent;
    ink.picked_bar = mark(0x237AA9, 0x006087);
    ink.draft = mark(0x7CCC85, 0x30803E);
    ink.remind = mark(0xDBABDB, 0x8E618E);
    ink.danger = mark(0xFFA1A0, 0xAF5557);
    ink.on_danger = pick(0x27292D, 0xFFFFFF);
    ink.toast_info = mark(0x6DC4F5, 0x1E7EAC);
    ink.toast_problem = mark(0xEF8E8E, 0xD8797A);
    ink.toast_sent = mark(0xAC88E6, 0xA783E1);
    ink.toast_done = mark(0x6AC692, 0x49A674);
    // Tooltips in the look's own mode: the raised surface with the text's tone in dark; in light
    // the text's ink laid flat on the page (#1A1A1A) with the page's colour on it.
    ink.tip = if d { ink.raised } else { flatten(ink.text, ink.page) };
    ink.on_tip = if d { ink.text } else { ink.page };
    ink.button = ink.primary;
    ink.on_button = ink.on_primary;
    // On is the accent with a thumb in the page's colour; off a mid grey that holds 3:1 under
    // either thumb (dark's #27292D 4.9:1, light's white 3.0:1).
    ink.switch_on = ink.accent;
    ink.switch_off = mark(0x8F969A, 0x8F969A);
    ink.check = ink.accent;
    ink.check_frame = mark(0x999999, 0x8E8E8E);
    ink.filter_on = ink.selected;
}

/// `top` (straight alpha) laid on the opaque `ground` as Rune's windows blend, in sRGB: an opaque
/// colour that looks the same there.
fn flatten(top: Color, ground: Color) -> Color {
    let mix = |t: f32, g: f32| rune::color::srgb_decode(top.a * rune::color::srgb_encode(t) + (1.0 - top.a) * rune::color::srgb_encode(g));
    Color { r: mix(top.r, ground.r), g: mix(top.g, ground.g), b: mix(top.b, ground.b), a: 1.0 }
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

    /// Superhuman's travel curve, expo-out: `cubic-bezier(.19, 1, .22, 1)`.
    pub const EXPO_OUT: Easing = Easing::cubic(0.19, 1.0, 0.22, 1.0);
    /// The list cursor's fill sliding to its row (the pointer moves it too): 256 ms expo-out.
    pub const CURSOR: Anim = Anim::new(Curve::tween(0.256, EXPO_OUT));
    /// The focused message's bar moving to its message: 254 ms expo-out.
    pub const FOCUS_BAR: Anim = Anim::new(Curve::tween(0.254, EXPO_OUT));
    /// Glyph opacity (rest to under the pointer) and button fills: 150 ms ease.
    pub const FADE: Anim = Anim::new(Curve::tween(0.15, Easing::EASE));
    /// A dialog's scrim fading in and out: 200 ms ease.
    pub const SCRIM: Anim = Anim::new(Curve::tween(0.20, Easing::EASE));
    /// The unread dot growing from nothing: 300 ms with a little overshoot.
    pub const DOT: Anim = Anim::new(Curve::tween(0.30, Easing::cubic(0.38, 0.87, 0.64, 1.65)));
    /// A switch's thumb: 100 ms ease.
    pub const SWITCH: Anim = Anim::new(Curve::tween(0.10, Easing::EASE));
    /// The folders drawer sliding in: 200 ms ease.
    pub const DRAWER: Anim = Anim::new(Curve::tween(0.20, Easing::EASE));
    /// A tooltip fading in (it goes at once): 200 ms ease.
    pub const TIP_IN: Anim = Anim::new(Curve::tween(0.20, Easing::EASE));
}

/// Superhuman's shadows (contract.md, spec-gaps.md), as layers for `El::box_shadow` in CSS order;
/// [`apply`] paints a set. No gradients.
pub mod shadow {
    use rune::{Color, El, Shadow};

    const fn s(y: f32, blur: f32, spread: f32, a: f32) -> Shadow {
        Shadow { x: 0.0, y, blur, spread, color: Color { r: 0.0, g: 0.0, b: 0.0, a }, inset: false }
    }

    /// Paints `layers` on `e`.
    pub fn apply(e: El, layers: &[Shadow]) -> El {
        layers.iter().fold(e, |e, s| e.box_shadow(*s))
    }
    /// A message card (and the composer's): 0 0 20 black 3% and 0 6 32 black 10% in dark; 0 2 8
    /// black 20% and 0 0 0.5 black 10% in light.
    pub fn card(dark: bool) -> &'static [Shadow] {
        const DARK: &[Shadow] = &[s(0.0, 20.0, 0.0, 0.03), s(6.0, 32.0, 0.0, 0.1)];
        const LIGHT: &[Shadow] = &[s(2.0, 8.0, 0.0, 0.2), s(0.0, 0.5, 0.0, 0.1)];
        if dark { DARK } else { LIGHT }
    }
    /// A folded message under the pointer: 0 2 20 black 20%.
    pub fn folded() -> &'static [Shadow] {
        const S: &[Shadow] = &[s(2.0, 20.0, 0.0, 0.2)];
        S
    }
    /// The command menu's panel: OpenCode's shadow-lg, deepened for the dark panel: 0 16 48 -6
    /// black 45%, 0 6 12 -2 black 30%, 0 1 2.5 black 30%. Its edge is the panel's border
    /// (`commands::EDGE`): a black shadow alone is lost on the dark cards under it.
    pub fn panel() -> &'static [Shadow] {
        const S: &[Shadow] = &[s(16.0, 48.0, -6.0, 0.45), s(6.0, 12.0, -2.0, 0.3), s(1.0, 2.5, 0.0, 0.3)];
        S
    }
    /// A dialog or sheet on its scrim: 0 2 0 black 10% (spec-gaps' measured dialog).
    pub fn dialog() -> &'static [Shadow] {
        const S: &[Shadow] = &[s(2.0, 0.0, 0.0, 0.1)];
        S
    }
    /// A round button's ground (the reader's Back): 0 0 6 black 15%, 0 0 0.5 black 10%.
    pub fn rail() -> &'static [Shadow] {
        const S: &[Shadow] = &[s(0.0, 6.0, 0.0, 0.15), s(0.0, 0.5, 0.0, 0.1)];
        S
    }
    /// Menus, dropdowns and tooltips: 0 2 12 black 5%, 0 2 4 black 10%.
    pub fn menu() -> &'static [Shadow] {
        const S: &[Shadow] = &[s(2.0, 12.0, 0.0, 0.05), s(2.0, 4.0, 0.0, 0.1)];
        S
    }
    /// The notice: 0 6 30 2 black 4% and 20%.
    pub fn toast() -> &'static [Shadow] {
        const S: &[Shadow] = &[s(6.0, 30.0, 2.0, 0.04), s(6.0, 30.0, 2.0, 0.2)];
        S
    }
    /// The folders drawer: 0 0 30 black in dark, black 10% in light.
    pub fn drawer(dark: bool) -> &'static [Shadow] {
        const DARK: &[Shadow] = &[s(0.0, 30.0, 0.0, 1.0)];
        const LIGHT: &[Shadow] = &[s(0.0, 30.0, 0.0, 0.1)];
        if dark { DARK } else { LIGHT }
    }
}

/// rune-kit's palette kit for a look, retinted with these colours so the kit's own controls
/// (segmented controls, text fields, menus, tooltips, scroll bars) sit on the same page, in the
/// same type.
pub fn kit(look: Look) -> Kit {
    kit_with(look, palette(look))
}

/// [`kit`] for a look, kept while it stays (a few looks at once: the window's, a dialog's, the
/// command menu's dark one).
pub fn kit_for(look: Look) -> Kit {
    cached((look, false), || kit(look))
}

/// The look a dialog or sheet draws in: the current one, in every theme (dark dialogs in dark).
pub fn dialog_look() -> Look {
    look()
}

/// A dialog's colours: the look's own, on the dialog's fill (`Ink::dialog`, the mode's raised
/// surface: Slate's #363A40 in dark, white in light).
pub fn dialog_ink() -> Ink {
    let i = palette(look());
    Ink { page: i.dialog, raised: i.dialog, ..i }
}

/// The kit for a dialog's contents ([`dialog_ink`]), kept while the look stays.
pub fn dialog_kit() -> Kit {
    cached((look(), true), || kit_with(dialog_look(), dialog_ink()))
}

fn cached(key: (Look, bool), make: impl FnOnce() -> Kit) -> Kit {
    thread_local! {
        static KITS: RefCell<Vec<((Look, bool), Kit)>> = const { RefCell::new(Vec::new()) };
    }
    KITS.with_borrow_mut(|kits| {
        if let Some((_, k)) = kits.iter().find(|(at, _)| *at == key) {
            return k.clone();
        }
        let k = make();
        if kits.len() >= 6 {
            kits.remove(0);
        }
        kits.push((key, k.clone()));
        k
    })
}

fn kit_with(look: Look, i: Ink) -> Kit {
    let mut k = Kit::from_palette_focus(PaletteSeed { bg: i.page, fg: i.text, accent: i.accent }, PaletteFocus::Accent);
    let c = &mut k.c;
    c.page = i.page;
    c.bg_base = i.page;
    c.bg_deep = i.sidebar;
    // Menus' surface (and the compact tooltip's, which parts paint with `Ink::tip`).
    c.layer_01 = i.menu;
    c.layer_02 = i.chip;
    c.surface_raised = i.menu;
    c.surface_raised_hover = i.list_cursor;
    c.surface_raised_base = i.raised;
    c.bg_button_neutral = i.raised;
    c.text_base = i.text;
    c.text_strong = i.strong;
    c.text_muted = i.muted;
    c.text_weak = i.dim;
    c.text_faint = i.faint;
    c.icon_base = i.glyph_on;
    c.icon_muted = i.glyph;
    c.icon_faint = i.glyph;
    c.icon_weaker = i.glyph;
    c.border_muted = i.rule;
    c.border_weak = i.rule;
    c.border_strong = i.divider;
    c.hover = i.hover;
    c.surface_hover = i.hover;
    c.pressed = i.pressed;
    c.bg_accent = i.accent;
    c.text_accent = i.accent;
    c.icon_accent = i.accent;
    // Keyboard focus is the accent (`bar`).
    c.border_focus = i.bar;
    c.border_active = i.bar;
    c.danger.fg = i.danger;
    c.danger.icon = i.danger;
    // An overlay's scrim: Superhuman's black 50% in Slate; elsewhere one clear step over the page.
    c.scrim = if look.theme.base == Theme::Slate {
        srgb(0x000000, 0.5)
    } else if look.dark {
        oklcha(0.0, 0.0, 0.0, 0.42)
    } else {
        oklcha(0.18, 0.01, 285.0, 0.14)
    };
    k.elevation.floating = shadow::menu().to_vec();
    k.elevation.md = shadow::menu().to_vec();
    let t = &mut k.ty;
    t.ui = ty::UI;
    t.ui_medium = ty::UI_MEDIUM;
    t.ui_compact = ty::CONTROL;
    t.small = ty::UI;
    t.small_medium = ty::UI_MEDIUM;
    t.body = TextStyle::new(14.0, 400.0).lh(20.0);
    t.body_medium = TextStyle::new(14.0, 600.0).lh(20.0);
    t.text_small = ty::UI;
    t.text_small_medium = ty::UI_MEDIUM;
    t.text_xsmall = ty::UI;
    t.text_xsmall_medium = ty::UI_MEDIUM;
    t.mono = ty::MONO;
    k.radius.sm = radius::ROW;
    k.radius.md = radius::CARD;
    k.radius.lg = radius::CARD;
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
        let mut root = row().role(if self.pressed { "group" } else { "radiogroup" }).focus_group().h(SEG_H).padding(SEG_INSET).center_y().radius(radius::CARD).fill(i.track);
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
            el().key("indicator").w(seg).h(cell).absolute(SEG_INSET + seg * sel as f32, SEG_INSET).radius(radius::KEY).fill(i.chosen).border(1.0, i.chosen_edge).token_motion(k.motion.control).a11y_hidden()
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
                .radius(radius::KEY)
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
/// Inter where there's none), the command menu's too; the platform's mono (`ui-monospace`) only
/// for `MONO`. Superhuman's 12 / 14 / 16 / 21 scale (contract.md "Type"); its 700 is a semibold,
/// so 600 here. Tracking is in points: 0.017em of 12 is 0.204.
pub mod ty {
    use rune::TextStyle;

    /// General UI text: settings rows, menus' secondary lines, notices, labels, the list's snippet.
    pub const UI: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
    /// The same at 600: names, a search suggestion, a pane's group label.
    pub const UI_MEDIUM: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
    /// Controls' words: buttons, fields, the kit's menus.
    pub const CONTROL: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
    /// Section headings (a list's days), the reader's status line.
    pub const HEADING: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
    /// Dates, counts and quiet labels: the list's time.
    pub const META: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0).tracking(0.204).features("'tnum' 1");
    /// The navigation's rows, and the current one.
    pub const NAV: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
    pub const NAV_CURRENT: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
    /// The list's name over it ("Inbox"), as Superhuman's split names.
    pub const TITLE: TextStyle = TextStyle::new(16.0, 400.0).lh(24.0);
    /// A pane's heading (the right pane, Settings, the keys for picked rows).
    pub const PANE: TextStyle = TextStyle::new(16.0, 400.0).lh(24.0);
    /// The start of a conversation's newest message under its subject (the list's snippet).
    pub const PREVIEW: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
    /// Keycaps.
    pub const KEY: TextStyle = TextStyle::new(12.0, 600.0).lh(12.0);
    /// Search's input line.
    pub const SEARCH: TextStyle = TextStyle::new(16.0, 400.0).lh(24.0);
    /// A conversation row's sender (at 600) and subject.
    pub const ROW: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
    /// The inbox's splits in the header. The one on screen is heavier, with the sliding mark under
    /// it (`shell/zen.rs` sets its weight; `TAB_ON` is kept for callers that draw a plain tab).
    pub const TAB: TextStyle = TextStyle::new(16.0, 400.0).lh(24.0);
    pub const TAB_ON: TextStyle = TextStyle::new(16.0, 400.0).lh(24.0);
    /// A split's count beside its name.
    pub const COUNT: TextStyle = TextStyle::new(12.0, 400.0).lh(24.0).features("'tnum' 1");
    /// The platform's mono at the UI size.
    pub const MONO: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0).mono();
    /// A command menu sub-view's name (Remind me, Label, Move, Snippets, Send later).
    pub const COMMAND_TITLE: TextStyle = TextStyle::new(14.0, 400.0).lh(20.0);
    /// What's typed in the command menu.
    pub const COMMAND_INPUT: TextStyle = TextStyle::new(21.0, 400.0).lh(28.0);
    /// A command menu row.
    pub const COMMAND_ROW: TextStyle = TextStyle::new(16.0, 400.0).lh(20.0);
    /// A command menu row's description.
    pub const COMMAND_DETAIL: TextStyle = TextStyle::new(14.0, 400.0).lh(20.0);
    /// A dialog's title.
    pub const DIALOG_TITLE: TextStyle = TextStyle::new(16.0, 400.0).lh(20.0);
    /// A dialog's rows and footer note.
    pub const DIALOG_ROW: TextStyle = TextStyle::new(12.0, 400.0).lh(20.0);
    /// A dialog button's words, as written: the UI's medium.
    pub const BUTTON: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
    /// The composer's To, Cc, Bcc and From rows and its subject.
    pub const FIELD: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0);
    /// A tooltip.
    pub const TIP: TextStyle = TextStyle::new(12.0, 600.0).lh(20.0);
    /// The notice's words, and its action's word (as written).
    pub const TOAST: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
    pub const TOAST_ACTION: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
    /// A menu's or dropdown's row.
    pub const MENU: TextStyle = TextStyle::new(13.0, 400.0).lh(28.0);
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

/// Corner radii (points at 1x): mail rows 2, keycaps 3, every surface and control 4 (the notice
/// included), the keys' underline 1. Icon-only buttons, faces, the unread dot and other status
/// dots are full circles (`size / 2.0`); a provider logo keeps its own tile's radius.
pub mod radius {
    /// Mail list rows and the cursor's fill; picked rows (square where two touch); the open-quote
    /// "…" chip.
    pub const ROW: f32 = 2.0;
    /// Keycaps.
    pub const KEY: f32 = 3.0;
    /// Surfaces and controls: message cards, folded-message rows, attachment tiles and their
    /// pictures, ⌘K, sheets and dialogs, menus and pop-ups, the notice, fields, buttons with a
    /// fill, segmented controls, the reply box, chips and tags.
    pub const CARD: f32 = 4.0;
    /// The keys' underline under a word action; progress tracks and the tab's underline.
    pub const BAR: f32 = 1.0;
}

/// The frame's measures, in zoomed points: the list's edges and columns at this frame's width
/// (set by the view before anything is built), and the right column's.
pub mod frame {

    /// The content pane's least width (Superhuman's `min-width: 520px`).
    pub const CONTENT_MIN: f32 = 520.0;
    /// The right pane: `clamp(260px, 423px, 99px + 17.595vw)` (spec §0.2).
    pub const SIDE: f32 = 260.0;
    pub const SIDE_MAX: f32 = 423.0;
    /// The right pane comes in where the content pane's least and its own least fit (520 + 260).
    pub const SIDE_FROM: f32 = CONTENT_MIN + SIDE;
    /// The right pane's width in a window this wide (where it shows), in whole points.
    pub fn side(window: f32) -> f32 {
        (99.0 + 0.17595 * window).clamp(SIDE, SIDE_MAX).round()
    }
    /// The right pane's own sides (Superhuman's 2rem).
    pub fn side_pad() -> f32 {
        2.0 * rem()
    }
    /// The right column's padding as other parts set it (search's tips, the Files line).
    pub const SIDE_PAD: f32 = 20.0;
    /// Below this width rows take two lines (a phone's browser).
    pub const PHONE: f32 = 520.0;
    /// The unread dot across, and its centre's distance before the rows' text (spec §1.2).
    pub const DOT: f32 = 6.64;
    pub const DOT_FROM_TEXT: f32 = 9.16;
    /// The list's header block under the lights' strip (spec §1.1): 32 over its 24 pt line of
    /// tabs, 20 under it.
    pub const HEADER: f32 = 76.0;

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
    thread_local! {
        static WINDOW: std::cell::Cell<f32> = const { std::cell::Cell::new(1280.0) };
    }
    /// The whole window's width this frame (the list's and the right pane's together); the view
    /// sets it before building anything.
    pub fn set_window(w: f32) {
        WINDOW.set(w);
    }
    pub fn window() -> f32 {
        WINDOW.get()
    }
    thread_local! {
        static SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
    }
    /// The window's pixel scale times zoom this frame; the view sets it before building anything.
    pub fn set_scale(s: f32) {
        SCALE.set(s);
    }
    pub fn scale() -> f32 {
        SCALE.get()
    }
    /// Superhuman's rem at this frame's window width: its spacing follows the window (text sizes
    /// don't). "2rem" is `2.0 * rem()`.
    pub fn rem() -> f32 {
        rem_for(window())
    }
    /// The rem at a window this wide: 18 over 1680, 17 to 1680, 15 to 1440, 13.5 to 1280, 12 to
    /// 1152 (where the list rows' left padding becomes a fixed 44), 10 to 1024.
    pub fn rem_for(width: f32) -> f32 {
        if width > 1680.0 {
            18.0
        } else if width > 1440.0 {
            17.0
        } else if width > 1280.0 {
            15.0
        } else if width > 1152.0 {
            13.5
        } else if width > 1024.0 {
            12.0
        } else {
            10.0
        }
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
    /// The traffic lights' strip over the list and the right pane (the window's
    /// caption buttons' on Windows): it drags the window and holds nothing else. None where the
    /// window draws its decorations outside (Linux) or has no lights over it (full screen).
    pub fn strip() -> f32 {
        let lights = !cfg!(target_os = "linux") && lights();
        (if lights { super::LIGHTS } else { 0.0 }) + safe()[0]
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
    /// Between a row's fill and the list's edges: Superhuman's list is 6 in from its pane.
    pub fn inset() -> f32 {
        6.0
    }
    /// A row's padding before its text: Superhuman's 3.5rem, a fixed 44 from 1152 pt of window
    /// down (a phone's width keeps its own).
    pub fn lead() -> f32 {
        if phone() {
            pad() + dot()
        } else if window() <= 1152.0 {
            44.0
        } else {
            3.5 * rem()
        }
    }
    /// A row's own padding, inside its fill, before the unread dot's column.
    pub fn pad() -> f32 {
        if phone() { 6.0 } else { lead() - dot() }
    }
    /// The unread dot's column: twice the dot's centre's distance from the text, so the dot
    /// centres 9.16 before it.
    pub fn dot() -> f32 {
        if phone() { 20.0 } else { 2.0 * DOT_FROM_TEXT }
    }
    /// The dot's centre from the list's edge.
    pub fn dot_x() -> f32 {
        inset() + pad() + dot() / 2.0
    }
    /// Where a row's text starts, from the list's edge: the header's tabs, headings and the
    /// lines over the list too.
    pub fn text_x() -> f32 {
        inset() + pad() + dot()
    }
    /// From a row's last character to the list's edge: the row's 2rem - 6 and the list's 6.
    pub fn end() -> f32 {
        if phone() { 16.0 } else { 2.0 * rem() }
    }
    /// The sender's column, its 2rem of right padding in it: 22.5% of a row's inner width
    /// (Superhuman's `flex: 1 1 22.5%`; a phone's width keeps a fifth of the list).
    pub fn sender() -> f32 {
        if phone() { (width() * 0.21).clamp(132.0, 320.0).floor() } else { 0.225 * (width() - text_x() - end()) }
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

    /// Message text where the pane has room: Superhuman's 14/24 (Text size zooms it).
    pub const BODY: TextStyle = TextStyle::new(14.0, 400.0).lh(24.0);
    /// The body at Text size Larger, in the same proportion to `BODY` as before (15.5/25.5 to
    /// 15/24).
    pub const BODY_LARGER: TextStyle = TextStyle::new(14.0 * 15.5 / 15.0, 400.0).lh(25.5);
    /// Message text in a narrow pane (under `NARROW` points of text), as 14.5/23 was to 15/24.
    pub const BODY_NARROW: TextStyle = TextStyle::new(14.0 * 14.5 / 15.0, 400.0).lh(23.0);
    /// Quoted history, once unfolded: the body's size, drawn in a quieter tone.
    pub const QUOTE: TextStyle = TextStyle::new(14.0, 400.0).lh(24.0);
    pub const QUOTE_NARROW: TextStyle = TextStyle::new(13.5, 400.0).lh(21.0 * 24.0 / 22.0);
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
    /// The reader's title: the conversation's subject.
    pub const TITLE: TextStyle = TextStyle::new(21.0, 400.0).lh(32.0);
    /// The title in a narrow pane.
    pub const TITLE_NARROW: TextStyle = TextStyle::new(19.0, 400.0).lh(28.0);
    /// A message's sender.
    pub const SENDER: TextStyle = TextStyle::new(14.0, 600.0).lh(16.0);
    /// A folded message's line.
    pub const FOLDED: TextStyle = TextStyle::new(14.0, 400.0).lh(16.0);
    /// A message's date.
    pub const DATE: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0).tracking(0.204);
    /// The space between paragraphs, as a share of the body's line height: 16 at 24.
    pub const PARAGRAPH: f32 = 16.0 / 24.0;
    /// The page's margins either side of the text column, at least and at most.
    pub const MARGIN_MIN: f32 = 20.0;
}
