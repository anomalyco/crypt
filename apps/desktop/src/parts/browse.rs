//! The attachment browser's view (mail/browse.rs has its state): the files as tiles in the
//! list's place, newest first under month headings, each with its picture or its kind's glyph,
//! its name, and who sent it when; the band's title; and the right column's line for a person's
//! files. Tiles in the reader's attachment-tile style (Superhuman's): the chip's fill at radius 4,
//! the picture over a bar at the foot with the name, the kind and a download glyph; headings in
//! the list's, all on the list's text edges.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use inbox_api::FileHit;
use rune::{El, GrowthSpec, Icon, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::host::Host;
use crate::mail::browse::{Act, Place};
use crate::mail::{Event, Mail, files};
use crate::parts::notice;
use crate::parts::thread::{file_name, file_size, kind, note_file_rect};
use crate::theme::{self, frame as f, ty};

/// The grid's scroll view: it takes the keys while the browser is open.
pub const GRID_KEY: &str = "files-grid";
/// The virtual rows' element (headings and rows of tiles).
pub const ROWS_KEY: &str = "files-rows";

/// A tile's least width, the room between tiles, and its foot bar's padding.
const TILE_MIN: f32 = 176.0;
const GAP: f32 = 8.0;
const PAD: f32 = 10.0;
/// The foot bar: 8 over and under its two 12/16 lines.
const BAR_PAD: f32 = 8.0;
/// A heading over a month's tiles: the list's day heading (spec §1.2), 22 over its 16 pt line,
/// 10 under.
const HEADING_TOP: f32 = 22.0;
const HEADING_BOTTOM: f32 = 10.0;

/// A download's glyph: an arrow down to a line (Crypt's own).
static DOWNLOAD: Icon = Icon {
    name: "inbox-download",
    view: 16.0,
    body: r#"<path d="M8 2.5V10M4.75 6.75L8 10L11.25 6.75M3 13.25H13" stroke="currentColor" stroke-width="1.25" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
/// What the right column's rows' fills reach past its text (as aside.rs).
const REACH: f32 = 10.0;

/// One of the grid's virtual rows: a month's heading, or a row of tiles (indexes into the
/// place's files).
enum Line {
    Heading { label: String, first: bool },
    Tiles(Range<usize>),
}

/// The grid's rows as built for this view, with each row's key.
struct Model {
    rows: Vec<(String, Line)>,
}

impl Model {
    /// The files under month headings, `cols` tiles to a row.
    fn build(mail: &Mail, place: &Place, cols: usize) -> Model {
        let clock = mail.clock();
        let mut rows = Vec::new();
        let mut month: Option<String> = None;
        let mut start = 0;
        let flush = |rows: &mut Vec<(String, Line)>, from: usize, to: usize| {
            let mut at = from;
            while at < to {
                let end = (at + cols).min(to);
                rows.push((format!("tiles-{cols}-{at}"), Line::Tiles(at..end)));
                at = end;
            }
        };
        for (n, hit) in place.files.iter().enumerate() {
            let label = clock.month_heading(hit.date_ms);
            if month.as_deref() != Some(label.as_str()) {
                flush(&mut rows, start, n);
                start = n;
                let first = rows.is_empty();
                rows.push((format!("month-{n}"), Line::Heading { label: label.clone(), first }));
                month = Some(label);
            }
        }
        flush(&mut rows, start, place.files.len());
        Model { rows }
    }

    /// The tiles in these virtual rows (a run of headings alone: none).
    fn tiles(&self, r: Range<usize>) -> Range<usize> {
        let mut lo: Option<usize> = None;
        let mut hi = 0;
        for (_, line) in self.rows.iter().skip(r.start).take(r.end.saturating_sub(r.start)) {
            if let Line::Tiles(t) = line {
                lo = Some(lo.map_or(t.start, |l| l.min(t.start)));
                hi = hi.max(t.end);
            }
        }
        match lo {
            Some(lo) => lo..hi,
            None => 0..0,
        }
    }
}

thread_local! {
    /// The last view's rows, for `reveal_key`, with what they were built from (the place's
    /// revision, the columns and the clock's day): built again only when one of those changes.
    static MODEL: RefCell<Option<Rc<Model>>> = const { RefCell::new(None) };
    static BUILT: Cell<Option<(u64, usize, i64)>> = const { Cell::new(None) };
    /// Tiles in a row as last laid out.
    static COLUMNS: Cell<usize> = const { Cell::new(1) };
    /// Where the pointer last moved the cursor from (window points): a tile sliding under a
    /// still pointer doesn't take it.
    static POINTER: Cell<Option<[f32; 2]>> = const { Cell::new(None) };
}

/// The grid's width as last laid out (the list's before its first layout), less the list's text
/// edges either side.
fn inner_width() -> f32 {
    let width = rune::memo::layout_size(GRID_KEY).map_or(f::width(), |[w, _]| w);
    (width - f::text_x() - f::end()).max(TILE_MIN)
}

/// How many tiles a row holds, and how wide each is.
fn measure() -> (usize, f32) {
    let inner = inner_width();
    let cols = (((inner + GAP) / (TILE_MIN + GAP)).floor() as usize).max(1);
    let w = (inner - GAP * (cols - 1) as f32) / cols as f32;
    (cols, w)
}

/// A tile's height at width `w`: the picture's box, and the foot bar's two lines under it.
fn tile_height(w: f32) -> f32 {
    (w * PICTURE).round() + bar_height()
}

/// The picture's box: the tile's width, this much of it tall.
const PICTURE: f32 = 0.625;

/// The foot bar's height: its padding and two 12/16 lines.
fn bar_height() -> f32 {
    2.0 * BAR_PAD + 2.0 * ty::UI.line_height
}

/// The browser in the list's place: an absolute layer over the list on the page's colour.
pub fn layer(s: &App, k: &Kit) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    let layer = col().key("files-layer").transition(rune::Transition::none()).instant_changes().absolute(0.0, 0.0).w_full().h_full();
    let Some(place) = mail.browse_place() else { return layer };
    // The keys stay with the place whatever it shows (Escape goes back).
    let held = || col().key(GRID_KEY).role("listbox").label(place.title.clone()).focusable(true).no_focus_ring().w_full().h_full();
    // While its files are being found, what was there stays (the layer holds the keys alone, with
    // no page of its own): the files take its place in one frame, never after a blank one.
    if !place.answered {
        return layer.child(held());
    }
    let frame = layer.fill(i.page);
    if place.failed {
        let words = "Couldn't list these files.";
        let line = text(words).font(ty::UI).color(i.faint).wrap().role("status").label(words);
        let again = quiet_button(k, "files-again", "Try again", Event::Files(Act::TryAgain));
        return frame.child(held().center().pb(80.0).gap(10.0).child(line).child(again));
    }
    if place.files.is_empty() {
        let words = place.empty_words();
        let line = text(words.clone()).font(ty::UI).color(i.faint).wrap().role("status").label(words);
        return frame.child(held().center().pb(80.0).child(line));
    }
    let (cols, tile_w) = measure();
    COLUMNS.with(|c| c.set(cols));
    // Month headings for thousands of files are worth building once, not every frame.
    let made = (mail.browse_rev(), cols, mail.clock().now_ms / 86_400_000);
    let kept = MODEL.with_borrow(|m| m.clone()).filter(|_| BUILT.with(Cell::get) == Some(made));
    let model = kept.unwrap_or_else(|| {
        let m = Rc::new(Model::build(mail, place, cols));
        MODEL.with_borrow_mut(|slot| *slot = Some(m.clone()));
        BUILT.with(|b| b.set(Some(made)));
        m
    });
    let kit = k.clone();
    let (keys, built, seen) = (model.clone(), model.clone(), model.clone());
    // The list's days have 22 pt over them, a touch less compact and more roomy.
    let top = HEADING_TOP + match mail.view().density {
        inbox_core::Density::Compact => -4.0,
        inbox_core::Density::Default => 0.0,
        inbox_core::Density::Roomy => 4.0,
    };
    let rows = col()
        .key(ROWS_KEY)
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            model.rows.len(),
            tile_height(tile_w) + GAP,
            move |_s: &App, n| Cow::Owned(keys.rows.get(n).map(|(key, _)| key.clone()).unwrap_or_default()),
            move |s: &App, n| match built.rows.get(n) {
                Some((key, Line::Heading { label, first })) => heading(&kit, key, label, if *first { 6.0 } else { top }),
                Some((key, Line::Tiles(r))) => tiles_row(&kit, &s.mail, key, r.clone(), tile_w),
                None => col(),
            },
        )
        .virtual_rows_version((mail.browse_rev(), mail.revisions().reader, mail.files().pictures_ready(), theme::look(), cols, tile_w.to_bits()))
        .on_visible_rows(move |s: &mut App, r: Range<usize>| {
            s.mail.browse_visible(seen.tiles(r));
            false
        });
    // A notice's room under the last row, always, as the list's is.
    let content = col().key("files-column").w_full().pt(4.0).pb(notice::LIST_ROOM).child(rows);
    let grid = col()
        .key(GRID_KEY)
        .transition(rune::Transition::none())
        .role("listbox")
        .label(place.title.clone())
        .active_descendant(tile_key(place.at))
        .focusable(true)
        .no_focus_ring()
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_edge_fade(24.0)
        // Space is Quick Look on the cursor's file; the app's commands have every other key.
        .on_key(|s: &mut App, ev: &rune::KeyEvent, tx: &mut Tx| {
            let plain = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.shift);
            if plain && matches!(&ev.key, rune::Key::Text(t) if t == " ") {
                s.send(Event::Files(Act::Look), tx);
                return true;
            }
            false
        })
        .child(content);
    frame.child(k.scroll_bar(grid))
}

