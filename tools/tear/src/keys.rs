//! inbox-keys: the list's keys in the headless app on the demo mail, read back from its element
//! tree. Every trial starts from the demo's Important tab in a throwaway profile, and each act
//! replays the trial's keys into a fresh run of the app, so the observation is the app's own:
//! the rows in order, the cursor, the picks, the flags and the open conversation.

use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs::{self, File};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_mbt_core::{Choice, HostAdapter, IdleRule, MbtError, Model, Transition};
use tear_run::stepping::{SteppingRegistry, SuiteRegistration};
use tempfile::TempDir;

/// The pinned clock the app runs at: the demo's dates are read from it.
const NOW: &str = "2026-11-29T10:06:00-05:00";
/// One key 0.5 s in, then 0.25 s apart, and the tree read 0.6 s after the last.
const FIRST_KEY: f64 = 0.5;
const KEY_GAP: f64 = 0.25;
const SETTLE: f64 = 0.6;
const TIMEOUT: Duration = Duration::from_secs(60);

/// (row key in the tree, who the row names, its subject, unread, starred): the demo inbox's
/// rows in the zen scene's Important tab, in order, discovered once at the pinned clock.
type DemoRow = (&'static str, &'static str, &'static str, bool, bool);

const DEMO_ROWS: [DemoRow; 29] = [
    ("family:t0001", "Sasha Ellis", "Sunday afternoon", true, false),
    ("work:t0002", "Marcus Bell", "Lunch?", true, false),
    ("work:t0003", "Priya Raman", "Q1 planning doc, your section", true, false),
    ("work:t0004", "Marcus, Tomás", "Flaky sync test on CI", true, false),
    ("personal:t0005", "Ana, me", "Saturday?", true, false),
    ("family:t0006", "Sasha, me", "Pip's party on Saturday", true, false),
    ("work:t0007", "Hana, me", "New empty states for the notebook view", false, true),
    ("studio:t0008", "Juliet Marsh", "Wren & Fox menu boards", true, true),
    ("personal:t0009", "Sam Whitaker", "Climbing gym membership", false, false),
    ("work:t0010", "Priya Raman", "Conflict viewer design review", true, false),
    ("club:t0011", "Fergus Doyle", "Crew list for Sunday", true, false),
    ("work:t0012", "Tomás Ortega", "Code freeze for 4.13", false, false),
    ("personal:t0013", "Leah, Maya", "Book club: December pick", true, false),
    ("work:t0014", "Grace Liu", "Your laptop refresh", true, false),
    ("work:t0016", "Dev Malhotra", "All hands moved to Friday", false, false),
    ("studio:t0017", "Theo Brandt", "Website quote for Brandt Cycles", true, false),
    ("personal:t0018", "Tara Quinn", "Your check-up on Tuesday", false, false),
    ("personal:t0019", "Carol, me", "Christmas plans", false, true),
    ("family:t0021", "Danny Reyes", "No training this week", false, false),
    ("personal:t0022", "Nora, me", "Boiler service on the 4th", false, false),
    ("work:t0024", "Inês, me", "Three tickets about duplicate entries", false, false),
    ("studio:t0025", "Oskar Feld", "Proof for Wren & Fox", false, false),
    ("club:t0026", "Lucy, me", "Joining the club", false, false),
    ("work:t0027", "Olu Adeyemi", "Sync latency numbers for October", false, false),
    ("personal:t0028", "Kofi Mensah", "Long time!", false, false),
    ("personal:t0030", "Maya Chen", "Photos from the wedding", false, false),
    ("personal:t0032", "Ben, me", "Dad's 70th", false, true),
    ("family:t0035", "Ruth Morgan", "Apple cake", false, false),
    ("club:t0037", "Henrik Aas", "Winter training plan", false, false),
];

fn demo_row(id: &str) -> Option<&'static DemoRow> {
    DEMO_ROWS.iter().find(|r| r.0 == id)
}

fn subject(id: &str) -> String {
    demo_row(id).map_or_else(|| id.to_owned(), |r| r.2.to_owned())
}

