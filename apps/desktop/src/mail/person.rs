//! The person the conversation under the cursor (or the open one) is with, for the right
//! column: who they are, and the latest conversations with them, from the engine's own index
//! (a search for mail from and to their address). Asked once the cursor rests on it, never
//! while the person is searching (the engine keeps a few searches pageable), and kept for a
//! while, so going back to someone shows them at once. Once they're here, the people of the rows
//! either side are asked for too, so J, K and Done land on someone already known and the column
//! changes in the key's frame, whole (Superhuman's pane follows the focus in the same frame).

use super::*;

/// How long the cursor rests before their conversations are asked for: a pointer's sweep, and a
/// key's move (held down, its repeats come quicker than this, so none is asked for on the way).
const REST: f64 = 0.25;
const KEY_REST: f64 = 0.06;
/// Conversations shown, and people kept.
const SHOWN: usize = 6;
const KEPT: usize = 24;
/// Conversations the command menu shows under a name.
const NAMED: usize = 4;

#[derive(Clone, Debug, Default)]
pub struct Person {
    /// Whose column it is: a lowercased address.
    address: String,
    due: f64,
    /// The pointer moved the cursor: the person the column showed then (none where it showed no
    /// one) stays until it has rested, so sweeping the pointer across rows doesn't flash names.
    held: Option<Held>,
    /// The halves of the question still to ask (from them, to them), and the one out.
    ask: Vec<bool>,
    busy: bool,
    known: Vec<Known>,
    named: Named,
    /// The person last shown, while the next list is on its way: (name, address).
    last: Option<(String, Option<String>)>,
    /// The conversation the column was about with `last`: left out of their list while the
    /// column keeps them (a list on its way), as it was while their row had the cursor.
    last_here: Option<Key>,
    /// The conversation the column was about with them.
    here: Option<Key>,
}

impl Person {
    /// The pointer moved the cursor: the column keeps the person it showed until the move has
    /// rested, so sweeping the pointer across rows doesn't flash names.
    pub(super) fn hold(&mut self, shown: Option<(String, Option<String>)>, here: Option<Key>, now: f64) {
        // A move in a sweep that's still waiting keeps what it showed, and waits from this move.
        if let Some(held) = &mut self.held {
            held.due = now + REST;
            return;
        }
        self.held = Some(Held { who: shown, here, due: now + REST });
    }

    /// A key's or a click's move: the column shows the person the cursor is on at once.
    pub(super) fn show_now(&mut self) {
        self.held = None;
    }
}

/// Mail from whoever the command menu's words name.
#[derive(Clone, Debug, Default)]
struct Named {
    /// The words last asked about, and the ones the mail held is for.
    asked: String,
    words: String,
    hits: Vec<Summary>,
}

/// What the right column shows while a pointer's move settles: the person it showed before it,
/// and when that move has rested.
#[derive(Clone, Debug)]
struct Held {
    who: Option<(String, Option<String>)>,
    /// The conversation the column left out of that person's list when it was held.
    here: Option<Key>,
    due: f64,
}

#[derive(Clone, Debug)]
struct Known {
    address: String,
    revision: u64,
    /// What each half found.
    from: Option<Vec<Summary>>,
    to: Option<Vec<Summary>>,
}

/// A subject as it reads without its "Re:" and "Fwd:", for telling the same one twice.
fn subject_key(subject: &str) -> String {
    let mut s = subject.trim();
    while let Some((_, rest)) = s.split_once(':').filter(|(h, _)| ["re", "fw", "fwd"].contains(&h.trim().to_lowercase().as_str())) {
        s = rest.trim();
    }
    s.to_lowercase()
}

/// Whether a name, or a word of it, starts with what's typed.
fn called(name: &str, typed: &str) -> bool {
    let name = name.to_lowercase();
    let at = |i: usize| name[i..].starts_with(typed);
    !typed.is_empty() && (at(0) || name.match_indices(|c: char| !c.is_alphanumeric()).any(|(i, c)| at(i + c.len())))
}

/// The engine's search for mail from someone called these words ("from:ana from:ruiz").
pub fn from_query(words: &str) -> String {
    words.split_whitespace().map(|w| format!("from:{w}")).collect::<Vec<_>>().join(" ")
}

impl Mail {
    /// The first recipient of the message being written (the app says as it changes).
    pub fn set_writing_to(&mut self, to: Option<(String, String)>) {
        if self.writing_to != to {
            self.writing_to = to;
            self.revs.reader += 1;
        }
    }

