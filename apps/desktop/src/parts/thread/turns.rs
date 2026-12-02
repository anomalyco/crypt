//! A conversation between people as turns (Settings › Inbox › Conversations › Turns, the
//! default; `Mail::turns` decides which conversations), drawn as Superhuman draws a thread: each
//! message a card (the person's own and everyone else's alike) under a small face, the name and
//! the time, then what they wrote this time in full and as written (paragraphs, blank lines,
//! lists, indentation). Quoted history, the greeting, the sign-off, a desk's footer and a phone's
//! "Sent from my iPhone" are left out; the message as it came is a press away (O, or "…", Show
//! original). What the person read above "New" folds to rows; photos sent with the mail are a
//! grid. A long conversation gathers what came before its last turns under "So far" (Shift O
//! shows everything). Campaigns, notifications and single messages never come here.

use super::*;
use inbox_api::ReaderPage;
use inbox_api::mail::FileInfo;
use inbox_core::know_text;

/// A face's size on the name's line, and the room between it and the name.
const FACE: f32 = 20.0;
const FACE_GAP: f32 = 8.0;
/// A turn's words fold under "Show more" only past this many characters, after about SHOWN of
/// them, at a paragraph's end.
const LONG_TURN: usize = 1800;
const SHOWN: usize = 1100;
/// A conversation of this many turns or more gathers its earlier ones under "So far", all but
/// the last KEEP and anything new.
const DIGEST_AT: usize = 8;
const KEEP: usize = 2;
/// A picture put inline in a person's message counts as a photo from this size (a logo in a
/// signature is smaller).
const INLINE_PHOTO: u64 = 20 * 1024;

/// A line a phone's or an app's mail program adds under the words ("Sent from my iPhone"): a
/// signature, not something the person wrote.
fn device_line(line: &str) -> bool {
    let l = line.trim().to_lowercase();
    l.len() < 64 && ["sent from my ", "get outlook for ", "enviado desde mi ", "envoyé de mon ", "von meinem ", "inviato da ", "sent from yahoo mail", "sent from mail for windows"].iter().any(|p| l.starts_with(p))
}

/// Leaves a phone's signature line ("Sent from my iPhone") out of what a message shows in full.
fn drop_device(blocks: &mut Vec<Block>) {
    while let Some(last) = blocks.last_mut() {
        if last.level != 0 || last.kind != Kind::Text {
            return;
        }
        let mut paras: Vec<String> = last.text.split("\n\n").map(str::to_owned).collect();
        let before = paras.len();
        while paras.last().is_some_and(|p| p.lines().all(|l| l.trim().is_empty() || device_line(l))) {
            paras.pop();
        }
        if paras.len() == before {
            return;
        }
        if paras.is_empty() {
            blocks.pop();
        } else {
            last.text = paras.join("\n\n");
            return;
        }
    }
}

/// A person as a turn names them: "You", else their name.
fn turn_name(mail: &Mail, account: &str, m: &ReaderMessage) -> String {
    if is_me(mail, m) { "You".to_owned() } else { sender_name(mail, account, m) }
}

fn first_name(full: &str) -> String {
    full.split_whitespace().next().unwrap_or(full).trim_end_matches(',').to_owned()
}

/// Who wrote it, for telling runs apart: the person themselves, else the sender's address.
fn who(mail: &Mail, m: &ReaderMessage) -> String {
    if is_me(mail, m) {
        return "\u{0}me".to_owned();
    }
    m.header.from.address.clone().unwrap_or_else(|| m.header.from.name.clone()).to_lowercase()
}

/// Consecutive messages from one person, within six hours of the one before: one turn. A turn
/// never spans "New" (`first_new`): what's new starts its own.
fn runs<'a>(mail: &Mail, msgs: &[&'a ReaderMessage], first_new: Option<&str>) -> Vec<Vec<&'a ReaderMessage>> {
    const GAP: i64 = 6 * 3_600_000;
    let mut out: Vec<Vec<&ReaderMessage>> = Vec::new();
    for m in msgs {
        match out.last_mut() {
            Some(run) if first_new != Some(m.header.id.as_str()) && run.last().is_some_and(|l| who(mail, l) == who(mail, m) && m.header.date - l.header.date <= GAP) => run.push(m),
            _ => out.push(vec![m]),
        }
    }
    out
}

/// Photos a person sent with their mail (pictures a campaign shows in its HTML never come here):
/// the image files, and pictures a phone put inline in the message (20 KB or more, so a logo in a
/// signature isn't one), in the order they were attached. A file only named like a picture and
/// sent as bytes of no stated kind (a few mail programs, the demo's files with nothing behind
/// them) is listed by its name instead of holding an empty tile.
pub fn photos(m: &ReaderMessage) -> Vec<&FileInfo> {
    let named = |a: &FileInfo| matches!(a.name.rsplit('.').next().map(str::to_ascii_lowercase).as_deref(), Some("jpg" | "jpeg" | "png" | "heic" | "webp" | "gif"));
    let image = |a: &FileInfo| a.mime.starts_with("image/") || (named(a) && a.mime != "application/octet-stream");
    let mut out: Vec<&FileInfo> = m.header.attachments.iter().filter(|a| image(a) && (!a.inline || a.size >= INLINE_PHOTO)).collect();
    out.sort_by_cached_key(|a| files::part_order(&a.id));
    out
}

