//! Search's tips in the right column, as Superhuman's search shows them: while the search field
//! has the keys, what the field takes, each an example and what it finds (only what the engine
//! reads: mail/find.rs). Once the keys go to the results, the column is the person's again.

use rune::{El, col, row, text};
use rune_kit::Kit;

use crate::mail::Mail;
use crate::theme::{self, frame as f, ty};

/// A line (Superhuman's tips: a 32 pt pitch), and the column what's typed takes (171).
const ROW_H: f32 = 32.0;
const TYPED_W: f32 = 171.0;

/// Each tip: what's typed, and what it finds.
const TIPS: [(&str, &str); 10] = [
    ("from:ana", "From someone called Ana"),
    ("from:me", "Mail you sent"),
    ("to:ana", "To someone called Ana"),
    ("\"exact words\"", "Those words together"),
    ("has:attachment", "With attachments"),
    ("subject:lunch", "Lunch in the subject"),
    ("in:sent", "In Sent"),
    ("is:unread", if cfg!(target_os = "macos") { "Unread conversations (⇧U)" } else { "Unread conversations (Shift+U)" }),
    ("is:starred", if cfg!(target_os = "macos") { "Starred conversations (⇧S)" } else { "Starred conversations (Shift+S)" }),
    ("older_than:1y", "More than a year old"),
];

/// The tips, while search is open with its field holding the keys; None otherwise (and for a
/// split of the person's own, which is a list, not a search).
pub fn search(k: &Kit, mail: &Mail) -> Option<El> {
    mail.finder().filter(|f| f.in_field && f.split.is_none())?;
    let i = theme::ink(k.dark);
    // The pane's padding (32 / 2rem, as its other lists), its heading 24 over the lines.
    let mut list = col().key("search-tips").role("list").label("Search tips").w_full().px(2.0 * f::rem()).pt(32.0).pb(24.0).transition(rune::Transition::none()).instant_changes();
    list = list.child(text("Tips").key("tips-heading").font(ty::PANE).color(i.strong).pb(16.0).role("heading").level(2).label("Tips"));
    for (n, (typed, finds)) in TIPS.iter().enumerate() {
        list = list.child(
            row()
                .key(format!("tip-{n}"))
                .role("listitem")
                .label(format!("{typed}: {finds}"))
                .w_full()
                .h(ROW_H)
                .center_y()
                .child(text((*typed).to_owned()).font(ty::UI_MEDIUM).color(i.muted).truncate().w(TYPED_W).shrink().min_w(0.0).a11y_hidden())
                .child(text((*finds).to_owned()).font(ty::UI).color(i.muted).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden()),
        );
    }
    Some(list)
}