    /// Whether the list is between two states, its rows not yet the ones the cursor is in: one on
    /// its way, a reload due, or an Undo whose row comes back with the engine's list.
    fn list_settling(&self) -> bool {
        self.load.is_some() || self.landing.is_some() || self.reload_due.is_some() || self.undo_busy || !self.undos.is_empty()
    }

    /// The person the column is about: (name, address), or None where there's no one (no row, a
    /// message being written, several picked, a row with no one else in it); while the list is
    /// settling and the row isn't in it yet, the person it last showed.
    pub fn person(&self) -> Option<(String, Option<String>)> {
        // The pointer moved the cursor and it hasn't rested: the column keeps the person it
        // showed (none where it showed no one), so sweeping the pointer across rows doesn't
        // flash names. A message being written, the picks, the drafts or a search still take it.
        if let Some(held) = &self.who.held
            && !self.about_something_else()
        {
            return held.who.clone();
        }
        self.person_for_cursor()
    }

    /// Whether everything the column shows of someone is here: both halves of their conversations
    /// and the count of their files.
    pub(super) fn person_complete(&self, address: &str) -> bool {
        self.who.known.iter().any(|k| k.address == address && k.from.is_some() && k.to.is_some()) && self.browse.counts.contains_key(address)
    }

    /// The person whose column comes next, so their files are asked for.
    pub(super) fn person_coming(&self) -> Option<(String, Option<String>)> {
        self.person()
    }

    /// The people of the rows either side of the cursor (the next first), by lowercased address,
    /// less the one the column is about: asked for ahead, so the next key lands on someone known.
    pub(super) fn person_ahead(&self) -> Vec<String> {
        if self.finder.is_some() || self.about_something_else() || self.list_settling() {
            return Vec::new();
        }
        let Some(item @ Item::Thread(_)) = self.cursor() else { return Vec::new() };
        let Some(at) = self.list.position(&item) else { return Vec::new() };
        // The nearest conversation row each way (headings and bundles aren't anyone's).
        let near = |up: bool| -> Option<Key> {
            let mut j = at;
            for _ in 0..4 {
                j = if up { j.checked_sub(1)? } else { j + 1 };
                if let Some(Item::Thread(k)) = row_item(self.list.row(j)?) {
                    return Some(k);
                }
            }
            None
        };
        let mut out = Vec::new();
        for k in [near(false), near(true)].into_iter().flatten() {
            if let Some(s) = self.summary(&k)
                && let Some((_, Some(a))) = self.other(&k, s)
            {
                let a = a.to_lowercase();
                if a != self.who.address && !out.contains(&a) && !a.chars().any(|c| c.is_whitespace() || c == '"') {
                    out.push(a);
                }
            }
        }
        out
    }

    /// The half of someone's question still to ask (true: mail to them), where what's known of
    /// them is from an older mailbox or missing.
    pub(super) fn person_missing(&self, address: &str) -> Option<bool> {
        match self.who.known.iter().find(|k| k.address == address && k.revision == self.latest) {
            None => Some(true),
            Some(k) if k.to.is_none() => Some(true),
            Some(k) if k.from.is_none() => Some(false),
            Some(_) => None,
        }
    }

    /// Something other than the cursor's row is what the column is about: a message being written,
    /// the picks, the drafts, the scheduled messages, a search with nothing found.
    fn about_something_else(&self) -> bool {
        self.composing_new() || self.picking() || self.in_drafts() || self.in_scheduled() || (self.finder.as_ref().is_some_and(|f| f.split.is_none() || !f.answered.is_empty()) && self.found_hits().is_empty() && self.open_key().is_none())
    }

