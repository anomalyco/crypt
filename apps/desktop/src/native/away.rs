//! What the service says while no copy of the app runs: a notification for each conversation
//! that gets new unread mail.
//!
//! The app notifies for itself (`watch`); with no copy of it running there is nobody to tell the
//! person that mail came, and the service is the part still there. It watches the same feed, makes
//! the same choices (the app's own preferences, and the permission the app has already asked for),
//! words each notification the same way, and takes it back once the conversation is read. Nothing
//! posts while a copy of the app runs: that copy notifies. A notification has no buttons, since
//! pressing one would launch the app just to act; a click on it opens the app at the conversation,
//! and the app's own click handler does the rest.
//!
//! The app is known to run by its instance socket (`instance`), which it holds for as long as it
//! runs; this module connects to it and lets go at once, since the app's side reads nothing of it.

use std::path::PathBuf;

/// Starts the service's watching on a thread of its own ("inbox-away") and returns at once.
pub(crate) fn start(profile: PathBuf) {
    #[cfg(target_os = "macos")]
    let _started = std::thread::Builder::new().name("inbox-away".into()).spawn(move || mac::run(profile));
    #[cfg(not(target_os = "macos"))]
    let _ = profile;
}

/// The notifications here are the Mac's, so the rest of the module is macOS's alone.
#[cfg(target_os = "macos")]
mod mac {
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use inbox_api::{Answer, Command, Event, Key};
    use inbox_client::{Client, Target};

    use crate::native::instance;
    use crate::native::watch::{AT_ONCE, Batch, Posted, SUMMARY, should_notify};
    use crate::native::{Notify, Prefs};

    /// How often a look is made.
    const LOOK: Duration = Duration::from_secs(5);
    /// How often the service's registration is looked for while there is none.
    const SETTLE: Duration = Duration::from_millis(500);
    /// How long an answer is waited for; a missed one is given up and the next look asks again.
    const ANSWER: Duration = Duration::from_secs(10);

    /// The service's watching: the feed's place and what has been posted, kept while a link is
    /// found again.
    struct Away {
        profile: PathBuf,
        /// The feed's newest seq, once learnt (the first look only learns it).
        last: Option<i64>,
        // A change received while awaiting an answer needs another look immediately.
        changed: bool,
        /// Notifications posted and still shown, by conversation.
        posted: Posted,
        /// A test build's file to write what it would have posted (`INBOX_TEST_NOTIFY_LOG`).
        log: Log,
    }

    /// The thread: the service's registration waited for, a link to it, and a look every `LOOK`.
    pub(super) fn run(profile: PathBuf) {
        inbox_mac::refresh_permission();
        let mut away = Away { profile, last: None, changed: false, posted: Posted::default(), log: Log::open() };
        loop {
            // The service writes its registration once it listens. A thread started before the
            // service runs waits here; one whose link has stopped waits for the next service.
            let Some(registration) = inbox_server::registration::read(&away.profile) else {
                std::thread::sleep(SETTLE);
                continue;
            };
            // The same door the app uses: this computer, with the registration's secret.
            let url = format!("{}/api/connect", registration.url.replacen("http://", "ws://", 1));
            let (wake, woken) = mpsc::channel();
            let mut client = Client::connect(Target::new(url, Some(registration.secret)), move || {
                let _woken = wake.send(());
            });
            let mut due = Instant::now();
            // The link runs until the client stops; the next registration is waited for then.
            while wait_until(due, &mut client, &woken) {
                away.changed = false;
                away.look(&mut client, &woken);
                // A look that gave up on an answer doesn't hurry the next one.
                due = if away.changed { Instant::now() } else { Instant::now() + LOOK };
            }
        }
    }

    fn new_page(event: &Event) -> bool {
        matches!(event, Event::Notice(inbox_api::Notice::Changed { directory: true, list: true, .. }) | Event::RefreshRequired { .. })
    }