/// A photo's pixels, once it's here and decoded at a size for the column.
fn pixels(mail: &Mail, message: &str, a: &FileInfo) -> Option<(rune::Pixels, [f32; 2])> {
    match mail.files().picture(message, &a.id) {
        Some(files::State::Ready { path, detected, bytes, .. }) => mail.files().photo(path, detected.as_deref().unwrap_or(&a.mime), *bytes),
        _ => None,
    }
}

/// One photo cropped to fill `w` × `h` (or whole, `contain`), a quiet fill until it's decoded,
/// so nothing moves when it lands. Space, Return or a press shows it (Quick Look).
#[allow(clippy::too_many_arguments)]
fn tile<S: Host>(k: &Kit, mail: &Mail, message: &str, a: &FileInfo, nth: usize, of: usize, w: f32, h: f32, contain: bool, over: Option<String>) -> El {
    let i = theme::ink(k.dark);
    let name = file_name(&a.name, a.original_name.as_deref());
    let (m_id, p_id) = (message.to_owned(), a.id.clone());
    let (km, kp) = (message.to_owned(), a.id.clone());
    let key = format!("{message}/{}", a.id);
    let mut t = el()
        .key(format!("photo-{}", a.id))
        .size(w.floor(), h.floor())
        .radius(theme::radius::CARD)
        .clip_rounded(theme::radius::CARD)
        .center()
        .role("button")
        .label(format!("Photo {nth} of {of}, {name}"))
        .help(format!("{name}: Space or a click shows it"))
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .cursor(rune::Cursor::Pointer)
        .on_layout_tx(move |_s: &mut S, r: [f32; 4], tx: &mut Tx| {
            note_file_rect(&key, r);
            tx.live_only();
        })
        .on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(Event::QuickLook(m_id.clone(), p_id.clone()), tx))
        .on_key(move |s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
            let plain = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.shift);
            if plain && (matches!(ev.key, rune::Key::Enter) || matches!(&ev.key, rune::Key::Text(t) if t == " ")) {
                s.send(Event::QuickLook(km.clone(), kp.clone()), tx);
                return true;
            }
            false
        });
    match pixels(mail, message, a) {
        Some((px, [pw, ph])) => {
            let s = if contain { (w / pw).min(h / ph) } else { (w / pw).max(h / ph) };
            t = t.child(el().size((pw * s).round(), (ph * s).round()).pixels(&px).a11y_hidden());
        }
        None => t = t.fill(i.tray),
    }
    if let Some(more) = over {
        t = t.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(rune::Color { r: 0.0, g: 0.0, b: 0.0, a: 0.55 }).center().child(text(more).font(weight(ty::TITLE, 600.0)).color(rune::Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 })).a11y_hidden());
    }
    k.interactive(t)
}

/// Photos as a grid `width` wide: one at its own shape; two side by side; three as one large and
/// two beside it; four as two by two; more as two by two with "+N" on the last.
fn grid<S: Host>(k: &Kit, mail: &Mail, message: &str, list: &[&FileInfo], width: f32) -> El {
    const GAP: f32 = 4.0;
    let n = list.len();
    let half = ((width - GAP) / 2.0).floor();
    let t = |a: &FileInfo, nth: usize, w: f32, h: f32, over: Option<String>| tile::<S>(k, mail, message, a, nth, n, w, h, false, over);
    let body = match n {
        0 => col(),
        1 => {
            let shape = pixels(mail, message, list[0]).map(|(_, [w, h])| h / w).unwrap_or(0.75);
            col().child(t(list[0], 1, width, (width * shape).clamp(160.0, 460.0), None))
        }
        2 => row().gap(GAP).child(t(list[0], 1, half, half, None)).child(t(list[1], 2, half, half, None)),
        3 => {
            let big = ((width - GAP) * 2.0 / 3.0).floor();
            let small = width - GAP - big;
            let h = (big * 0.75).floor();
            row().gap(GAP).child(t(list[0], 1, big, h, None)).child(col().gap(GAP).child(t(list[1], 2, small, ((h - GAP) / 2.0).floor(), None)).child(t(list[2], 3, small, ((h - GAP) / 2.0).floor(), None)))
        }
        _ => {
            let h = (half * 0.75).floor();
            let more = n.saturating_sub(4);
            col()
                .gap(GAP)
                .child(row().gap(GAP).child(t(list[0], 1, half, h, None)).child(t(list[1], 2, half, h, None)))
                .child(row().gap(GAP).child(t(list[2], 3, half, h, None)).child(t(list[3], 4, half, h, (more > 0).then(|| format!("+{more}")))))
        }
    };
    body.key(format!("photos-{message}")).role("group").label(if n == 1 { "1 photo".to_owned() } else { format!("{n} photos") })
}

/// Who's waiting on whom: the newest message's last ask, or that the person's own is waiting.
fn waiting(mail: &Mail, account: &str, page: &ReaderPage) -> Option<(String, String)> {
    let newest = page.messages.iter().rev().find(|m| !is_draft(mail, m))?;
    let words = turn_text(mail, newest);
    if !is_me(mail, newest) {
        let ask = know_text::last_ask(&words)?;
        return Some((format!("{} asks", first_name(&sender_name(mail, account, newest))), ask));
    }
    know_text::asks(&words).then(|| ("Waiting on".to_owned(), format!("their answer since {}", mail.clock().list_date(newest.header.date))))
}