    /// The person the cursor's row is with, as `person` has it when no pointer's move is waiting.
    fn person_for_cursor(&self) -> Option<(String, Option<String>)> {
        // The attachment browser: who sent the file under its cursor (browse.rs).
        // Until its files land, the person shown before stays (no blink between the two).
        if self.browsing() {
            return match self.browse_place() {
                Some(place) if !place.answered => self.who.last.clone(),
                _ => self.browse_person(),
            };
        }
        // Cleanup or the screener: the sender under their cursor (clean.rs).
        if let Some(sender) = self.senders_person() {
            return Some(sender);
        }
        // A message being written: its first recipient, once there is one.
        if self.composing_new() {
            let (name, address) = self.writing_to.clone().filter(|(_, a)| self.own_account(a).is_none())?;
            return Some((if name.trim().is_empty() { address.clone() } else { name }, Some(address)));
        }
        // Nor while searching with nothing found (or typed): the row under it isn't the search's.
        if self.about_something_else() {
            return None;
        }
        // A list on its way, an Undo's row still awaited: the row it lands on isn't in it yet,
        // and the column keeps the person it had rather than blinking out between the two.
        let kept = || if self.list_settling() { self.who.last.clone() } else { None };
        let Some(Item::Thread(key)) = self.cursor() else { return kept() };
        let Some(s) = self.summary(&key) else { return kept() };
        // The row is here: whoever else is in it, or no one at all (a note to self, a notice).
        let (name, address) = self.other(&key, s)?;
        (!name.trim().is_empty()).then_some((name, address))
    }

    /// The first participant who isn't the person themself under any of their addresses; None
    /// where there's no one else (a note to self, a notice from their own address).
    fn other(&self, key: &Key, s: &Summary) -> Option<(String, Option<String>)> {
        let own = |a: Option<&str>| a.is_some_and(|a| self.own_account(a).is_some());
        if let Some(p) = s.people.iter().find(|p| !p.me && !own(p.address.as_deref())) {
            return Some((crate::parts::rows::without_relay(&p.name).to_owned(), p.address.clone()));
        }
        if s.people.is_empty() && !own(s.facts.sender_address.as_deref()) {
            return Some((s.lead.clone(), s.facts.sender_address.clone()));
        }
        // Every sender is the person: whoever the open conversation's messages are also to.
        let page = self.reader.page.as_ref().filter(|_| self.reader.key.as_ref() == Some(key))?;
        page.messages.iter().flat_map(|m| m.header.to.iter().chain(&m.header.cc)).find(|p| p.address.as_deref().is_some_and(|a| !a.trim().is_empty()) && !own(p.address.as_deref())).map(|p| {
            let name = if p.name.trim().is_empty() { p.address.clone().unwrap_or_default() } else { p.name.clone() };
            (name, p.address.clone())
        })
    }

    /// Their latest conversations with the person, newest first, less the one on screen, one a
    /// subject; None until the engine has said.
    pub fn person_recent(&self) -> Option<Vec<&Summary>> {
        let address = self.person()?.1?.to_lowercase();
        let k = self.who.known.iter().find(|k| k.address == address)?;
        let (from, to) = (k.from.as_ref()?, k.to.as_ref()?);
        // The conversation left out is the one the column was about when it was held: a pointer's
        // move doesn't put another of that person's conversations in or take one out.
        // While a list is on its way the column keeps the person it had: what it leaves out is
        // the conversation it was about with them, not the cursor's row in the coming list.
        let here = match &self.who.held {
            Some(held) => held.here.clone(),
            None => match self.cursor() {
                Some(Item::Thread(key)) if !self.composing_new() && self.summary(&key).is_some() => Some(key),
                _ if !self.composing_new() && self.list_settling() => self.who.last_here.clone(),
                _ => None,
            },
        };
        let mut all: Vec<&Summary> = from.iter().chain(to).filter(|s| Some(&s.key) != here.as_ref()).collect();
        all.sort_by_key(|s| std::cmp::Reverse(s.facts.date));
        let mut seen = std::collections::HashSet::new();
        all.retain(|s| seen.insert(subject_key(&s.facts.subject)));
        all.truncate(SHOWN);
        Some(all)
    }

    /// A conversation the column lists, not the mailbox.
    pub(super) fn person_summary(&self, key: &Key) -> Option<&Summary> {
        self.who.known.iter().flat_map(|k| k.from.iter().chain(&k.to).flatten()).chain(&self.who.named.hits).find(|s| s.key == *key)
    }

