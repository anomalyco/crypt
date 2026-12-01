//! The add-your-mail sheet turning a provider's: the motion it moves on and the two pieces Rune
//! doesn't carry, a label whose changed words swap and a line of help that swaps to another.
//!
//! The order (one change, the main part first): the logo grows in and the sheet takes the
//! provider's tint together (`REVEAL`), the button's words with them (a sign-in button's own
//! logo `WORDS_AFTER` later), the line of help last (`LINE_AFTER`, once the button has made its
//! room). Words and lines that replace others `swap`: the old ones go in the frame they're
//! replaced and the new rise in, never over them. Springs without bounce, timed by duration; a
//! change mid-flight retargets (Rune's springs carry their velocity). The person's typing never
//! moves anything: the sheet follows a frame after it (`App::magic_tick`). Under Reduce Motion
//! Rune drops the travel and scale and keeps a short fade.

use rune::{Color, El, Spring, SpringPair, TextStyle, Transition, Vec2, row, text};

/// The logo's entrance and the sheet's tint.
pub const REVEAL: Spring = Spring::new(0.32, 0.0);
/// Words and lines rolling in.
pub const WORDS: Spring = Spring::new(0.28, 0.0);
/// What leaves: quicker than what comes.
pub const LEAVE: Spring = Spring::new(0.18, 0.0);
/// The logo travelling from the sheet to the new account's name.
pub const FLIGHT: Spring = Spring::new(0.45, 0.0);
/// The logo travelling from the field to the next step's address line (a short way).
pub const STEP: Spring = Spring::new(0.32, 0.0);
/// How much later a sign-in button's logo grows in than the field's.
pub const WORDS_AFTER: f32 = 0.05;
/// How much later the line of help comes than the logo.
pub const LINE_AFTER: f32 = 0.08;
/// How far a rolling word or line travels (points).
const ROLL: f32 = 7.0;
/// A word, line or sentence coming in where another was.
pub const SWAP: Spring = Spring::new(0.16, 0.0);

/// In from a few points below, fading, on a short spring; the one it replaces is gone in that
/// frame, so old and new words never show over each other (N7).
pub fn swap() -> Transition {
    Transition::offset(0.0, ROLL).combined(Transition::opacity()).springs(SpringPair::new(SWAP, Spring::NONE))
}

/// A label whose words that change swap in, the others staying put: "Continue" to
/// "Continue with Google" brings in "with Google", and on to "Continue with Microsoft" only the
/// last word. Each word is kept by its place and itself; the row's width leads (it springs a
/// little ahead of the words, so they never squeeze). A label that doesn't change draws as one.
pub fn words(key: &str, label: &str, font: TextStyle, color: Color, delay: f32) -> El {
    let parts: Vec<&str> = label.split(' ').filter(|w| !w.is_empty()).collect();
    let n = parts.len();
    // Gone with its step at once: only a change inside it moves.
    let mut r = row().key(key.to_owned()).center_y().width_leads().animated_changes().transition(Transition::none()).a11y_hidden();
    for (i, w) in parts.iter().enumerate() {
        // The space goes with the word before it (a no-break one, so it's measured).
        let shown = if i + 1 < n { format!("{w}\u{a0}") } else { (*w).to_owned() };
        r = r.child(text(shown).key(format!("{i}-{w}")).font(font).color(color).transition(swap()).enter_delay(delay));
    }
    r
}

/// One line of help under a field, its room kept whether or not there's anything to say (no
/// jump when there is). A new sentence takes the old one's place in a frame and rises in,
/// `LINE_AFTER` later (a line that replaces another waits too: this doesn't know there was one).
pub fn line(key: &str, words: Option<String>, font: TextStyle, color: Color, height: f32, inset: f32) -> El {
    let mut r = row().key(key.to_owned()).w_full().h(height).animated_changes().transition(Transition::none());
    if let Some(w) = words {
        let k = format!("{key}-{}", w.len() as u64 * 131 + w.bytes().fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b))));
        r = r.child(text(w).key(k).font(font).color(color).truncate().pin(Some(inset), Some(0.0), Some(inset), None).transition(swap()).enter_delay(LINE_AFTER));
    }
    r
}

/// The logo's entrance: it grows from the field's end and settles; it leaves the same way,
/// quicker. Keyed by provider, so another provider's logo replaces it rather than morphing.
pub fn logo_in(logo: El) -> El {
    logo.transition(Transition::scale_anchor(0.55, Vec2::new(1.0, 0.5)).springs(SpringPair::new(REVEAL, LEAVE))).animated_changes()
}

/// A sign-in button's logo arriving with its words: it grows in place, the words making room.
pub fn lead_in(logo: El) -> El {
    logo.transition(Transition::scale(0.6).springs(SpringPair::new(REVEAL, LEAVE))).enter_delay(WORDS_AFTER).animated_changes()
}