/// Amounts named in the conversation, in order, each with who named it (a message's two or more
/// as a range, "£380 to £450").
fn amounts(mail: &Mail, account: &str, page: &ReaderPage) -> Vec<String> {
    let mut amounts: Vec<String> = vec![];
    for m in &page.messages {
        let by = if is_me(mail, m) { "you".to_owned() } else { first_name(&sender_name(mail, account, m)) };
        // A message's amounts read as a range when it names two or more ("£380 to £450").
        let (money, _days): (Vec<String>, Vec<String>) = know_text::facts(&turn_text(mail, m)).into_iter().partition(|f| {
            let lower = f.to_lowercase();
            f.chars().any(|c| matches!(c, '£' | '$' | '€' | '¥')) || lower.ends_with(" usd") || lower.ends_with(" eur") || lower.ends_with(" gbp")
        });
        let money = match money.as_slice() {
            [] => vec![],
            [one] => vec![one.clone()],
            [first, .., last] => vec![format!("{first} to {last}")],
        };
        for f in money {
            if !amounts.iter().any(|x| x.starts_with(&f)) {
                amounts.push(format!("{f} ({by})"));
            }
        }
    }
    amounts
}

/// A person's hue: the same every time for their address.
fn hue_of(key: &str) -> f32 {
    let h = key.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    (h % 360) as f32
}

/// A person's face: their picture (mail/faces.rs: Contacts, a brand's logo, BIMI, Gravatar when
/// it's on), else their initials on their own colour (theme::face).
fn face(k: &Kit, mail: &Mail, account: &str, address: &str, initials: &str, hue: f32) -> El {
    use crate::mail::faces::Face;
    let round = |e: El| e.size(FACE, FACE).radius(FACE / 2.0).clip_rounded(FACE / 2.0).center().a11y_hidden();
    match crate::mail::faces::face(mail, account, address) {
        Face::Picture(px, [w, h]) => {
            let s = (FACE / w).max(FACE / h);
            round(el()).child(el().size((w * s).round(), (h * s).round()).pixels(&px))
        }
        Face::Brand(p) => round(el()).child(crate::parts::mark::provider_mark(k, p, FACE)),
        Face::Initials => {
            let (bg, fg) = theme::face(k.dark, hue);
            round(row()).fill(bg).child(text(initials.to_owned()).font(TextStyle::new(8.5, 650.0).lh(10.0)).color(fg))
        }
    }
}

/// "10:13 AM" today, "Mon 2:04 PM" before.
fn when(mail: &Mail, ms: i64) -> String {
    let (day, time) = (mail.clock().list_date(ms), mail.clock().time(ms));
    if day == time { time } else { format!("{day} {time}") }
}

fn greet_word(line: &str) -> bool {
    let lower = line.trim().to_lowercase();
    ["hi", "hello", "hey", "dear", "hiya", "hola", "morning", "good morning"].iter().any(|g| lower == *g || lower.starts_with(&format!("{g} ")) || lower.starts_with(&format!("{g},")))
}

fn closing_word(line: &str) -> bool {
    let t = line.trim();
    let lower = t.trim_end_matches([',', '!', '.']).to_lowercase();
    // A desk's or a shop's closing: "Thank you for your support,", "Thanks for your patience!".
    let thanks_for = (lower.starts_with("thank you for ") || lower.starts_with("thanks for ")) && t.ends_with([',', '!', '.']) && lower.split_whitespace().count() <= 6;
    thanks_for
        || ["thanks", "thank you", "many thanks", "thanks so much", "thanks again", "thank you so much", "with thanks", "best", "best wishes", "best regards", "warm regards", "cheers", "regards", "kind regards", "sincerely", "love", "talk soon", "all the best", "warmly", "speak soon", "x"].contains(&lower.as_str())
}

/// What a support desk or a mailing program puts under every message: how to reach them, not to
/// reply, the ticket's rules, why it came. Never something the person needs from this turn.
const BOILERPLATE: &[&str] = &[
    "if you have any questions", "if you have any other questions", "if you have any further questions", "if there is anything else we can do",
    "please do not reply", "please don't reply", "do not reply to this", "type your reply above this line", "reply above this line",
    "starting a new ticket", "open a new ticket", "send in a new ticket", "you received this message because", "you are receiving this",
    "this email is a service from", "to unsubscribe",
];

fn boilerplate(text: &str) -> bool {
    let lower = text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    BOILERPLATE.iter().any(|p| lower.contains(p))
}

/// A link's words on a line of their own over the boilerplate ("Contact Us & FAQ").
fn label_line(line: &str) -> bool {
    let t = line.trim();
    !t.is_empty() && t.split_whitespace().count() <= 5 && !t.ends_with(['.', '!', '?', ':'])
}