    /// After anything that may have moved the cursor: when to look again, if it's someone else.
    pub(super) fn person_moved(&mut self, now: f64) -> Option<f64> {
        // The pointer moved the cursor: nothing is shown for the new row, or asked for, until it
        // has rested (a key's or a click's move lets go at once, in set_selection). So a sweep
        // across rows leaves the column as it was; the first frame after the rest shows the
        // person it ended on.
        let pointer = self.who.held.is_some();
        if let Some(held) = &self.who.held {
            if now < held.due {
                return None;
            }
            self.who.held = None;
        }
        self.who.here = match self.cursor() {
            Some(Item::Thread(key)) => Some(key),
            _ => None,
        };
        let person = self.person_for_cursor();
        // Kept while the list is settling (the column holds it); a row that's here with no one
        // else in it, or a list that has landed with no one, keeps no one.
        let present = matches!(self.cursor(), Some(Item::Thread(key)) if self.summary(&key).is_some());
        if let Some(p) = &person {
            self.who.last = Some(p.clone());
            if present {
                self.who.last_here = self.who.here.clone();
            }
        } else if present || !self.list_settling() {
            self.who.last = None;
        }
        let address = person.and_then(|p| p.1).map(|a| a.to_lowercase()).unwrap_or_default();
        if address == self.who.address {
            return None;
        }
        self.who.address = address;
        self.who.ask.clear();
        if self.who.address.is_empty() {
            return None;
        }
        self.who.due = now + if pointer { REST } else { KEY_REST };
        // The column shows the new person in this frame either way: whole where they were asked
        // for ahead (the row was beside the cursor), else their name now and the rest as it comes.
        let fresh = self.who.known.iter().any(|k| k.address == self.who.address && k.revision == self.latest && k.from.is_some() && k.to.is_some());
        if !fresh {
            self.who.ask = vec![true, false];
        }
        // Wake when the rest is due: theirs, or the people either side's.
        Some(self.who.due)
    }