/// The list's state: the rows still there in order, the cursor, the picks, each known row's
/// flags, the open conversation, and Z's and Shift-Z's history of list changes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeysState {
    pub listed: Vec<String>,
    pub cursor: String,
    pub picks: BTreeSet<String>,
    pub unread: BTreeSet<String>,
    pub starred: BTreeSet<String>,
    pub open: Option<String>,
    /// Newest first.
    pub undo: Vec<ListChange>,
    /// Newest first.
    pub redo: Vec<ListChange>,
}

/// One list change, as Z and Shift-Z see it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ListChange {
    /// Done or Delete took these rows out. Z puts the list back as it was, on the same cursor;
    /// Shift-Z takes the rows out again and moves the cursor as the first removal did.
    Removed {
        keys: Vec<String>,
        listed: Vec<String>,
        cursor: String,
    },
    /// S set these rows' star to `on` (or off). Z puts the flags back and returns to the cursor
    /// the person had; Shift-Z sets them again where the cursor is now.
    Starred {
        keys: Vec<String>,
        on: bool,
        cursor: String,
    },
    /// U, the same for unread.
    Read {
        keys: Vec<String>,
        on: bool,
        cursor: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeysAction {
    /// "J K, ↓ ↑ | Next, previous" (docs/style.md, "Keys").
    #[serde(rename = "j")]
    Next,
    #[serde(rename = "ArrowDown")]
    NextArrow,
    #[serde(rename = "k")]
    Previous,
    #[serde(rename = "ArrowUp")]
    PreviousArrow,
    /// "E, ⇧E | Mark done, back to the inbox" (docs/style.md, "Keys").
    #[serde(rename = "E")]
    Done,
    /// "#, ! | Delete, mark as spam (in Spam: not spam, as ⇧E is)" (docs/style.md, "Keys"):
    /// Delete goes to Trash.
    #[serde(rename = "#")]
    Delete,
    /// "S, U | Star, read or unread" (docs/style.md, "Keys").
    #[serde(rename = "S")]
    Star,
    #[serde(rename = "U")]
    Read,
    /// "X, ⌘A | Select, select all" (docs/style.md, "Keys"); "a check takes the dot's place"
    /// (docs/style.md, "Picking").
    #[serde(rename = "X")]
    Pick,
    /// "Z, ⇧Z | Undo, redo" (docs/style.md, "Keys").
    #[serde(rename = "Z")]
    Undo,
    #[serde(rename = "Shift-Z")]
    Redo,
    /// "↩ O | Open" (docs/style.md, "Keys").
    #[serde(rename = "Enter")]
    Open,
    /// "Esc is back on the same row" (docs/style.md, "Conversation").
    #[serde(rename = "Escape")]
    Back,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeysRow {
    pub subject: String,
    pub unread: bool,
    pub starred: bool,
}

/// What the app shows: the same from the model and from the tree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum KeysObs {
    Screen {
        rows: Vec<KeysRow>,
        cursor: String,
        picks: Vec<String>,
        open: Option<String>,
    },
    /// A non-zero exit, a panic or no exit at all in a minute: the model never predicts one.
    Crashed { why: String },
}

#[derive(Clone, Copy)]
pub struct KeysModel;

impl Model for KeysModel {
    type State = KeysState;
    type Action = KeysAction;
    type Obs = KeysObs;

    fn id(&self) -> &'static str {
        "inbox-keys"
    }

    fn description(&self) -> &'static str {
        "The list's keys on the demo mail in the headless app, read back from its element tree"
    }

    fn initial(&self) -> Self::State {
        let listed: Vec<String> = DEMO_ROWS.iter().map(|r| r.0.to_owned()).collect();
        KeysState {
            cursor: listed[0].clone(),
            listed,
            picks: BTreeSet::new(),
            unread: DEMO_ROWS.iter().filter(|r| r.3).map(|r| r.0.to_owned()).collect(),
            starred: DEMO_ROWS.iter().filter(|r| r.4).map(|r| r.0.to_owned()).collect(),
            open: None,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    fn choices(&self, state: &Self::State) -> Vec<Choice<Self::Action>> {
        // With a conversation open the list is out of reach; Esc is the way back.
        if state.open.is_some() {
            return vec![Choice::exact(KeysAction::Back)];
        }
        // Nothing left to act on (not reachable from the demo's rows under the step cap): only
        // the history is left.
        if state.listed.is_empty() {
            let mut choices = Vec::new();
            if !state.undo.is_empty() {
                choices.push(Choice::exact(KeysAction::Undo));
            }
            if !state.redo.is_empty() {
                choices.push(Choice::exact(KeysAction::Redo));
            }
            return choices;
        }
        let mut choices = vec![
            Choice::exact(KeysAction::Next),
            Choice::exact(KeysAction::NextArrow),
            Choice::exact(KeysAction::Previous),
            Choice::exact(KeysAction::PreviousArrow),
            Choice::exact(KeysAction::Done),
            Choice::exact(KeysAction::Delete),
            Choice::exact(KeysAction::Star),
            Choice::exact(KeysAction::Read),
            Choice::exact(KeysAction::Pick),
            Choice::exact(KeysAction::Open),
        ];
        if !state.undo.is_empty() {
            choices.push(Choice::exact(KeysAction::Undo));
        }
        if !state.redo.is_empty() {
            choices.push(Choice::exact(KeysAction::Redo));
        }
        choices
    }

    fn step(&self, state: &Self::State, action: &Self::Action) -> Transition<Self::State, Self::Obs> {
        let mut next = state.clone();
        match action {
            KeysAction::Next | KeysAction::NextArrow => {
                next.cursor = moved(&state.listed, &state.cursor, 1);
            }
            KeysAction::Previous | KeysAction::PreviousArrow => {
                next.cursor = moved(&state.listed, &state.cursor, -1);
            }
            KeysAction::Done | KeysAction::Delete => {
                // The cursor's row, or every picked row. The cursor goes to the row that took
                // its place (the next one, else the previous), and the picks go (mail/pick.rs).
                let keys = acted_rows(state);
                next.undo.insert(
                    0,
                    ListChange::Removed {
                        keys: keys.iter().cloned().collect(),
                        listed: state.listed.clone(),
                        cursor: state.cursor.clone(),
                    },
                );
                remove(&mut next, &keys, true);
                next.redo.clear();
            }
            KeysAction::Star => {
                let keys = acted_rows(state);
                // One row toggles; with picks it is all or none: all starred clears them, else
                // all are starred (Mail::bulk_toggle).
                let on = if state.picks.is_empty() {
                    !state.starred.contains(&state.cursor)
                } else {
                    !keys.iter().all(|k| state.starred.contains(k))
                };
                for k in &keys {
                    if on {
                        next.starred.insert(k.clone());
                    } else {
                        next.starred.remove(k);
                    }
                }
                next.undo.insert(
                    0,
                    ListChange::Starred {
                        keys: keys.into_iter().collect(),
                        on,
                        cursor: state.cursor.clone(),
                    },
                );
                next.redo.clear();
            }
            KeysAction::Read => {
                let keys = acted_rows(state);
                // All read marks every picked row unread; otherwise every picked row read. One
                // row toggles (mail/pick.rs, bulk_toggle).
                let on = if state.picks.is_empty() {
                    !state.unread.contains(&state.cursor)
                } else {
                    keys.iter().all(|k| !state.unread.contains(k))
                };
                for k in &keys {
                    if on {
                        next.unread.insert(k.clone());
                    } else {
                        next.unread.remove(k);
                    }
                }
                next.undo.insert(
                    0,
                    ListChange::Read {
                        keys: keys.into_iter().collect(),
                        on,
                        cursor: state.cursor.clone(),
                    },
                );
                next.redo.clear();
            }
            KeysAction::Pick => {
                if !next.picks.remove(&state.cursor) {
                    next.picks.insert(state.cursor.clone());
                }
            }
            KeysAction::Undo => {
                if let Some(change) = next.undo.first().cloned() {
                    next.undo.remove(0);
                    undo(&mut next, &change);
                    // Z's newest change is what Shift-Z does again first.
                    next.redo.insert(0, change);
                }
            }
            KeysAction::Redo => {
                if let Some(change) = next.redo.first().cloned() {
                    next.redo.remove(0);
                    // Done again where the person is now: its cursor is this step's, not the
                    // one the change was first made from (Mail::redo).
                    let again = redo(&mut next, &change);
                    next.undo.insert(0, again);
                }
            }
            KeysAction::Open => {
                // Opening reads it: "the demo's Open marks it read in the engine"
                // (Mail::open_reader). It is the engine's read, not a change Z takes back.
                next.open = Some(state.cursor.clone());
                next.unread.remove(&state.cursor);
            }
            KeysAction::Back => next.open = None,
        }
        Transition::exact(next.clone(), observe(&next))
    }
}

/// The rows an action acts on: the picks, else the cursor's.
fn acted_rows(state: &KeysState) -> BTreeSet<String> {
    if state.picks.is_empty() {
        BTreeSet::from([state.cursor.clone()])
    } else {
        state.picks.clone()
    }
}

fn moved(listed: &[String], cursor: &str, delta: i64) -> String {
    let Some(at) = listed.iter().position(|k| k == cursor) else {
        return cursor.to_owned();
    };
    let to = (at as i64 + delta).clamp(0, listed.len() as i64 - 1) as usize;
    listed[to].clone()
}

/// The next row that stays, else the one before (Mail::next_after).
fn next_after(listed: &[String], cursor: &str, removed: &BTreeSet<String>) -> String {
    let at = listed.iter().position(|k| k == cursor).unwrap_or(0);
    listed[at + 1..]
        .iter()
        .find(|k| !removed.contains(*k))
        .or_else(|| listed[..at].iter().rev().find(|k| !removed.contains(*k)))
        .cloned()
        .unwrap_or_else(|| cursor.to_owned())
}

fn remove(state: &mut KeysState, keys: &BTreeSet<String>, clear_picks: bool) {
    let listed = state.listed.clone();
    let cursor_removed = keys.contains(&state.cursor);
    state.listed.retain(|k| !keys.contains(k));
    if clear_picks {
        state.picks.clear();
    } else {
        // A pick on a row that left goes; the person's picks on rows that stay are theirs.
        state.picks.retain(|k| !keys.contains(k));
    }
    if cursor_removed {
        state.cursor = next_after(&listed, &state.cursor, keys);
    }
}

fn undo(state: &mut KeysState, change: &ListChange) {
    match change {
        ListChange::Removed { listed, cursor, .. } => {
            state.listed = listed.clone();
            state.cursor = cursor.clone();
        }
        ListChange::Starred { keys, on, cursor } => {
            for k in keys {
                if *on {
                    state.starred.remove(k);
                } else {
                    state.starred.insert(k.clone());
                }
            }
            state.cursor = cursor.clone();
        }
        ListChange::Read { keys, on, cursor } => {
            for k in keys {
                if *on {
                    state.unread.remove(k);
                } else {
                    state.unread.insert(k.clone());
                }
            }
            state.cursor = cursor.clone();
        }
    }
}

/// Does the change again where the person is now, and says what Z would take back next.
fn redo(state: &mut KeysState, change: &ListChange) -> ListChange {
    match change {
        ListChange::Removed { keys, .. } => {
            let keys: BTreeSet<String> = keys.iter().cloned().collect();
            let listed = state.listed.clone();
            let cursor = state.cursor.clone();
            remove(state, &keys, false);
            ListChange::Removed {
                keys: keys.into_iter().collect(),
                listed,
                cursor,
            }
        }
        ListChange::Starred { keys, on, .. } => {
            for k in keys {
                if *on {
                    state.starred.insert(k.clone());
                } else {
                    state.starred.remove(k);
                }
            }
            ListChange::Starred {
                keys: keys.clone(),
                on: *on,
                cursor: state.cursor.clone(),
            }
        }
        ListChange::Read { keys, on, .. } => {
            for k in keys {
                if *on {
                    state.unread.insert(k.clone());
                } else {
                    state.unread.remove(k);
                }
            }
            ListChange::Read {
                keys: keys.clone(),
                on: *on,
                cursor: state.cursor.clone(),
            }
        }
    }
}

fn observe(state: &KeysState) -> KeysObs {
    KeysObs::Screen {
        rows: state
            .listed
            .iter()
            .map(|id| KeysRow {
                subject: subject(id),
                unread: state.unread.contains(id),
                starred: state.starred.contains(id),
            })
            .collect(),
        cursor: subject(&state.cursor),
        picks: state
            .listed
            .iter()
            .filter(|id| state.picks.contains(*id))
            .map(|id| subject(id))
            .collect(),
        open: state.open.as_ref().map(|id| subject(id)),
    }
}

/// One app process at a time, however many trials tear runs.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// An idle snapshot of the list: its rows' subjects, the cursor's, and whether the app crashed.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct KeysIdle {
    pub rows: Vec<String>,
    pub cursor: Option<String>,
    pub crashed: bool,
}