/// A desk's footer left out of the end of a turn: trailing paragraphs that say how to reach them
/// or not to reply (`BOILERPLATE`), with a link's words over them; from the sentence where it
/// starts when a paragraph ends with it. The turn always keeps its first words.
fn trim_boilerplate(blocks: &mut [Block]) {
    let Some(b) = blocks.iter_mut().rev().find(|b| b.level == 0 && b.kind == Kind::Text) else { return };
    let mut paras: Vec<String> = b.text.split("\n\n").map(str::to_owned).collect();
    let mut dropped = false;
    while paras.len() > 1 {
        let last = paras.last().map(String::as_str).unwrap_or("");
        if boilerplate(last) || (dropped && last.lines().all(label_line)) {
            paras.pop();
            dropped = true;
            continue;
        }
        break;
    }
    // The last paragraph's own end: the lines from the one a footer starts at (a line beginning
    // a sentence, or a link's words over one).
    if let Some(last) = paras.last_mut() {
        let lines: Vec<&str> = last.lines().collect();
        let starts = |i: usize| i > 0 && lines[i - 1].trim_end().ends_with(['.', '!', '?', ':']) && lines[i].trim_start().chars().next().is_some_and(char::is_uppercase);
        let cut = (1..lines.len()).find(|&i| (starts(i) || (label_line(lines[i]) && i + 1 < lines.len())) && boilerplate(&lines[i..].iter().take(3).copied().collect::<Vec<_>>().join(" ")) && (label_line(lines[i]) || boilerplate(&lines[i..].iter().take(2).copied().collect::<Vec<_>>().join(" "))));
        if let Some(cut) = cut {
            *last = lines[..cut].join("\n");
        }
    }
    b.text = paras.join("\n\n");
}

/// The greeting ("Hi Mira," on its line, or "Hi Mira, " before the first sentence) left out of
/// the first paragraph.
fn trim_greeting(blocks: &mut Vec<Block>) {
    let Some(b) = blocks.iter_mut().find(|b| b.level == 0 && b.kind == Kind::Text) else { return };
    let mut paras: Vec<String> = b.text.split("\n\n").map(str::to_owned).collect();
    let Some(first) = paras.first_mut() else { return };
    let mut lines: Vec<String> = first.lines().map(str::to_owned).collect();
    let Some(line) = lines.first().cloned() else { return };
    if !greet_word(&line) {
        return;
    }
    if line.trim_end().ends_with(',') && line.split_whitespace().count() <= 4 {
        lines.remove(0);
    } else if let Some(comma) = line.find(',').filter(|c| *c <= 28) {
        let rest = line[comma + 1..].trim_start();
        let mut c = rest.chars();
        lines[0] = match c.next() {
            Some(f) if f.is_lowercase() => f.to_uppercase().chain(c).collect(),
            _ => rest.to_owned(),
        };
    }
    *first = lines.join("\n");
    paras.retain(|p| !p.trim().is_empty());
    b.text = paras.join("\n\n");
    if b.text.trim().is_empty() {
        blocks.retain(|b| !(b.level == 0 && b.kind == Kind::Text && b.text.trim().is_empty()));
    }
}

/// The sign-off ("Thanks,\nMira", "Best,\nJordan\nEllis Studio") left out of the last paragraph.
fn trim_sign_off(blocks: &mut Vec<Block>) {
    let Some(b) = blocks.iter_mut().rev().find(|b| b.level == 0 && b.kind == Kind::Text) else { return };
    let mut paras: Vec<String> = b.text.split("\n\n").map(str::to_owned).collect();
    // "Thank you for your support,\n\nSam Okafor\nNorthlight Customer Service Agent": the closing
    // ends one paragraph and the name and title are their own.
    let n = paras.len();
    if n >= 2 {
        let name_block = paras[n - 1].lines().count() <= 3 && paras[n - 1].lines().all(|l| l.split_whitespace().count() <= 4);
        let closing: Vec<&str> = paras[n - 2].lines().collect();
        if name_block && closing.last().is_some_and(|l| closing_word(l)) && (n >= 3 || closing.len() > 1) {
            paras[n - 2] = closing[..closing.len() - 1].join("\n");
            paras.pop();
            paras.retain(|p| !p.trim().is_empty());
        }
    }
    let several = paras.len() > 1;
    let Some(last) = paras.last_mut() else { return };
    let lines: Vec<String> = last.lines().map(str::to_owned).collect();
    if let Some(at) = lines.iter().rposition(|l| closing_word(l))
        && lines[at + 1..].iter().all(|l| l.split_whitespace().count() <= 4)
        && (at > 0 || several)
    {
        *last = lines[..at].join("\n");
    }
    paras.retain(|p| !p.trim().is_empty());
    b.text = paras.join("\n\n");
    blocks.retain(|b| !(b.level == 0 && b.kind == Kind::Text && b.text.trim().is_empty()));
}

/// What a message says in its turn: its own words as written (paragraphs, blank lines, lists,
/// indentation), without quoted history, the greeting, the sign-off or a phone's line; and
/// whether anything was left out (its original then says more). Its start from the list while
/// its text is on its way.
fn turn_blocks(mail: &Mail, m: &ReaderMessage) -> (Vec<Block>, Vec<(String, String)>, bool) {
    let (mut blocks, refs, folded) = match m.content {
        ContentState::Loaded => {
            let s = read_text(mail, m);
            (s.shown, s.refs, s.fold.is_some())
        }
        _ => (Vec::new(), Vec::new(), false),
    };
    if blocks.is_empty() {
        let start = own_preview(&m.header.preview).trim().to_owned();
        if !start.is_empty() {
            blocks.push(Block { level: 0, kind: Kind::Text, text: start });
        }
    }
    let before = blocks.clone();
    drop_device(&mut blocks);
    trim_greeting(&mut blocks);
    trim_sign_off(&mut blocks);
    trim_boilerplate(&mut blocks);
    trim_sign_off(&mut blocks);
    let trimmed = folded || blocks != before;
    (blocks, refs, trimmed)
}