/// A month's heading in the list's own heading type (12/16 at 600, the quiet tone), on the rows'
/// text edge where the tiles start.
fn heading(k: &Kit, key: &str, label: &str, top: f32) -> El {
    let i = theme::ink(k.dark);
    let line = ty::HEADING.line_height;
    let words = row().h(line).pl(f::text_x()).center_y().role("heading").label(label.to_owned()).child(text(label.to_owned()).font(ty::HEADING).color(i.faint).a11y_hidden());
    col().key(key.to_owned()).w_full().h(top + line + HEADING_BOTTOM).pt(top).child(words)
}

/// A row of tiles on the list's text edges.
fn tiles_row(k: &Kit, mail: &Mail, key: &str, r: Range<usize>, w: f32) -> El {
    let Some(place) = mail.browse_place() else { return col().key(key.to_owned()) };
    let tiles = r.filter_map(|n| place.files.get(n).map(|hit| tile(k, mail, place, n, hit, w)));
    row().key(key.to_owned()).w_full().pl(f::text_x()).pr(f::end()).pb(GAP).gap(GAP).items_start().children(tiles)
}

/// Who sent a file: "Me", their name, or their address where they gave no name.
fn who(hit: &FileHit) -> String {
    if hit.from_me {
        return "Me".to_owned();
    }
    if hit.from.trim().is_empty() { hit.address.clone().unwrap_or_default() } else { hit.from.clone() }
}

