//! What the app says outside its window about the inbox: the Dock badge (Important's unread
//! count, as its tab and the menu bar's item say it) and a notification for each conversation
//! that gets new unread mail: who it's from, its subject and its first words.
//!
//! What's new comes from the engine's arrivals feed (`NewMail { after, limit }`): messages that
//! arrived after their account was first caught up, unread, in an inbox, never the person's own.
//! The app drains each batch before advancing to its `last` when the directory moves on. The
//! first ask after launch only learns where the feed is, so nothing that arrived while the app
//! was closed notifies. Only accounts of the person's own notify (never the demo's), and only
//! once new mail could notify: when the first of them has finished its first check for new mail
//! (`Mail::ready_to_notify`). That is also when the system first asks to allow notifications,
//! never at launch. At most `AT_ONCE` notifications post at a time, and anything beyond them
//! becomes one summary. Mail bundled as promotions or notifications never notifies; "People"
//! notifies only mail the bundles call People. The feed carries the effective category even
//! beyond the first page of All Inboxes. Nothing posts while the window is in front. Each
//! conversation gets one notification (a newer message replaces the older), with Archive and
//! Mark as Read where the account allows them. Recheck the posted conversations themselves.

use std::collections::HashMap;

use inbox_api::{Answer, Arrival, ArrivalPage, BoxInfo, Command, Fault, Key, Summary};
use inbox_core::MailScope;
use rune::Tx;

use super::prefs::Notify;
use crate::app::App;
use crate::host::Host;
use crate::mail::Event;

/// Arrivals requested per page.
const FEED: usize = 200;
/// Notifications posted from one look; more become one summary.
pub(super) const AT_ONCE: usize = 3;
/// The summary's notification.
pub(super) const SUMMARY: &str = "inbox:summary";

#[derive(Default)]
pub struct Watch {
    /// The badge as last set.
    badge: Option<Option<u32>>,
    /// The directory revision and inbox unread count the last look was asked at.
    asked_at: Option<(u64, usize)>,
    /// The posted conversations and the feed in flight.
    check_request: Option<u64>,
    feed_request: Option<u64>,
    /// What came back of each, until both have.
    checked: Option<Vec<Summary>>,
    feed: Option<Batch>,
    /// The feed's newest seq, once learnt (the first look only learns it).
    last: Option<i64>,
    /// Notifications posted and still shown, by conversation.
    posted: Posted,
}

/// Seeing a conversation fall off the first list page doesn't mean it's read.
/// Check only the banners we actually posted, including watched replies outside
/// the inbox. Keep the same bounded history even in a very busy inbox.
#[derive(Default)]
pub(super) struct Posted(Vec<(Key, String)>);

impl Posted {
    pub(super) fn remember(&mut self, key: Key, id: String) {
        self.remove(&key);
        self.0.push((key, id));
    }

    fn remove(&mut self, key: &Key) {
        self.0.retain(|(k, _)| k != key);
    }

    pub(super) fn check(&self) -> Option<Command> {
        (!self.0.is_empty()).then(|| Command::Summaries {
            scope: "@live".to_owned(),
            keys: self.0.iter().rev().take(40).map(|(k, _)| k.clone()).collect(),
        })
    }

    pub(super) fn retire(&mut self, rows: &[Summary], boxes: &[BoxInfo]) -> Vec<String> {
        let mut ids = Vec::new();
        self.0.retain(|(key, id)| {
            let keep = rows.iter().any(|s| {
                &s.key == key && s.facts.unread && (s.watched || boxes.iter().any(|b| {
                    b.account == key.account && b.role == "inbox" && s.mailboxes.contains(&b.id)
                }))
            });
            if !keep {
                ids.push(id.clone());
            }
            keep
        });
        ids
    }
}

/// One check spans all pages up to its original high-water mark. Group before
/// applying the banner limit so a busy inbox still gets only one summary.
pub(super) struct Batch {
    after: Option<i64>,
    pub(super) last: i64,
    pub(super) newest: HashMap<Key, Arrival>,
}