/// A turn's words as one text (the overview reads asks and amounts from these, so a desk's
/// footer or a greeting is never the ask).
fn turn_text(mail: &Mail, m: &ReaderMessage) -> String {
    turn_blocks(mail, m).0.iter().map(|b| b.text.as_str()).collect::<Vec<_>>().join("\n\n")
}

/// A turn's first line of words, for its folded row.
fn first_line(mail: &Mail, run: &[&ReaderMessage]) -> String {
    let words = run.iter().map(|m| turn_text(mail, m)).find(|t| !t.trim().is_empty()).unwrap_or_default();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A message a turns conversation shows as it came, not as words: one sent as a program
/// (`machine::program`) in a conversation the person wrote in (a ticket's automatic opening, a
/// newsletter they forwarded), or one with nothing to show but its formatting. O swaps either way.
pub fn as_came(mail: &Mail, m: &ReaderMessage) -> bool {
    let program = crate::mail::machine::program(&mail.sent(m)).is_some();
    mail.turn_original(&m.header.id) != (formatted_only(m) || program)
}

fn chars_of(blocks: &[Block]) -> usize {
    blocks.iter().map(|b| b.text.chars().count()).sum()
}

/// The first of a long turn's words, up to about `SHOWN` characters at a paragraph's end.
fn first_of(blocks: &[Block]) -> Vec<Block> {
    let mut out = Vec::new();
    let mut n = 0;
    for b in blocks {
        if n >= SHOWN {
            break;
        }
        if b.level == 0 && b.kind == Kind::Text {
            let mut kept = Vec::new();
            for p in b.text.split("\n\n") {
                if n >= SHOWN && !kept.is_empty() {
                    break;
                }
                n += p.chars().count();
                kept.push(p);
            }
            out.push(Block { text: kept.join("\n\n"), ..b.clone() });
        } else {
            n += b.text.chars().count();
            out.push(b.clone());
        }
    }
    out
}

/// A turn's words: each paragraph as written, `reading::PARAGRAPH` of a line between them (16
/// at 14/24), in `font` and `ink`; lists, code and anything else as the reader sets them, in the
/// same type and ink.
fn turn_words<S: Host>(k: &Kit, blocks: &[Block], refs: &[(String, String)], font: TextStyle, ink: rune::Color, measure: f32) -> El {
    let para = (font.line_height * reading::PARAGRAPH).round();
    col().w_full().gap(para).selection_group(true).selection_copy(|sel: &rune::TextSelection| Some(sel.text().replace(['\u{2060}', '\u{200b}'], ""))).children(blocks.iter().map(|b| {
        if b.level == 0 && b.kind == Kind::Text {
            col().w_full().gap(para).children(b.text.split("\n\n").filter(|p| !p.trim().is_empty()).map(|p| paragraph::<S>(k, p, refs, font, ink, measure)))
        } else {
            prose_inked::<S>(k, std::slice::from_ref(b), refs, font, reading::QUOTE, 0, measure, ink)
        }
    }))
}

/// Under the subject, in place of the one-line gist, in Superhuman's status line (12/16 at 600
/// in the quiet tone, 4 under the reader's status line, on its edge): how many came since the
/// person last read, who asks what (the newest message's last question), and the amounts named
/// with who named them. One line where it fits, two at most (the whole of it under the pointer
/// and in its spoken name). None when there's nothing to say.
pub(super) fn overview(k: &Kit, mail: &Mail, account: &str, page: &ReaderPage) -> Option<El> {
    let i = theme::ink(k.dark);
    let mut said: Vec<String> = Vec::new();
    let new = page.messages.iter().filter(|m| mail.was_unread(m) && !is_me(mail, m)).count();
    if new >= 2 && new < page.messages.len() {
        said.push(format!("{new} new since you last read"));
    }
    if let Some((who, ask)) = waiting(mail, account, page) {
        said.push(if who.ends_with("asks") { format!("{who}: {ask}") } else { format!("{who} {ask}") });
    }
    let amounts = amounts(mail, account, page);
    if !amounts.is_empty() {
        said.push(format!("Amounts: {}", amounts.join(", ")));
    }
    (!said.is_empty()).then(|| {
        let whole = said.join("  ·  ");
        text(whole.clone()).key("overview").font(ty::HEADING).color(i.faint).wrap().max_lines(2).help(whole).w_full().selectable(true).role("note").label(format!("Overview: {}", said.join(". ")))
    })
}

/// The "…" under a message's words when something was left out (its quoted history, its greeting
/// or sign-off), as the reader draws its closed "…" (`fold_control`, Superhuman's): a bare glyph
/// on the text's edge in the glyph tone, 16 tall with 8 under it, in a 24 point target. A press (or
/// O) shows the message as it came.
fn show_original<S: Host>(k: &Kit, id: &str) -> El {
    let i = theme::ink(k.dark);
    let target = id.to_owned();
    let glyph = row().h(16.0).center().radius(theme::radius::ROW).child(icon(&MORE, 14.0).color(i.glyph).group_color(i.glyph_on).a11y_hidden());
    let target_el = row()
        .key("show-original")
        .role("button")
        .label("Show original")
        .help("Show original (O)")
        .h(24.0)
        .min_w(24.0)
        .my(-4.0)
        .ml(-1.0)
        .center()
        .radius(theme::radius::ROW)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_group()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        .child(glyph)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            tx.instant();
            s.send(Event::TurnOriginal(target.clone()), tx);
        });
    row().h(16.0).mb(8.0).child(target_el)
}