/// One file: its picture or its kind, its name, and who sent it when (or how its download
/// stands).
fn tile(k: &Kit, mail: &Mail, place: &Place, n: usize, hit: &FileHit, w: f32) -> El {
    let i = theme::ink(k.dark);
    let state = mail.files();
    let name = file_name(&hit.name, hit.original_name.as_deref());
    let ready = match state.picture(&hit.message, &hit.part) {
        Some(files::State::Ready { path, detected, bytes, .. }) => Some((path.clone(), detected.clone().or(hit.detected.clone()), *bytes)),
        _ => None,
    };
    let mime = ready.as_ref().and_then(|(_, d, _)| d.clone()).or(hit.detected.clone()).unwrap_or_else(|| hit.mime.clone());
    let (word, glyph) = kind(&mime, &hit.name);
    let size = if hit.size == 0 { file_size(0) } else if hit.size_estimated && ready.is_none() { format!("about {}", file_size(hit.size)) } else { file_size(hit.size) };
    let from = who(hit);
    let subject = crate::words::subject(&hit.subject);
    // Gmail says a part's size as its file's; an IMAP server says it encoded, so a download's
    // progress is said in bytes alone there (as the reader's rows do).
    let sized = mail.directory().account(&hit.key.account).is_some_and(|a| a.info.kind == "google");
    let (meta, danger) = match state.state(&hit.message, &hit.part) {
        Some(files::State::Busy { want, received, total, .. }) if *want != files::Want::Peek => {
            let of = total.or(Some(hit.size).filter(|s| *s > 0));
            let words = match of {
                Some(of) if sized && of > 0 && *received > 0 && *received <= of => format!("Downloading {} of {}", file_size(*received), file_size(of)),
                _ if *received > 0 => format!("Downloading · {}", file_size(*received)),
                _ => "Downloading…".to_owned(),
            };
            (words, false)
        }
        Some(files::State::Failed { why, .. }) => (why.sentence().to_owned(), *why != files::Why::Offline),
        _ => (format!("{from} · {} · {size}", mail.clock().list_date(hit.date_ms)), false),
    };
    // The picture's box: the tile's width, over its foot bar.
    let bw = w.max(0.0);
    let bh = (bw * PICTURE).round();
    let thumb = ready.as_ref().and_then(|(path, detected, bytes)| state.thumb(path, detected.as_deref().unwrap_or(&hit.mime), *bytes));
    let inside = match thumb {
        // Cropped to cover the box, centred.
        Some((px, [pw, ph])) => {
            let s = (bw / pw).max(bh / ph);
            el().size((pw * s).round(), (ph * s).round()).pixels(&px)
        }
        None => icon(glyph, 24.0).color(i.name),
    };
    let picture = el().size(bw, bh).center().clip_rounded(0.0).child(inside).a11y_hidden();
    // The foot bar: the name, then who sent it when (or how its download stands) and the kind,
    // with the download glyph at its end. On the chip's fill only the 80 tone and up hold AA.
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(name.clone()).font(ty::UI_MEDIUM).color(i.text).truncate().w_full())
        .child(text(format!("{word} · {meta}")).font(ty::UI).color(i.name).truncate().w_full());
    // A failed download says why in the line; its glyph takes the danger colour (red words
    // don't hold AA on the chip's fill, a glyph's 3:1 does).
    let bar = row().w_full().h(bar_height()).px(PAD).gap(8.0).center_y().child(words).child(icon(&DOWNLOAD, 14.0).color(if danger { i.danger } else { i.name })).a11y_hidden();
    let label = format!("{name}, {word}, {size}, from {from}, {}, in {subject}", mail.clock().full_date(hit.date_ms));
    let rect = format!("{}/{}", hit.message, hit.part);
    let mut t = col()
        .key(tile_key(n))
        .w(w)
        .radius(theme::radius::CARD)
        .clip_rounded(theme::radius::CARD)
        .fill(i.chip)
        .role("option")
        .label(label)
        .help(format!("From {from} · {subject}"))
        .focus_selected(n == place.at)
        .position_in_set(n + 1, place.total.max(place.files.len()))
        .cursor(rune::Cursor::Pointer)
        // Where Quick Look zooms from.
        .on_layout_tx(move |_s: &mut App, r: [f32; 4], tx: &mut Tx| {
            note_file_rect(&rect, r);
            tx.live_only();
        })
        .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::Files(Act::OpenAt(n)), tx))
        .child(picture)
        .child(bar);
    // The cursor's tile: a 2 pt ring in the cursor's `bar` colour round it, its one sign (a ring,
    // not an edge bar).
    if n == place.at {
        t = t.border(2.0, i.bar);
    }
    // The pointer moves the cursor as a key does; only a move's new point counts, so a tile
    // that slides under a still pointer doesn't take it. Not under a finger, which has no hover.
    if !inbox_html_rune::touch() {
        t = t.on_pointer_move_local(move |s: &mut App, p: rune::PointerEvent, tx: &mut Tx| {
            let at = [p.window_x, p.window_y];
            if POINTER.with(|c| c.replace(Some(at))) != Some(at) {
                s.send(Event::Files(Act::To(n)), tx);
            }
        });
    }
    // A fetched file drags out to Finder or another app, as a copy under its own name.
    if let Some((path, detected, _)) = ready.filter(|_| matches!(state.state(&hit.message, &hit.part), Some(files::State::Ready { .. }))) {
        let (fname, detected) = (hit.name.clone(), detected.or(Some(hit.mime.clone())));
        t = t.drag_out(move |_: &App| files::named_copy(&path, &fname, detected.as_deref()).map(|p| rune::DragItem::new().file(p)));
    }
    t
}