pub struct KeysHost {
    dir: Option<TempDir>,
    inbox: PathBuf,
    repo: PathBuf,
    /// The trial's keys, in order: each act replays all of them into a fresh app.
    actions: Vec<KeysAction>,
    last: Option<KeysObs>,
}

impl KeysHost {
    pub fn new() -> Self {
        Self {
            dir: None,
            inbox: PathBuf::new(),
            repo: PathBuf::new(),
            actions: Vec::new(),
            last: None,
        }
    }

    /// Runs the app with the trial's keys so far and reads its tree.
    fn replay(&mut self) -> Result<KeysObs, MbtError> {
        let dir = self
            .dir
            .as_ref()
            .ok_or_else(|| MbtError::new("the trial's scratch folder isn't open"))?;
        let script = dir.path().join("script.json");
        let tree = dir.path().join("tree.json");
        let stdout = dir.path().join("stdout.txt");
        let stderr = dir.path().join("stderr.txt");
        let at = if self.actions.is_empty() {
            SETTLE
        } else {
            FIRST_KEY + KEY_GAP * (self.actions.len() - 1) as f64 + SETTLE
        };
        let events: Vec<Value> = self
            .actions
            .iter()
            .enumerate()
            .map(|(i, action)| {
                let mut event = json!({
                    "t": FIRST_KEY + KEY_GAP * i as f64,
                    "type": "key",
                    "name": action.key(),
                });
                if action.shift() {
                    event["shift"] = json!(true);
                }
                event
            })
            .collect();
        fs::write(&script, json!({ "events": events }).to_string())
            .map_err(|e| MbtError::new(format!("writing {}: {e}", script.display())))?;
        let _ = fs::remove_file(&tree);
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let out = File::create(&stdout)
            .map_err(|e| MbtError::new(format!("writing {}: {e}", stdout.display())))?;
        let err = File::create(&stderr)
            .map_err(|e| MbtError::new(format!("writing {}: {e}", stderr.display())))?;
        let mut command = Command::new("nice");
        command
            .arg("-n")
            .arg("10")
            .arg(&self.inbox)
            .arg("--scene")
            .arg("zen")
            .arg("--size")
            .arg("1200x800")
            .arg("--script")
            .arg(&script)
            .arg("--tree")
            .arg(&tree)
            .arg("--at")
            .arg(format!("{at:.2}"))
            .current_dir(&self.repo)
            .env("INBOX_NOW", NOW)
            .env("TZ", "America/New_York")
            .env("INBOX_REDUCE_MOTION", "1")
            // A throwaway demo profile every run: the same mail, never the person's.
            .env_remove("INBOX_PROFILE")
            .env_remove("RUNE_DIRS_ROOT")
            .env_remove("INBOX_REAL_PROFILE")
            .stdin(Stdio::null())
            .stdout(Stdio::from(out))
            .stderr(Stdio::from(err));
        let mut child = command
            .spawn()
            .map_err(|e| MbtError::new(format!("couldn't run {}: {e}", self.inbox.display())))?;
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if started.elapsed() < TIMEOUT => {
                    std::thread::sleep(Duration::from_millis(25));
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(MbtError::new(format!(
                        "waiting for {}: {e}",
                        self.inbox.display()
                    )));
                }
            }
        };
        let out = fs::read_to_string(&stdout).unwrap_or_default();
        let err = fs::read_to_string(&stderr).unwrap_or_default();
        let Some(status) = status else {
            return Ok(KeysObs::Crashed {
                why: format!("the app didn't exit within {} s", TIMEOUT.as_secs()),
            });
        };
        if let Some(line) = out.lines().chain(err.lines()).find(|l| l.contains("panicked at")) {
            return Ok(KeysObs::Crashed {
                why: format!("panicked: {}", line.trim()),
            });
        }
        if !status.success() {
            let why = err
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .or_else(|| out.lines().rev().find(|l| !l.trim().is_empty()))
                .unwrap_or("no output")
                .trim();
            return Ok(KeysObs::Crashed {
                why: format!("exited {status}: {why}"),
            });
        }
        let text = fs::read_to_string(&tree)
            .map_err(|e| MbtError::new(format!("inbox exited 0 but wrote no tree: {e}")))?;
        let tree: Value = serde_json::from_str(&text)
            .map_err(|e| MbtError::new(format!("the tree isn't JSON: {e}")))?;
        parse_tree(&tree)
    }
}