/// What a turn is drawn from: the conversation, the layout and the people.
struct Ctx<'a> {
    key: &'a Key,
    account: &'a str,
    /// The words' column (at most `reading::MEASURE`), as the reader's card holds it.
    text_w: f32,
    look: ReaderLook,
    /// The words' type: the reader's body (`reading::BODY`, 14/24, stepped for Text size and a
    /// narrow pane).
    body: TextStyle,
    owner: String,
    /// The message the keys are on.
    keyed: Option<String>,
}

/// A person (or the person) for a turn: their name as shown, in full, their address and hue.
fn person_of(mail: &Mail, c: &Ctx, m: &ReaderMessage) -> (String, String, String, f32) {
    let me = is_me(mail, m);
    let name = turn_name(mail, c.account, m);
    let full = if me { c.owner.clone() } else { sender_name(mail, c.account, m) };
    let address = m.header.from.address.clone().unwrap_or_default();
    let hue = hue_of(&if me { m.header.from.address.clone().unwrap_or_else(|| c.owner.clone()).to_lowercase() } else { who(mail, m) });
    (name, full, address, hue)
}

/// One message as a turn, in the reader's card (`card`: Superhuman's, the same as a message in
/// Classic), the person's own and everyone else's alike: its header row (the face, the name, the
/// time; reply, forward and more at the row's end, shown on the message under the pointer or the
/// keys), then the message's own words in full, its photos and files. The message the keys are on
/// is told by its glyphs alone: no bar, ring or tint (Ryan's standing exception to Superhuman's
/// 3 pt focus bar).
fn turn_card<S: Host>(k: &Kit, mail: &Mail, c: &Ctx, m: &ReaderMessage) -> El {
    let i = theme::ink(k.dark);
    let (name, full, address, hue) = person_of(mail, c, m);
    let id = m.header.id.clone();
    let keyed = c.keyed.as_deref() == Some(id.as_str());
    let (fid, aid) = (id.clone(), id.clone());
    // Read as "name, time", then the words: a heading-like button that shows the original.
    let who_line = k.interactive(
        row()
            .key(format!("head-{fid}"))
            .min_h(FACE)
            .gap(FACE_GAP)
            .center_y()
            .role("button")
            .label(format!("{name}, {}", mail.clock().full_date(m.header.date)))
            .help("Show original (O)".to_owned())
            .focusable(true)
            .focus_ring(2.0, 1.0, i.accent)
            .cursor(rune::Cursor::Pointer)
            .child(face(k, mail, c.account, &address, &inbox_core::format::initials(&full), hue))
            .child(text(name.clone()).font(reading::SENDER).color(i.name).a11y_hidden())
            .child(text(when(mail, m.header.date)).font(reading::DATE).color(i.faint).a11y_hidden())
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                tx.instant();
                s.send(Event::TurnOriginal(fid.clone()), tx);
            }),
    );
    let actions = row().group_opacity(if keyed { 1.0 } else { 0.0 }, 1.0).child(message_actions::<S>(k, mail, c.key, m, false, false));
    let head = row().w_full().min_h(FACE).center_y().child(who_line).child(el().grow(1.0)).child(actions);
    let (blocks, refs, trimmed) = turn_blocks(mail, m);
    let long = !mail.turn_more(&aid) && !mail.turns_whole() && chars_of(&blocks) > LONG_TURN;
    let shown = if long { first_of(&blocks) } else { blocks };
    let mut words = col().w_full().gap((c.body.line_height * reading::PARAGRAPH).round());
    if !shown.is_empty() {
        words = words.child(turn_words::<S>(k, &shown, &refs, c.body, i.text, c.text_w));
    }
    if long {
        let target = id.clone();
        words = words.child(k.interactive(
            text("Show more")
                .key("show-more")
                .font(ty::UI_MEDIUM)
                .color(i.accent)
                .role("button")
                .label(format!("Show the rest of {name}'s message"))
                .focusable(true)
                .focus_ring(2.0, 1.0, i.accent)
                .cursor(rune::Cursor::Pointer)
                .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                    tx.instant();
                    s.send(Event::TurnMore(target.clone()), tx);
                }),
        ));
    } else if trimmed {
        words = words.child(show_original::<S>(k, &id));
    }
    let pics = photos(m);
    if !pics.is_empty() {
        words = words.child(grid::<S>(k, mail, &id, &pics, c.text_w).mt(4.0));
    }
    let others: Vec<&FileInfo> = m.header.attachments.iter().filter(|a| !a.inline && !pics.iter().any(|p| p.id == a.id) && !(mail.invitation(m).is_some() && is_calendar(&a.mime, &a.name))).collect();
    if !others.is_empty() {
        let names = others.iter().map(|a| file_name(&a.name, a.original_name.as_deref())).collect::<Vec<_>>().join(", ");
        words = words.child(row().gap(6.0).center_y().child(icon(&icons::PAPERCLIP, 12.0).color(i.glyph).a11y_hidden()).child(text(names).font(reading::DATE).color(i.faint).truncate()));
    }
    let shown = card(k, &id, c.look, bleed(c.look, 0.0), false, head, words).role("group").label(full);
    // Keyed as the reader keys a message (m-…): N, P and O find it, focus it and keep it in view.
    col().key(format!("turn-{id}")).w_full().mb(CARD_GAP).child(noting_top::<S>(col().key(format!("m-{id}")).w_full(), &id).child(shown))
}