/// A small text button in a status line, as the reader's "Try again".
fn quiet_button(k: &Kit, key: &str, words: &str, event: Event) -> El {
    let i = theme::ink(k.dark);
    k.interactive(
        row()
            .key(key.to_owned())
            .role("button")
            .label(words.to_owned())
            .h(24.0)
            .center_y()
            .radius(theme::radius::ROW)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.accent)
            .cursor(rune::Cursor::Pointer)
            .child(text(words.to_owned()).font(ty::UI_MEDIUM).color(i.link).a11y_hidden())
            .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(event.clone(), tx)),
    )
}

/// How many files, grouped, with "+" when there are more than were counted.
fn count_words(n: usize, capped: bool) -> String {
    let n = crate::mail::dir::grouped(n);
    if capped { format!("{n}+") } else { n }
}

/// The band's name for the place and how many files it holds.
pub fn title(k: &Kit, mail: &Mail) -> El {
    let i = theme::ink(k.dark);
    let Some(place) = mail.browse_place() else { return row().key("files-heading") };
    let name = place.title.clone();
    let count = (place.answered && !place.failed && !place.files.is_empty()).then(|| {
        let n = place.total.max(place.files.len());
        let words = count_words(n, place.capped);
        let spoken = format!("{words} {}", crate::words::plural(n, "file", "files"));
        // As a tab's count: 12/24 a point lower, 5 after the name (spec §1.1).
        text(words.clone()).key("files-count").font(ty::COUNT).color(i.faint).offset(0.0, 1.0).role("status").label(spoken)
    });
    row()
        .key("files-heading")
        .gap(5.0)
        .center_y()
        .min_w(0.0)
        .shrink()
        .child(text(name.clone()).key("files-title").font(ty::TAB_ON).color(i.strong).truncate().shrink().role("heading").label(name))
        .children(count)
}