impl HostAdapter<KeysModel> for KeysHost {
    type IdleSnapshot = KeysIdle;
    type Error = MbtError;

    fn open(&mut self, _seed: u64) -> Result<(), Self::Error> {
        let mut missing = Vec::new();
        for name in ["INBOX_BIN", "INBOXCTL_BIN", "INBOX_REPO", "BUN"] {
            if env::var_os(name).is_none_or(|v| v.is_empty()) {
                missing.push(name);
            }
        }
        if !missing.is_empty() {
            return Err(MbtError::new(format!(
                "the inbox-keys host reads INBOX_BIN, INBOXCTL_BIN, INBOX_REPO and BUN from its environment (README.md); missing: {}",
                missing.join(", ")
            )));
        }
        self.inbox = PathBuf::from(env::var_os("INBOX_BIN").expect("checked above"));
        self.repo = PathBuf::from(env::var_os("INBOX_REPO").expect("checked above"));
        if !self.inbox.is_file() {
            return Err(MbtError::new(format!(
                "INBOX_BIN {} isn't a file",
                self.inbox.display()
            )));
        }
        if !self.repo.is_dir() {
            return Err(MbtError::new(format!(
                "INBOX_REPO {} isn't a directory",
                self.repo.display()
            )));
        }
        self.dir = Some(
            TempDir::new().map_err(|e| MbtError::new(format!("a scratch folder: {e}")))?,
        );
        self.actions.clear();
        // The initial settle has no step of its own: run the app once as a trial starts so its
        // first tree is the one the idle rule judges.
        self.last = Some(self.replay()?);
        Ok(())
    }