impl Batch {
    pub(super) fn new(after: Option<i64>) -> Self {
        Self { after, last: 0, newest: HashMap::new() }
    }

    pub(super) fn command(&self) -> Command {
        match self.after {
            Some(after) => Command::NewMail { after, limit: FEED, for_notification: true },
            None => Command::NewMail { after: 0, limit: 1, for_notification: false },
        }
    }

    /// The first look at launch only establishes the cursor. Further arrivals
    /// during a paged look belong to the next check, with their own deadlines.
    pub(super) fn push(&mut self, page: ArrivalPage) -> bool {
        if self.last == 0 {
            self.last = page.last;
        }
        let Some(after) = self.after else { return false };
        for a in page.items {
            if a.seq <= self.last && self.newest.get(&a.key).is_none_or(|b| (a.arrived_ms, a.seq) > (b.arrived_ms, b.seq)) {
                self.newest.insert(a.key.clone(), a);
            }
        }
        self.after = page.next_after.filter(|&n| n > after && n < self.last);
        self.after.is_some()
    }
}

/// Bundles that never notify (unless the thread is explicitly watched).
pub(super) fn bulk(category: &str) -> bool {
    matches!(category, "Promotions" | "Sales" | "Notifications" | "Updates" | "Newsletters" | "Social")
}

/// Whether an arriving unread message should post a system notification.
/// Watched threads ALWAYS notify — even when general notifications are muted (Off / Watched only)
/// or when the thread lives in Other / Feed / Promotions / Newsletters.
pub(crate) fn should_notify(notify: Notify, category: &str, watched: bool) -> bool {
    if watched {
        return true;
    }
    match notify {
        Notify::All => !bulk(category),
        Notify::People => category == "People",
        Notify::Watched | Notify::Off => false,
    }
}

/// After any change: the badge, the first ask for notifications, and a look at what arrived
/// when the directory moved on.
pub(super) fn tend(s: &mut App) {
    if s.native.headless {
        return;
    }
    // By default one number everywhere: Important's unread (its tab, the menu bar's item), the
    // inboxes' where the inbox isn't split, not set until the engine has said which; or every
    // inbox's unread, or none (Settings).
    let count = match s.native.prefs.badge_choice() {
        super::Badge::Off => Some(None),
        super::Badge::All => Some(Some(s.mail.directory().inbox.unread)),
        super::Badge::Important => super::status::badge_count(s).map(Some),
    };
    let badge = count.map(|n| n.map(|n| u32::try_from(n).unwrap_or(u32::MAX)));
    if let Some(badge) = badge.filter(|b| s.native.watch.badge != Some(*b)) {
        #[cfg(target_os = "windows")]
        if let Some(w) = s.native.window.as_ref() {
            let n = badge.unwrap_or(0);
            let desc = if n == 1 { "1 unread".to_owned() } else { format!("{n} unread") };
            w.set_taskbar(rune::Taskbar::new().badge(n, desc));
            s.native.watch.badge = Some(badge);
        }
        #[cfg(target_os = "linux")]
        {
            inbox_platform::set_linux_badge(badge);
            s.native.watch.badge = Some(badge);
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            inbox_mac::set_badge(badge);
            s.native.watch.badge = Some(badge);
            if std::env::var_os("INBOX_METRICS").is_some() {
                eprintln!("inbox: Dock badge {}", badge.filter(|n| *n > 0).map_or_else(|| "cleared".to_owned(), |n| n.to_string()));
            }
        }
    }
    // New mail could notify from here on (the frame's signal): ask then, and start watching.
    // Even when general notifications are Off, watched threads still monitor arrivals.
    if (s.native.prefs.notify == Notify::Off && !s.mail.has_watched_threads()) || !s.mail.ready_to_notify() {
        return;
    }
    if !s.native.prefs.asked {
        s.native.prefs.asked = true;
        s.save_mac();
        #[cfg(target_os = "linux")]
        inbox_platform::linux_notify_refresh();
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        inbox_mac::ask_permission();
        if std::env::var_os("INBOX_METRICS").is_some() {
            eprintln!("inbox: asked to allow notifications (the first account of the person's own has checked for new mail)");
        }
    }
    // A new directory, or the unread count moving (mail read here or elsewhere).
    let revision = (s.mail.directory().revision, s.mail.directory().inbox.unread);
    let w = &s.native.watch;
    if w.check_request.is_some() || w.feed_request.is_some() || w.asked_at == Some(revision) {
        return;
    }
    let feed = Batch::new(w.last);
    let check = match w.posted.check() {
        Some(command) => {
            let Some(id) = s.submit_native(command) else { return };
            Some(id)
        }
        None => None,
    };
    let arrivals = s.submit_native(feed.command());
    let w = &mut s.native.watch;
    w.check_request = check;
    w.feed_request = arrivals;
    w.feed = arrivals.map(|_| feed);
    if arrivals.is_some() {
        w.asked_at = Some(revision);
    }
}