/// The right column's line for the person's files ("Files" and how many), under their address;
/// None until counted, or when they've sent none.
pub fn aside_line(k: &Kit, mail: &Mail) -> Option<El> {
    let (n, capped) = mail.browse_count().filter(|(n, _)| *n > 0)?;
    let (name, address) = mail.person()?;
    let address = address?;
    let i = theme::ink(k.dark);
    let words = count_words(n, capped);
    let line = row()
        .key("person-files")
        .role("button")
        .label(format!("Files from {name}, {words}"))
        .w_full()
        .h(32.0)
        .px(REACH)
        .gap(12.0)
        .center_y()
        .radius(theme::radius::CARD)
        .focusable(true)
        .focus_ring(2.0, 0.0, i.accent)
        .hover(i.hover)
        .press(i.pressed)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(text("Files").font(ty::UI).color(i.text).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden())
        .child(text(words).font(ty::META).color(i.faint).a11y_hidden())
        .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::Files(Act::FromPerson { name: name.clone(), address: address.clone() }), tx));
    Some(col().key("person-files-line").w_full().px(f::SIDE_PAD - REACH).pt(14.0).child(line))
}

thread_local! {
    /// The grid asked for the keys: given again on the next poll, after a closing menu's
    /// hand-back.
    static FOCUS_DUE: Cell<bool> = const { Cell::new(false) };
}

/// The grid is to take the keys on the next poll (it just opened).
pub fn focus_soon() {
    FOCUS_DUE.with(|f| f.set(true));
}

/// Whether the grid is to take the keys now (once).
pub fn focus_due() -> bool {
    FOCUS_DUE.with(|f| f.replace(false))
}

/// Tiles in a row as last laid out (at least 1).
pub fn columns() -> usize {
    COLUMNS.with(Cell::get).max(1)
}

/// The key of the virtual row holding the tile with this key (`Effect::Reveal`), as last laid
/// out; None when it isn't one of the browser's tiles.
pub fn reveal_key(tile: &str) -> Option<String> {
    let n: usize = tile.strip_prefix("file-tile-")?.parse().ok()?;
    MODEL.with_borrow(|m| {
        m.as_ref()?.rows.iter().find_map(|(key, line)| match line {
            Line::Tiles(r) if r.contains(&n) => Some(key.clone()),
            _ => None,
        })
    })
}

/// A tile's key: "file-tile-<n>" for the file at index n.
pub fn tile_key(n: usize) -> String {
    format!("file-tile-{n}")
}