    /// Waits for `due`, draining what the client sends meanwhile; false once the link has stopped.
    fn wait_until(due: Instant, client: &mut Client, woken: &mpsc::Receiver<()>) -> bool {
        loop {
            while let Some(event) = client.try_event() {
                match event {
                    Event::Stopped => return false,
                    event if new_page(&event) => return true,
                    _ => {}
                }
            }
            let now = Instant::now();
            if now >= due {
                return true;
            }
            let _woken = woken.recv_timeout(due - now);
        }
    }

    /// Asks the service one command and waits for its answer, up to `ANSWER`; None when it couldn't
    /// be asked or didn't answer, and the look goes on without it.
    fn ask(client: &mut Client, woken: &mpsc::Receiver<()>, command: Command, changed: &mut bool) -> Option<Answer> {
        let id = client.submit(command).ok()?;
        let due = Instant::now() + ANSWER;
        loop {
            while let Some(event) = client.try_event() {
                match event {
                    Event::Stopped => return None,
                    event if new_page(&event) => *changed = true,
                    Event::Reply { id: reply, result } if reply == id => return result.ok(),
                    _ => {}
                }
            }
            let now = Instant::now();
            if now >= due {
                return None;
            }
            let _woken = woken.recv_timeout(due - now);
        }
    }

