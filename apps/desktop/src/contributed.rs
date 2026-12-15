//! Commands contributed from outside the command menu's own code: the service's declared actions
//! (`crate::agents` reads them and declares them here) and any built-in an app lane adds. The
//! command menu (⌘K), a row's right-click menu and the open conversation's More list them as if
//! they were built in, each on the conversation it was opened on, or the picked ones.
//!
//! To add one, put one line in [`BUILT_IN`], for example a service action of your own:
//!
//! ```ignore
//! Entry::new("inbox.unsubscribe", "Unsubscribe", "agent unsubscribe", Needs::One, MENU, Press::Action(Cow::Borrowed("inbox.unsubscribe"))),
//! ```
//!
//! `Entry::new(...).when(|mail| ...)` offers it only while that holds; `.key(hotkey)` gives it a
//! key (a letter or digit, alone, with ⇧ or with ⇧⌘), which ⌘K shows and the list and the open
//! conversation act on; `hover: Some(label)` (set on the struct) shows it under the pointer beside
//! Done and Remind me, the first two such only. A press runs the
//! service's action of that id through the agents worker (`Press::Action`), steps the mail with
//! an event (`Press::Event`) or calls the app (`Press::Call`); it gets the conversations it's for.
//! A declared action with the same id as a built-in one isn't listed twice: the built-in wins.

use std::borrow::Cow;
use std::cell::RefCell;

use std::sync::LazyLock;

use inbox_api::Key;
use inbox_core::Hotkey;

use crate::mail::{Event, Mail};

/// How many conversations a command needs to be offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    /// None: it's offered whatever is in question.
    Nothing,
    /// Exactly one conversation.
    One,
    /// One or more (all the picked ones).
    Some,
}

impl Needs {
    pub fn fits(self, n: usize) -> bool {
        match self {
            Needs::Nothing => true,
            Needs::One => n == 1,
            Needs::Some => n >= 1,
        }
    }
}

/// Where a command is listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// The command menu (⌘K).
    pub menu: bool,
    /// A conversation's right-click menu.
    pub row: bool,
    /// The open conversation's More.
    pub reader: bool,
}

/// In the command menu only.
pub const MENU: Shown = Shown { menu: true, row: false, reader: false };
/// In the command menu, a row's menu and the open conversation's More.
pub const EVERYWHERE: Shown = Shown { menu: true, row: true, reader: true };

/// What a press does, given the conversations it's for.
#[derive(Clone, Debug)]
pub enum Press {
    /// The service's action of this id (POST /api/agents/actions/{id}/run), through the agents
    /// worker; its result is the notice.
    Action(Cow<'static, str>),
    /// An event for the mail model.
    Event(fn(&[Key]) -> Event),
    /// A call on the app, with the frame's Tx.
    Call(fn(&mut crate::app::App, &[Key], &mut rune::Tx)),
}

fn always(_: &Mail) -> bool {
    true
}

/// One contributed command.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: Cow<'static, str>,
    /// As the menus show it, sentence case.
    pub name: Cow<'static, str>,
    /// Other words it's found by in the command menu, beside its name's.
    pub words: &'static str,
    pub needs: Needs,
    pub shown: Shown,
    /// Whether it's offered now.
    pub offered: fn(&Mail) -> bool,
    pub press: Press,
    /// Its key, if it has one.
    pub key: Option<Hotkey>,
    /// Shown under the pointer on a row, with these words (its name, or a shorter label).
    pub hover: Option<Cow<'static, str>>,
}

impl Entry {
    pub const fn new(id: &'static str, name: &'static str, words: &'static str, needs: Needs, shown: Shown, press: Press) -> Entry {
        Entry { id: Cow::Borrowed(id), name: Cow::Borrowed(name), words, needs, shown, offered: always, press, key: None, hover: None }
    }

    /// Run by `key` too.
    pub const fn key(mut self, key: Hotkey) -> Entry {
        self.key = Some(key);
        self
    }

    /// Offered only while `offered` holds.
    pub const fn when(mut self, offered: fn(&Mail) -> bool) -> Entry {
        self.offered = offered;
        self
    }
}

/// The app's own contributed commands: one line each.
pub const BUILT_IN: &[Entry] = &[];

thread_local! {
    /// The service's actions, as the agents worker last read them.
    static DECLARED: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
}

/// The service's actions now (the agents worker, each time it reads them).
pub fn declare(entries: Vec<Entry>) {
    DECLARED.with(|d| *d.borrow_mut() = entries);
}

/// Every contributed command, the built-in ones first.
pub fn all() -> Vec<Entry> {
    let mut out: Vec<Entry> = BUILT_IN.to_vec();
    DECLARED.with(|d| out.extend(d.borrow().iter().filter(|e| !BUILT_IN.iter().any(|b| b.id == e.id)).cloned()));
    out
}

pub fn find(id: &str) -> Option<Entry> {
    all().into_iter().find(|e| e.id == id)
}

/// Those to list where `place` says, for `n` conversations in question.
pub fn offered(mail: &Mail, n: usize, place: fn(Shown) -> bool) -> Vec<Entry> {
    all().into_iter().filter(|e| place(e.shown) && e.needs.fits(n) && (e.offered)(mail)).collect()
}

/// The other words `id` is found by.
pub fn words(id: &str) -> &'static str {
    find(id).map_or("", |e| e.words)
}

/// Whether `id` acts on conversations (so a menu's choice is for the one it was opened on).
pub fn on_conversations(id: &str) -> bool {
    find(id).is_some_and(|e| e.needs != Needs::Nothing)
}

/// Every key a contributed command can have (a letter or digit, alone, with ⇧, with ⇧⌘), so a
/// command's keys can be the `'static` slice the command menu's commands carry.
static KEYS: LazyLock<Vec<Hotkey>> = LazyLock::new(|| {
    ('a'..='z')
        .chain('0'..='9')
        .flat_map(|c| {
            let key = inbox_core::Key::Char(c);
            [Hotkey::plain(key), Hotkey::shift(key), Hotkey { key, shift: true, primary: true }]
        })
        .collect()
});

/// `key` as a command's keys: none for a key no contributed command can have.
pub fn keys_of(key: Option<Hotkey>) -> &'static [Hotkey] {
    let all: &'static [Hotkey] = &KEYS;
    key.and_then(|k| all.iter().position(|x| *x == k)).map_or(&[], |at| &all[at..=at])
}

/// Whether `key` is a contributed command's (the keys treat it as a letter command).
pub fn is_key(key: Hotkey) -> bool {
    all().iter().any(|e| e.key == Some(key))
}

/// What shows under the pointer on a row: the first two offered with a hover label.
pub fn hovering(mail: &Mail) -> Vec<Entry> {
    all().into_iter().filter(|e| e.hover.is_some() && e.needs.fits(1) && (e.offered)(mail)).take(2).collect()
}