    /// The command menu's words, where they could be someone's name.
    fn named_words(&self) -> Option<String> {
        if self.finder.is_some() || !self.command_verb.is_empty() || self.label_for.is_some() {
            return None;
        }
        let words = self.command_query().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let fits = words.chars().count() >= 2 && words.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '.' | '\'')) && words.chars().any(char::is_alphabetic);
        fits.then_some(words)
    }

    /// Whether the typed words only add to, or take from, the words last answered: a name being
    /// typed further, or rubbed out, whose search is still on its way.
    fn named_near(&self, words: &str) -> bool {
        let asked = &self.who.named.words;
        !asked.is_empty() && (words.starts_with(asked.as_str()) || asked.starts_with(words))
    }

    /// The words the menu's mail is under: what's typed, where it only refines (or backs off) the
    /// words the engine answered; else those words.
    fn named_now(&self) -> String {
        self.named_words().filter(|w| self.named_near(w)).unwrap_or_else(|| self.who.named.words.clone())
    }

    /// The menu's mail: the words under it, and the conversations under them, the engine's answer
    /// or, while a fresher one is out, those of the answer still called the words.
    fn named_rows(&self) -> Option<(String, Vec<&Summary>)> {
        let words = self.named_words()?;
        let named = &self.who.named;
        let hits: Vec<&Summary> = if words == named.words {
            named.hits.iter().collect()
        } else if self.named_near(&words) {
            // A letter typed or taken back: what was answered for the words before, narrowed to
            // the rows still called the words, stands in until the engine says.
            // (By address too, as the engine's from: matches: a row it found by its address stays.)
            named.hits.iter().filter(|s| self.others(s).iter().any(|n| called(n, &words)) || s.people.iter().filter(|p| !p.me).filter_map(|p| p.address.as_deref()).any(|a| called(a, &words))).collect()
        } else {
            Vec::new()
        };
        (!hits.is_empty()).then(|| (words, hits))
    }

    /// Their latest mail under the command menu's words, then all of it: the engine's answer for
    /// the words, or the rows of an answer for a word more or less, narrowed here; nothing where
    /// no sender is called that.
    pub(super) fn named_mail(&self) -> Vec<Command> {
        let Some((words, hits)) = self.named_rows() else { return Vec::new() };
        let row = |label: String, event: Event| Command { group: inbox_core::Group::Mail, label, event, keys: Vec::new(), chord: None, checked: None };
        let mut out: Vec<Command> = hits.iter().take(NAMED).map(|s| row(s.facts.subject.clone(), Event::Activate(Item::Thread(s.key.clone())))).collect();
        // Whose mail it is, where every result is one person's; the words, where it isn't.
        let whose = |s: &Summary| self.others(s).into_iter().find(|n| called(n, &words));
        let one = whose(hits[0]).filter(|one| hits.iter().all(|s| whose(s).as_ref() == Some(one)));
        let all = one.unwrap_or_else(|| format!("“{words}”"));
        out.push(row(format!("All mail from {all}"), Event::FindWith(format!("{} ", from_query(&words)))));
        // Their files, in the attachment browser (browse.rs).
        out.push(row(format!("Files from {all}"), Event::Files(super::browse::Act::FromNamed { words: words.clone(), shown: all.clone() })));
        out
    }

    /// Everyone in a conversation but the person themself, by name.
    fn others(&self, s: &Summary) -> Vec<String> {
        s.people.iter().filter(|p| !p.me && !p.address.as_deref().is_some_and(|a| self.own_account(a).is_some())).map(|p| crate::parts::rows::without_relay(&p.name).to_owned()).collect()
    }

    /// Who a result under the menu's words is with: whoever is called that, else whoever else is
    /// in it; "Me" for mail with no one else in it.
    pub fn named_other(&self, s: &Summary) -> String {
        let words = self.named_now();
        let others = self.others(s);
        others.iter().find(|n| called(n, &words)).or(others.first()).cloned().unwrap_or_else(|| "Me".to_owned())
    }

    fn named_answer(&mut self, words: String, page: Option<inbox_api::SearchPage>) {
        // The row under the menu's cursor stays under it as the mail under the words changes.
        let at = match &self.overlay {
            Overlay::Commands { active, .. } if *active > 0 => self.filtered_commands().get(*active).map(|c| c.event.clone()),
            _ => None,
        };
        let mut hits: Vec<Summary> = page.map(|p| p.hits.into_iter().map(|h| h.row).collect()).unwrap_or_default();
        hits.sort_by_key(|s| std::cmp::Reverse(s.facts.date));
        // The engine's top results come again in their place by date.
        let mut seen = std::collections::HashSet::new();
        hits.retain(|s| seen.insert(s.key.clone()));
        self.who.named = Named { asked: self.who.named.asked.clone(), words, hits };
        if let Some(event) = at
            && let Some(n) = self.filtered_commands().iter().position(|c| c.event == event)
            && let Overlay::Commands { active, .. } = &mut self.overlay
        {
            *active = n;
        }
        self.revs.overlay += 1;
    }

    pub(super) fn person_request(&mut self) -> Option<Req> {
        if let Some(words) = self.named_words().filter(|w| !self.who.busy && *w != self.who.named.asked) {
            self.who.named.asked = words.clone();
            self.who.busy = true;
            return Some(Req::Person { address: words, to: false });
        }
        if self.who.busy || self.last_now < self.who.due || self.finder.is_some() {
            return None;
        }
        if !self.who.ask.is_empty() && !self.who.address.is_empty() {
            // An address is one word to search's parser; anything else isn't asked.
            if self.who.address.chars().any(|c| c.is_whitespace() || c == '"') {
                self.who.ask.clear();
                return None;
            }
            let to = self.who.ask.remove(0);
            self.who.busy = true;
            return Some(Req::Person { address: self.who.address.clone(), to });
        }
        // The cursor's person is here (or there is none): the people either side, a half at a time.
        let ahead = self.person_ahead().into_iter().find_map(|a| self.person_missing(&a).map(|to| (a, to)));
        let (address, to) = ahead?;
        self.who.busy = true;
        Some(Req::Person { address, to })
    }

    /// Whether both halves of the question about this person are out or answered.
    pub(super) fn person_asked(&self, address: &str) -> bool {
        self.who.address == address && self.who.ask.is_empty() && self.who.known.iter().any(|k| k.address == address)
    }

    pub(super) fn person_answer(&mut self, address: String, to: bool, page: Option<inbox_api::SearchPage>) {
        self.who.busy = false;
        // A person by address, or the command menu's words.
        if !address.contains('@') {
            return self.named_answer(address, page);
        }
        let rows: Vec<Summary> = page.map(|p| p.hits.into_iter().map(|h| h.row).collect()).unwrap_or_default();
        let revision = self.latest;
        let at = match self.who.known.iter().position(|k| k.address == address) {
            Some(at) => at,
            None => {
                self.who.known.truncate(KEPT - 1);
                self.who.known.insert(0, Known { address, revision, from: None, to: None });
                0
            }
        };
        let k = &mut self.who.known[at];
        k.revision = revision;
        if to { k.to = Some(rows) } else { k.from = Some(rows) }
        self.revs.reader += 1;
    }
}