/// Recheck old banners before posting their replacements.
pub(super) fn answer(s: &mut App, id: u64, result: Result<Answer, Fault>) {
    let w = &mut s.native.watch;
    if w.check_request == Some(id) {
        w.check_request = None;
        if let Ok(Answer::Summaries(rows)) = result {
            w.checked = Some(rows);
        } else {
            // A failed check isn't an empty inbox. Retry from the same cursor.
            w.asked_at = None;
            w.feed = None;
        }
    } else if w.feed_request == Some(id) {
        w.feed_request = None;
        if let Ok(Answer::Arrivals(page)) = result {
            if let Some(feed) = &mut w.feed && feed.push(page) {
                let command = feed.command();
                let request = s.submit_native(command);
                let w = &mut s.native.watch;
                w.feed_request = request;
                if request.is_some() {
                    return;
                }
                w.feed = None;
                w.asked_at = None;
            }
        } else {
            w.feed = None;
            w.asked_at = None;
        }
    } else {
        return;
    }
    let w = &mut s.native.watch;
    if w.check_request.is_some() || w.feed_request.is_some() {
        return;
    }
    let (checked, feed) = (w.checked.take(), w.feed.take());
    look(s, checked, feed);
}

/// A notification, in the shape the platform's poster takes it.
#[cfg(target_os = "linux")]
type Notice = inbox_platform::NotifyMessage;
#[cfg(not(target_os = "linux"))]
type Notice = rune_mac::notify::Notification;