    fn act(&mut self, action: &KeysAction) -> Result<KeysObs, Self::Error> {
        self.actions.push(*action);
        let obs = self.replay()?;
        self.last = Some(obs.clone());
        Ok(obs)
    }

    fn snapshot_idle(&mut self) -> Result<Self::IdleSnapshot, Self::Error> {
        Ok(match &self.last {
            Some(KeysObs::Screen { rows, cursor, .. }) => KeysIdle {
                rows: rows.iter().map(|r| r.subject.clone()).collect(),
                cursor: Some(cursor.clone()),
                crashed: false,
            },
            // No tree to judge: the crash is the step's observation.
            Some(KeysObs::Crashed { .. }) | None => KeysIdle {
                rows: Vec::new(),
                cursor: None,
                crashed: true,
            },
        })
    }

    fn close(&mut self) -> Result<(), Self::Error> {
        self.dir = None;
        self.actions.clear();
        self.last = None;
        Ok(())
    }
}

impl KeysAction {
    /// The Rune script's key name (Rune calls the arrows Down and Up).
    fn key(self) -> &'static str {
        match self {
            Self::Next => "j",
            Self::NextArrow => "Down",
            Self::Previous => "k",
            Self::PreviousArrow => "Up",
            Self::Done => "e",
            Self::Delete => "#",
            Self::Star => "s",
            Self::Read => "u",
            Self::Pick => "x",
            Self::Undo => "z",
            Self::Redo => "z",
            Self::Open => "Enter",
            Self::Back => "Escape",
        }
    }

    fn shift(self) -> bool {
        matches!(self, Self::Redo)
    }
}