    impl Away {
        /// One look: whether the app runs, where the feed is, and, with it not running, what is
        /// new; what's been read comes back off the screen either way.
        fn look(&mut self, client: &mut Client, woken: &mpsc::Receiver<()>) {
            // The system's answer, read again each look: it may have been changed since the last.
            inbox_mac::refresh_permission();
            let permission = if self.log.on() { inbox_mac::Permission::Allowed } else { inbox_mac::permission() };
            // The app holds this socket for as long as it runs; its side reads nothing of a
            // connect, so nothing is sent.
            let running = UnixStream::connect(instance::socket_path(&self.profile)).is_ok();
            // The app's choices, read fresh: Settings may have changed since the last look.
            let prefs = rune::prefs::Prefs::open(crate::app::APP_ID).get::<Prefs>("mac").unwrap_or_default();
            let metrics = std::env::var_os("INBOX_METRICS").is_some();
            // Only look up the directory when there's mail to post or check.
            let primed = self.last.is_some();
            let mut batch = Batch::new(self.last);
            loop {
                let Some(Answer::Arrivals(a)) = ask(client, woken, batch.command(), &mut self.changed) else { return };
                if !batch.push(a) {
                    break;
                }
            }
            let Batch { newest, last, .. } = batch;
            let check = self.posted.check();
            if newest.is_empty() && check.is_none() {
                self.last = Some(last);
                if !primed && metrics {
                    eprintln!("inbox: away: watching new mail from arrival {last} (permission {permission:?})");
                }
                return;
            }
            let Some(Answer::Directory(dir)) = ask(client, woken, Command::Directory, &mut self.changed) else { return };
            if let Some(check) = check {
                let Some(Answer::Summaries(rows)) = ask(client, woken, check, &mut self.changed) else { return };
                let ids = self.posted.retire(&rows, &dir.boxes);
                if !ids.is_empty() {
                    if self.log.on() {
                        self.log.write(serde_json::json!({ "op": "remove", "ids": ids }));
                    } else {
                        rune_mac::notify::remove(&ids.iter().map(String::as_str).collect::<Vec<_>>());
                    }
                    if metrics {
                        eprintln!("inbox: away: notifications taken back: {}", ids.join(", "));
                    }
                }
            }
            self.last = Some(last);
            if newest.is_empty() {
                return;
            }
            // While the app runs it notifies; the service only learns where the feed is and takes
            // back what's been read. Nor does it post with notifications off, unasked for, or not
            // allowed: the app's own asking is the only question the system gets. `logged` is the
            // test log's word for it, `why` the one INBOX_METRICS prints.
            let (why, logged) = if running {
                ("the app runs", "app running")
            } else if prefs.notify == Notify::Off && !newest.values().any(|a| a.watched) {
                ("notifications off", "off")
            } else if !prefs.asked {
                ("notifications not asked for yet", "not asked")
            } else if permission != inbox_mac::Permission::Allowed {
                ("notifications not allowed", "not allowed")
            } else {
                ("", "")
            };
            if !why.is_empty() {
                self.log.write(serde_json::json!({ "op": "skip", "why": logged }));
                if metrics {
                    eprintln!("inbox: away: {} new arrivals: {why}", newest.len());
                }
                return;
            }
            let accounts = dir.accounts;
            let notify = prefs.notify;
            let mut posts = Vec::new();
            for (key, a) in newest {
                let own = accounts.iter().find(|acc| acc.info.id == key.account).is_some_and(|acc| acc.info.kind != "synthetic");
                let category = a.category.as_str();
                let wanted = should_notify(notify, category, a.watched);
                if metrics && own {
                    let why = if !wanted { "its kind doesn't notify" } else { "notifies" };
                    eprintln!("inbox: away: new mail in {}:{} ({category}): {why}", key.account, key.id);
                }
                if !(own && wanted) {
                    continue;
                }
                let id = format!("inbox:{}:{}", key.account, key.id);
                let sender = if a.from.trim().is_empty() { a.address.clone().unwrap_or_default() } else { a.from.clone() };
                let subject = crate::words::subject(&a.subject);
                // With two accounts or more, which one it came to, under the subject.
                let own = accounts.iter().filter(|x| x.info.kind != "synthetic").count();
                let body = match accounts.iter().find(|x| x.info.id == key.account) {
                    Some(x) if own > 1 => format!("{subject}\n{}", x.info.name),
                    _ => subject,
                };
                posts.push((key, (a.arrived_ms, a.seq), id, sender, body));
            }
            // Newest first; past a few, one summary says how many more.
            posts.sort_by_key(|(_, at, _, _, _)| std::cmp::Reverse(*at));
            let more = posts.len().saturating_sub(AT_ONCE);
            posts.truncate(AT_ONCE);
            let mut out: Vec<(Option<Key>, String, String, String)> = posts.into_iter().map(|(key, _, id, title, body)| (Some(key), id, title, body)).collect();
            if more > 0 {
                let words = if more == 1 { "1 more new conversation".to_owned() } else { format!("{more} more new conversations") };
                out.push((None, SUMMARY.to_owned(), "Crypt".to_owned(), words));
            }
            for (key, id, title, body) in out {
                let posted = if self.log.on() {
                    self.log.write(serde_json::json!({ "op": "post", "id": id, "title": title, "body": body, "app": false }));
                    true
                } else {
                    // No buttons: a press would launch the app just to act. A click opens the app
                    // at the conversation, where its own handler knows what to do.
                    let n = match &key {
                        Some(key) => rune_mac::notify::Notification::new(id.clone(), title.clone()).body(body.clone()).info("account", key.account.clone()).info("thread", key.id.clone()),
                        None => rune_mac::notify::Notification::new(id.clone(), title.clone()).body(body),
                    };
                    rune_mac::notify::post(&n)
                };
                if metrics {
                    // Ids only: never a sender or subject in a log.
                    eprintln!("inbox: away: notification {id} {}", if posted { "posted" } else { "not posted (no notifications here)" });
                }
                // The summary stays until the person dismisses it; a conversation's goes once it's
                // read.
                if posted && let Some(key) = key {
                    self.posted.remember(key, id);
                }
            }
        }
    }

    /// A test build's record of what it would have posted (`INBOX_TEST_NOTIFY_LOG`): one JSON line
    /// per action, since a service under test has no one to show a notification.
    struct Log {
        path: Option<PathBuf>,
    }

    impl Log {
        fn open() -> Log {
            Log { path: inbox_api::lab_var_os!("INBOX_TEST_NOTIFY_LOG").map(PathBuf::from) }
        }

        fn on(&self) -> bool {
            self.path.is_some()
        }

        /// Appends one line; a file that can't be written is quietly passed over.
        fn write(&self, line: serde_json::Value) {
            use std::io::Write as _;
            let Some(path) = &self.path else { return };
            let Ok(text) = serde_json::to_string(&line) else { return };
            let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else { return };
            let _written = writeln!(file, "{text}");
        }
    }
}