fn look(s: &mut App, checked: Option<Vec<Summary>>, feed: Option<Batch>) {
    let dir = s.mail.directory();
    let notify = s.native.prefs.notify;
    #[cfg(target_os = "windows")]
    let allowed = rune_mac::notify::available();
    #[cfg(target_os = "linux")]
    let allowed = inbox_platform::linux_notify_permission() != inbox_platform::NotifyPermission::Refused;
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let allowed = inbox_mac::permission() != inbox_mac::Permission::Refused;
    #[cfg(target_os = "linux")]
    let in_front = s.native.foreground == Some(true);
    #[cfg(not(target_os = "linux"))]
    let in_front = rune_mac::notify::app_focused();
    let metrics = std::env::var_os("INBOX_METRICS").is_some();
    let w = &mut s.native.watch;
    if let Some(rows) = checked {
        let ids = w.posted.retire(&rows, &dir.boxes);
        if !ids.is_empty() {
            #[cfg(target_os = "linux")]
            inbox_platform::linux_notify_remove(&ids.iter().map(String::as_str).collect::<Vec<_>>());
            #[cfg(not(target_os = "linux"))]
            rune_mac::notify::remove(&ids.iter().map(String::as_str).collect::<Vec<_>>());
            if metrics {
                eprintln!("inbox: notifications taken back: {}", ids.join(", "));
            }
        }
    }
    let Some(Batch { newest, last, .. }) = feed else { return };
    let primed = w.last.is_some();
    w.last = Some(last);
    if !primed {
        if metrics {
            eprintln!("inbox: watching new mail from arrival {last} (permission {:?})", inbox_mac::permission());
        }
        return;
    }
    let mut posts = Vec::new();
    for (key, a) in newest {
        let own = dir.account(&key.account).is_some_and(|acc| acc.info.kind != "synthetic");
        let category = a.category.as_str();
        let watched = a.watched || s.mail.is_watched(&key);
        let wanted = should_notify(notify, category, watched);
        if metrics && own {
            let why = if !wanted { "its kind doesn't notify" } else if !allowed { "notifications refused" } else if in_front { "the window is in front" } else { "notifies" };
            eprintln!("inbox: new mail in {}:{} ({category}): {why}", key.account, key.id);
        }
        if !(own && wanted && allowed && !in_front) {
            continue;
        }
        let rights = dir.rights(&key.account);
        let id = format!("inbox:{}:{}", key.account, key.id);
        let sender = if a.from.trim().is_empty() { a.address.clone().unwrap_or_default() } else { a.from.clone() };
        // Who and what: the sender, then the subject and the start of the message under it, as
        // Mail's banners read. With two accounts or more, which one it came to after the sender.
        let own = dir.accounts.iter().filter(|x| x.info.kind != "synthetic").count();
        let sender = match dir.account(&key.account) {
            Some(x) if own > 1 => format!("{sender} · {}", x.info.name),
            _ => sender,
        };
        let body = banner_body(&a.subject, &a.preview);
        #[cfg(not(target_os = "linux"))]
        let mut n = rune_mac::notify::Notification::new(id.clone(), sender).body(body).info("account", key.account.clone()).info("thread", key.id.clone());
        #[cfg(target_os = "linux")]
        let mut n = inbox_platform::NotifyMessage {
            id: id.clone(),
            title: sender,
            body,
            info: vec![("account".to_owned(), key.account.clone()), ("thread".to_owned(), key.id.clone())],
            actions: Vec::new(),
        };
        #[cfg(not(target_os = "linux"))]
        {
            if rights.archive {
                n = n.action("archive", crate::words::title(crate::words::ARCHIVE, false));
            }
            if rights.read {
                n = n.action("read", "Mark as Read");
            }
        }
        #[cfg(target_os = "linux")]
        {
            if rights.archive {
                n.actions.push(("archive".to_owned(), crate::words::title(crate::words::ARCHIVE, false)));
            }
            if rights.read {
                n.actions.push(("read".to_owned(), "Mark as Read".to_owned()));
            }
        }
        posts.push((key, (a.arrived_ms, a.seq), id, n));
    }
    // Newest first; past a few, one summary says how many more.
    posts.sort_by_key(|(_, at, _, _)| std::cmp::Reverse(*at));
    let more = posts.len().saturating_sub(AT_ONCE);
    posts.truncate(AT_ONCE);
    let mut out: Vec<(Option<Key>, String, Notice)> = posts.into_iter().map(|(k, _, id, n)| (Some(k), id, n)).collect();
    if more > 0 {
        let words = if more == 1 { "1 more new conversation".to_owned() } else { format!("{more} more new conversations") };
        #[cfg(not(target_os = "linux"))]
        out.push((None, SUMMARY.to_owned(), rune_mac::notify::Notification::new(SUMMARY, "Crypt").body(words)));
        #[cfg(target_os = "linux")]
        out.push((None, SUMMARY.to_owned(), inbox_platform::NotifyMessage { id: SUMMARY.to_owned(), title: "Crypt".to_owned(), body: words, ..Default::default() }));
    }
    for (key, id, n) in out {
        #[cfg(not(target_os = "linux"))]
        let posted = rune_mac::notify::post(&n);
        #[cfg(target_os = "linux")]
        let posted = inbox_platform::linux_notify_post(&n);
        if metrics {
            // Ids only: never a sender or subject in a log.
            eprintln!("inbox: notification {id} {}", if posted { "posted" } else { "not posted (no notifications here)" });
        }
        // The summary stays until the person dismisses it; a conversation's goes once it's read.
        if posted && let Some(key) = key {
            w.posted.remember(key, id);
        }
    }
}