/// An earlier message the person has read, above "New" (or a long conversation's under "So far"),
/// as the reader folds one (`folded_shape`: 40 tall, 4 over the next, lifting to the card under
/// the pointer or the keys): its face, the name in the reader's 85 point column, a line of what
/// they wrote, the time at the end. A press (or Return or O with the keys on it) shows it; N and
/// P land on it. `ids` are the messages it stands for, `event` what a press sends.
#[allow(clippy::too_many_arguments)]
fn folded_row<S: Host>(k: &Kit, mail: &Mail, c: &Ctx, m: &ReaderMessage, said: String, ids: Vec<String>, label: String, event: Event) -> El {
    let i = theme::ink(k.dark);
    let (name, full, address, hue) = person_of(mail, c, m);
    let keyed = ids.iter().any(|x| c.keyed.as_deref() == Some(x.as_str()));
    let r = folded_shape(k, c.look, format!("m-{}", m.header.id), keyed)
        .gap(FACE_GAP)
        .label(format!("{name}, {}: {said}", mail.clock().full_date(m.header.date)))
        .help(label)
        .child(face(k, mail, c.account, &address, &inbox_core::format::initials(&full), hue))
        .child(row().w(FOLDED_NAME).min_w(FOLDED_NAME).pr(15.0).child(text(name).font(reading::SENDER).color(i.dim).truncate().a11y_hidden()))
        .child(text(said).font(reading::FOLDED).color(i.dim).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden())
        .child(text(when(mail, m.header.date)).font(reading::DATE).color(i.faint).a11y_hidden())
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            tx.instant();
            s.send(event.clone(), tx);
        });
    k.interactive_with(r, rune::Color::TRANSPARENT, i.pressed).on_layout_tx(move |_s: &mut S, rect: [f32; 4], tx: &mut Tx| {
        TOPS.with_borrow_mut(|tops| {
            if tops.len() > 512 {
                tops.clear();
            }
            for id in &ids {
                tops.insert(id.clone(), rect[1]);
            }
        });
        tx.live_only();
    })
}

/// Whether a run above "New" folds to its one line: the person read it, nothing in it is open
/// (shown whole, or swapped by O) and the whole conversation isn't asked for (Shift O).
fn folds(mail: &Mail, run: &[&ReaderMessage]) -> bool {
    !mail.turns_whole() && !run.iter().any(|m| mail.turn_more(&m.header.id) || mail.turn_original(&m.header.id) || mail.was_unread(m))
}

/// How a conversation lays out as turns: its runs (`runs`), how many of the first gather under
/// "So far" (a long one: all but the last KEEP and what's new, unless one of them shows a message
/// as it came; two or more, else none), and which run "New" is over.
struct Plan<'a> {
    all: Vec<Vec<&'a ReaderMessage>>,
    gathered: usize,
    new_at: Option<usize>,
}

fn plan<'a>(mail: &Mail, page: &'a ReaderPage) -> Plan<'a> {
    let people: Vec<&ReaderMessage> = page.messages.iter().filter(|m| !is_draft(mail, m)).collect();
    let first_new = mail.first_new().and_then(|x| page.messages.get(x)).map(|m| m.header.id.clone());
    let all = runs(mail, &people, first_new.as_deref());
    let new_at = first_new.as_ref().and_then(|id| all.iter().position(|r| r.iter().any(|m| &m.header.id == id)));
    let gathered = if all.len() >= DIGEST_AT && !mail.turns_whole() && !mail.run_shown(&all[0][0].header.id) {
        let n = new_at.unwrap_or(all.len()).min(all.len() - KEEP);
        let n = all[..n].iter().position(|r| r.iter().any(|m| mail.turn_original(&m.header.id))).unwrap_or(n);
        if n >= 2 { n } else { 0 }
    } else {
        0
    };
    Plan { all, gathered, new_at }
}

/// Whether message `id` is in an earlier turn folded to its line above "New" (`folds`): Return
/// and O show that turn whole rather than the message as it came.
pub fn folded(mail: &Mail, id: &str) -> bool {
    let Some(page) = mail.reader().page.as_ref() else { return false };
    let p = plan(mail, page);
    let Some(new_at) = p.new_at else { return false };
    p.all[p.gathered.min(new_at)..new_at].iter().any(|r| r.iter().any(|m| m.header.id == id) && folds(mail, r))
}

/// A quiet word over the cards in Superhuman's heading style ("New" where the person's new mail
/// starts, "So far" over a long conversation's earlier turns), on the cards' text edge, in the
/// faint tone (Superhuman's 35% heading tone is under AA; the faint one holds 4.5:1 on the page);
/// 12 over it and 8 under it, `above` being what the piece over it already leaves (a card 16, a
/// folded row 4).
fn heading(k: &Kit, key: &str, word: &str, label: String, above: f32) -> El {
    let i = theme::ink(k.dark);
    row().key(key.to_owned()).w_full().pl(INSET).mt(12.0 - above).mb(8.0).role("note").label(label).child(text(word.to_owned()).font(ty::HEADING).color(i.faint).a11y_hidden())
}