/// The rows the tree shows: its listbox and row keys, each row's subject, its unread and starred
/// state (the row's label says it once: docs/style.md, "A row is spoken once"), a pick's check
/// where the dot was, and the open conversation's article.
fn parse_tree(tree: &Value) -> Result<KeysObs, MbtError> {
    let elements = tree
        .get("elements")
        .and_then(Value::as_array)
        .ok_or_else(|| MbtError::new("the tree has no elements"))?;
    let mut by_path: HashMap<&str, &Value> = HashMap::new();
    for e in elements {
        if let Some(path) = string(e, "path") {
            by_path.insert(path, e);
        }
    }
    let list = elements
        .iter()
        .find(|e| string(e, "role") == Some("listbox") && string(e, "key") == Some("message-list"))
        .ok_or_else(|| MbtError::new("the tree has no message list"))?;
    let list_path = string(list, "path").ok_or_else(|| MbtError::new("the list has no path"))?;
    let rows = elements
        .iter()
        .find(|e| {
            string(e, "key").is_some_and(|k| k.starts_with("message-rows"))
                && string(e, "path").is_some_and(|p| p.starts_with(list_path))
        })
        .ok_or_else(|| MbtError::new("the message list has no rows"))?;
    let rows_path = string(rows, "path").ok_or_else(|| MbtError::new("the rows have no path"))?;
    let prefix = format!("{rows_path}/");
    let mut read = Vec::new();
    for e in elements {
        if string(e, "role") != Some("option") {
            continue;
        }
        let Some(path) = string(e, "path") else {
            continue;
        };
        let Some(key) = path.strip_prefix(&prefix) else {
            continue;
        };
        if key.is_empty() || key.contains('/') {
            continue;
        }
        let label =
            string(e, "label").ok_or_else(|| MbtError::new(format!("row {key} has no label")))?;
        let (unread, starred) = label_flags(label);
        let subject_path = format!("{path}/row/body/line/subject");
        let subject = by_path
            .get(subject_path.as_str())
            .and_then(|s| string(s, "text"))
            .ok_or_else(|| MbtError::new(format!("row {key} has no subject")))?;
        let dot = format!("{path}/row/body/dot/");
        let picked = elements.iter().any(|p| {
            string(p, "key") == Some("pick-check")
                && string(p, "path").is_some_and(|q| q.starts_with(&dot))
        });
        let selected = e
            .get("itemSelected")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        read.push(RowRead {
            key: key.to_owned(),
            subject: subject.to_owned(),
            unread,
            starred,
            picked,
            selected,
        });
    }
    if read.is_empty() {
        return Err(MbtError::new("the message list shows no rows"));
    }
    let open = elements
        .iter()
        .find(|e| string(e, "key") == Some("reader") && string(e, "role") == Some("article"))
        .and_then(|e| string(e, "label"))
        .map(str::to_owned);
    let cursor = if let Some(open) = &open {
        // The conversation's row is the cursor's ("Esc is back on the same row").
        let mut hit = read.iter().filter(|r| &r.subject == open);
        match (hit.next(), hit.next()) {
            (Some(one), None) => one.key.clone(),
            _ => selected_cursor(&read)
                .ok_or_else(|| MbtError::new(format!("no row is the cursor for {open:?}")))?,
        }
    } else {
        // The list names its cursor's row as its active descendant.
        active_descendant(tree)
            .and_then(|key| read.iter().find(|r| r.key == key))
            .map(|r| r.key.clone())
            .or_else(|| selected_cursor(&read))
            .ok_or_else(|| MbtError::new("the list shows no cursor row"))?
    };
    let cursor = read
        .iter()
        .find(|r| r.key == cursor)
        .map(|r| r.subject.clone())
        .ok_or_else(|| MbtError::new(format!("the cursor {cursor:?} isn't a listed row")))?;
    Ok(KeysObs::Screen {
        rows: read
            .iter()
            .map(|r| KeysRow {
                subject: r.subject.clone(),
                unread: r.unread,
                starred: r.starred,
            })
            .collect(),
        cursor,
        picks: read
            .iter()
            .filter(|r| r.picked)
            .map(|r| r.subject.clone())
            .collect(),
        open,
    })
}