/// A banner's two lines: the subject, then the message's first words (cut at a word near 140
/// characters; the system cuts what doesn't fit).
pub(super) fn banner_body(subject: &str, preview: &str) -> String {
    let subject = crate::words::subject(subject);
    let preview = preview.split_whitespace().collect::<Vec<_>>().join(" ");
    if preview.is_empty() {
        return subject;
    }
    let cut = if preview.chars().count() > 140 {
        let head: String = preview.chars().take(140).collect();
        let at = head.rfind(' ').filter(|i| *i > 80).unwrap_or(head.len());
        format!("{}…", head[..at].trim_end_matches([',', '.', ';', ':', ' ']))
    } else {
        preview
    };
    format!("{subject}\n{cut}")
}

/// A click on one of the app's notifications: the conversation opens, or its button acts.
#[cfg(not(target_os = "linux"))]
pub(super) fn clicked(s: &mut App, click: rune_mac::notify::Click, tx: &mut Tx) {
    if click.id == SUMMARY {
        s.native.show();
        rune_mac::notify::bring_to_front();
        s.send(Event::SetScope(MailScope::Inboxes), tx);
        return;
    }
    let (Some(account), Some(thread)) = (click.get("account"), click.get("thread")) else { return };
    let key = Key::new(account.to_owned(), thread.to_owned());
    s.native.watch.posted.remove(&key);
    match click.action() {
        Some("archive") => s.send(Event::ArchiveArrival(key), tx),
        Some("read") => s.send(Event::ReadArrival(key), tx),
        // The conversation opens at its newest message, the one the notification was about.
        _ => {
            s.native.show();
            rune_mac::notify::bring_to_front();
            s.send(Event::ActivateNewest(key), tx);
        }
    }
}

/// A click on one of the app's notifications on Linux: the same as `clicked`, over D-Bus.
#[cfg(target_os = "linux")]
pub(super) fn clicked_linux(s: &mut App, click: inbox_platform::NotifyClick, tx: &mut Tx) {
    if click.id == SUMMARY {
        if let Some(h) = s.native.handle.as_ref() {
            h.open();
        }
        s.send(Event::SetScope(MailScope::Inboxes), tx);
        return;
    }
    let info = |name: &str| click.info.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
    let (Some(account), Some(thread)) = (info("account"), info("thread")) else { return };
    let key = Key::new(account.to_owned(), thread.to_owned());
    s.native.watch.posted.remove(&key);
    match click.action.as_deref() {
        Some("archive") => s.send(Event::ArchiveArrival(key), tx),
        Some("read") => s.send(Event::ReadArrival(key), tx),
        // The conversation opens at its newest message, the one the notification was about.
        _ => {
            if let Some(h) = s.native.handle.as_ref() {
                h.open();
            }
            s.send(Event::ActivateNewest(key), tx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watched_threads_always_notify_even_when_muted_or_in_other() {
        // Watched threads ALWAYS fire across every notification mode and category (including Other/Promotions/Newsletters)
        for mode in Notify::ALL {
            for cat in ["People", "Promotions", "Newsletters", "Notifications", "Social", ""] {
                assert!(
                    should_notify(mode, cat, true),
                    "watched thread must notify under mode={mode:?}, cat={cat:?}"
                );
            }
        }
        // Unwatched threads follow the selected mode strictly
        assert!(!should_notify(Notify::Watched, "People", false));
        assert!(!should_notify(Notify::Watched, "Newsletters", false));
        assert!(!should_notify(Notify::Off, "People", false));
        assert!(should_notify(Notify::People, "People", false));
        assert!(!should_notify(Notify::People, "Promotions", false));
        assert!(should_notify(Notify::All, "Receipts", false));
        assert!(!should_notify(Notify::All, "Promotions", false));
    }
}