/// "So far": a long conversation's earlier turns, a folded row each (its first message's face,
/// name and time, a line of what the turn said). A press (or Shift O) shows them all.
fn digest<S: Host>(k: &Kit, mail: &Mail, c: &Ctx, runs: &[Vec<&ReaderMessage>]) -> El {
    let first = runs[0][0].header.id.clone();
    let count: usize = runs.iter().map(Vec::len).sum();
    let mut out = col().key("so-far").w_full().role("group").label(format!("So far, {count} earlier messages")).child(heading(k, "so-far-head", "So far", "So far".to_owned(), 12.0));
    for run in runs {
        let ids: Vec<String> = run.iter().map(|m| m.header.id.clone()).collect();
        out = out.child(folded_row::<S>(k, mail, c, run[0], first_line(mail, run), ids, "Show all".to_owned(), Event::ShowRun(first.clone())));
    }
    out
}

/// A message shown as it came (O, "Show original", one sent as a program, or one with nothing to
/// show as words but its formatting), as the reader draws a message: its head and body in the
/// reader's card, designed mail on the white card in the light look's ink.
fn original<S: Host>(k: &Kit, mail: &Mail, html: &Html, key: &Key, m: &ReaderMessage, look: ReaderLook) -> El {
    let id = &m.header.id;
    let white = designed(mail, html, m);
    let mk = if white { light_kit() } else { k.clone() };
    let drawn = shield::failed(id).is_none().then(|| shield::run(id, "draw", || message_parts::<S>(&mk, mail, html, key, m, look))).flatten();
    let reach = bleed(look, 0.0);
    let shown = match drawn {
        Some((head, body)) => card(k, id, look, reach, white, head, body),
        None => card_frame(k, id, look, reach, false, unshowable::<S>(k, mail, m, look)),
    };
    col().key(format!("full-{id}")).w_full().mb(CARD_GAP).child(noting_top::<S>(col().key(format!("m-{id}")).w_full(), id).child(shown))
}

/// A message with nothing of its own to show as words but its formatting (HTML only).
fn formatted_only(m: &ReaderMessage) -> bool {
    m.content == ContentState::Loaded && m.header.text.as_deref().is_none_or(|t| t.trim().is_empty()) && has_html(m)
}

/// The conversation's messages as turns, under its header, laid out as the reader lays out a
/// thread (Superhuman's measured margins): "So far" in a long one; the messages the person read
/// above "New" folded to rows; every other message its own card; each piece leaving its own room
/// under it (a card 16, a folded row 4), "New" 12 under what's above it and 8 over what's new; a
/// message the person asked to see as it came in its place; and the person's draft as the reader
/// draws one.
pub(super) fn messages<S: Host>(k: &Kit, mail: &Mail, html: &Html, key: &Key, page: &ReaderPage, look: ReaderLook) -> El {
    let (_, col_w) = column_edges(look, pane());
    let composing = matches!(mail.reply(), Reply::Open { thread } if thread == key);
    let c = Ctx {
        key,
        account: key.account.as_str(),
        text_w: (col_w - 2.0 * INSET).min(reading::MEASURE),
        look,
        body: fitted(look, pane()).0.body,
        owner: mail.directory().account(&key.account).map(|a| a.info.owner.clone()).unwrap_or_default(),
        keyed: mail.reader_keyed().map(str::to_owned),
    };
    let Plan { all, gathered, new_at } = plan(mail, page);
    let mut doc = col().key("conversation-messages").w_full();
    // What the piece over the next one leaves under itself: a card 16, a folded row 4.
    let mut above = 0.0;
    if gathered > 0 {
        doc = doc.child(digest::<S>(k, mail, &c, &all[..gathered]));
        above = FOLDED_GAP;
    }
    for (x, run) in all.iter().enumerate().skip(gathered) {
        if Some(x) == new_at {
            let new = all[x..].iter().flatten().filter(|m| !is_me(mail, m)).count().max(1);
            let label = if new == 1 { "1 new message".to_owned() } else { format!("{new} new messages") };
            doc = doc.child(heading(k, "new-marker", "New", label, if above > 0.0 { above } else { 12.0 }));
        }
        // Before "New": what the person read folds to rows (Superhuman's way: the new is what's open).
        let fold = new_at.is_some_and(|n| x < n) && folds(mail, run);
        for m in run {
            let id = m.header.id.clone();
            if fold {
                let said = first_line(mail, std::slice::from_ref(m));
                doc = doc.child(folded_row::<S>(k, mail, &c, m, said, vec![id.clone()], "Show this message".to_owned(), Event::TurnMore(id)));
                above = FOLDED_GAP;
            } else if as_came(mail, m) {
                doc = doc.child(original::<S>(k, mail, html, key, m, look));
                above = CARD_GAP;
            } else {
                doc = doc.child(turn_card::<S>(k, mail, &c, m));
                above = CARD_GAP;
            }
        }
    }
    // The person's draft here (not while the composer has it), as the reader draws one.
    for (idx, m) in page.messages.iter().enumerate().filter(|(_, m)| is_draft(mail, m) && !composing) {
        let parent = page.messages[..idx].iter().rev().find(|x| !is_draft(mail, x)).map(|x| x.header.id.clone());
        let id = m.header.id.clone();
        let reach = bleed(look, 0.0);
        let drawn = shield::failed(&id).is_none().then(|| shield::run(&id, "draw", || draft_parts::<S>(k, mail, m, look, parent))).flatten();
        let shown = match drawn {
            Some((head, body)) => card(k, &id, look, reach, false, head, body),
            None => card_frame(k, &id, look, reach, false, unshowable::<S>(k, mail, m, look)),
        };
        doc = doc.child(col().key(format!("full-{id}")).w_full().mb(CARD_GAP).child(shown));
    }
    doc
}