struct RowRead {
    key: String,
    subject: String,
    unread: bool,
    starred: bool,
    picked: bool,
    selected: bool,
}

/// The one row marked selected that isn't picked (the cursor, outside the a11y tree's active
/// descendant); None when no single row is.
fn selected_cursor(read: &[RowRead]) -> Option<String> {
    let mut hit = read.iter().filter(|r| r.selected && !r.picked);
    match (hit.next(), hit.next()) {
        (Some(one), None) => Some(one.key.clone()),
        _ => None,
    }
}

/// The listbox's active descendant from the accessibility tree.
fn active_descendant(tree: &Value) -> Option<&str> {
    fn find(v: &Value) -> Option<&Value> {
        if string(v, "role") == Some("list-box") && string(v, "key") == Some("message-list") {
            return Some(v);
        }
        v.get("children")?.as_array()?.iter().find_map(find)
    }
    find(tree.get("accessibility")?).and_then(|list| string(list, "activeDescendant"))
}

/// A row's spoken label ends with its state, after which of the account's addresses it came to
/// and, with several accounts in view, the account: who, subject, date, unread, starred, draft,
/// with attachments, to ..., in .... Only the trailing state words are read.
fn label_flags(label: &str) -> (bool, bool) {
    let mut parts: Vec<&str> = label.split(", ").collect();
    if parts.last().is_some_and(|p| p.starts_with("in ")) {
        parts.pop();
    }
    let (mut unread, mut starred) = (false, false);
    while let Some(last) = parts.last().copied() {
        match last {
            "unread" => unread = true,
            "starred" => starred = true,
            "draft" | "with attachments" => {}
            _ if last.starts_with("to ") => {}
            _ => break,
        }
        parts.pop();
    }
    (unread, starred)
}

fn string<'a>(v: &'a Value, name: &str) -> Option<&'a str> {
    v.get(name).and_then(Value::as_str)
}

pub fn keys_idle_rules() -> Vec<IdleRule<KeysIdle>> {
    vec![IdleRule::new(
        "keys.one-cursor",
        "exactly one cursor row, and it is one of the listed rows",
        |s: &KeysIdle| {
            // A crashed run has no tree; its step says so instead.
            if s.crashed {
                return Ok(());
            }
            match &s.cursor {
                Some(cursor) if s.rows.contains(cursor) => Ok(()),
                Some(cursor) => Err(format!("the cursor {cursor:?} isn't a listed row")),
                None => Err("the list shows no cursor row".to_owned()),
            }
        },
    )]
}

pub fn register(registry: SteppingRegistry) -> SteppingRegistry {
    registry.register_suite(
        SuiteRegistration::new(KeysModel, |_| KeysHost::new())
            .with_max_steps(14)
            .with_idle_rules(keys_idle_rules()),
    )
}
