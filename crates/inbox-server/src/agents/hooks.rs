//! Hooks: when new mail comes in, run something — a command, a POST to a loopback URL, or a prompt
//! to an OpenCode session (Ryan: "it could resume an OpenCode session if something comes in").
//! They're written in `<profile>/hooks.json` (by the person, or by an agent through set_hooks when
//! it may change the setup) and fire once per message, with a small log in
//! `<profile>/hooks-log.json`.
//!
//! What's new is the engine's arrivals feed (NewMail): unread mail that came into an inbox after its
//! account first caught up, never the person's own. A message is an arrival only on the Mac that
//! fetched it from its server, never on one that copied it from another Mac, so with several Macs a
//! hook fires on exactly one of them: the one that fetched the mail.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use inbox_api::{Answer, Arrival, Command, Key};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::task::JoinHandle;

use super::run::{OpenCodeTarget, Outcome, Target, check, run};
use super::{Agents, Tier, ask};
use super::tools::{CallError, Caller, iso, ok, refusal};
use crate::http::Served;

/// The hooks and their log, in a profile; each is written beside itself and renamed in.
const FILE: &str = "hooks.json";
const LOG: &str = "hooks-log.json";
/// The most hooks that can run, the ended firings the log keeps, and what one look may do.
const HOOKS: usize = 50;
const LOGGED: usize = 200;
const EACH_LOOP: usize = 10;
const AT_ONCE: usize = 4;
/// How often the feed and the file are looked at.
const EVERY: Duration = Duration::from_secs(3);
/// How long after a try that provably didn't arrive the next one waits, by try: 30 s, 2 min,
/// 10 min, 1 h, 6 h. A sixth gives up.
const RETRIES: [u64; 5] = [30, 120, 600, 3_600, 21_600];
/// A firing that waits for OpenCode tries again each minute, for a day, and then gives up.
const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * 60 * 1000;
/// What a firing says while it waits, and when it can go no further.
const WAITING: &str = "Waits for Settings › OpenCode: Connect.";
const UNCONNECTED: &str = "OpenCode wasn't connected.";
const UNSURE: &str = "Not sure it ran; it won't run again by itself.";
const OFF: &str = "Stopped: the hook is off.";
/// What a hooks.json that isn't one says.
const SHAPE: &str = r#"hooks.json is a list of hooks: {"hooks":[…]}."#;

/// One hook, as hooks.json writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Hook {
    name: String,
    /// Every part given must match; none matches every new message.
    #[serde(default)]
    when: When,
    run: Target,
    #[serde(default)]
    off: bool,
}

/// What a hook waits for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct When {
    /// An address, or "@domain" for any address there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    /// A label or folder: its name, case-insensitive, or its mailbox id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    /// The app's search words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    search: Option<String>,
    /// true: only mail the inbox puts under Important; false: only Other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    important: Option<bool>,
}

/// One firing: one hook, on one message, once. Its name and the message's id are what it is known
/// by, so a message that comes back in the feed never sets it off again.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Firing {
    hook: String,
    conversation: String,
    /// The conversation's account, as the payload's key has it.
    #[serde(default)]
    account: String,
    message: String,
    subject: String,
    from: String,
    /// The sender's address, when they gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    address: Option<String>,
    /// The message's first line, as the payload gives it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    preview: String,
    /// When it first fired, Unix ms.
    at_ms: i64,
    /// When the message arrived here, Unix ms: the payload's "arrived".
    #[serde(default)]
    arrived_ms: i64,
    state: State,
    #[serde(default)]
    tries: u32,
    /// When to try again, for a firing that is retrying or waiting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next_ms: Option<i64>,
    /// One line saying how it went.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    result: Option<String>,
}

/// Where a firing is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Running,
    Done,
    Retrying,
    Waiting,
    Failed,
    Unsure,
}

impl State {
    /// Whether a firing has reached its end: it ran, gave up, or may have run. One still to run
    /// (queued, retrying, running) hasn't.
    fn ended(self) -> bool {
        matches!(self, State::Done | State::Failed | State::Unsure)
    }
}

/// hooks-log.json: the feed's seq read up to, and what the hooks did.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Log {
    /// The feed's seq read up to; None until the first look, so mail from before it never fires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    after: Option<i64>,
    /// Every firing kept, oldest first.
    #[serde(default)]
    firings: Vec<Firing>,
}

impl Log {
    /// Keeps the newest LOGGED firings that have ended, and every one still to run: a queued firing
    /// isn't history yet, so it is never dropped for room.
    fn trim(&mut self) {
        let mut over = self.firings.iter().filter(|firing| firing.state.ended()).count().saturating_sub(LOGGED);
        if over == 0 {
            return;
        }
        self.firings.retain(|firing| {
            if over > 0 && firing.state.ended() {
                over -= 1;
                false
            } else {
                true
            }
        });
    }
}

/// A profile's hooks as read: the ones that can run, and why none can.
struct Loaded {
    hooks: Vec<Hook>,
    problem: Option<String>,
}

/// Starts watching for new mail (once, from agents::start).
pub(crate) fn start(served: Arc<Served>, agents: Arc<Agents>) {
    let profile = agents.profile.clone();
    tokio::spawn(async move {
        let mut session = Session::open(served, profile);
        loop {
            session.tick().await;
            tokio::time::sleep(EVERY).await;
        }
    });
}

/// The hooks and their recent firings, as Settings › Agents and list_hooks show them.
pub(crate) fn view(agents: &Agents) -> Value {
    let loaded = load(&agents.profile);
    let log = read_log(&agents.profile);
    let hooks = loaded
        .hooks
        .iter()
        .map(|hook| {
            let mut row = json!({ "name": hook.name, "when": hook.when, "run": hook.run });
            if hook.off {
                row["off"] = json!(true);
            }
            if let Some(firing) = log.firings.iter().rev().find(|firing| firing.hook == hook.name) {
                let mut last = json!({ "state": firing.state, "at": iso(firing.at_ms) });
                if let Some(result) = &firing.result {
                    last["result"] = json!(result);
                }
                row["last"] = last;
            }
            row
        })
        .collect::<Vec<_>>();
    let recent = log
        .firings
        .iter()
        .rev()
        .take(20)
        .map(|firing| {
            let mut row = json!({
                "hook": firing.hook,
                "subject": firing.subject,
                "from": firing.from,
                "state": firing.state,
                "at": iso(firing.at_ms),
            });
            if let Some(result) = &firing.result {
                row["result"] = json!(result);
            }
            if firing.tries > 1 {
                row["tries"] = json!(firing.tries);
            }
            row
        })
        .collect::<Vec<_>>();
    let mut out = json!({ "hooks": hooks, "recent": recent });
    if let Some(problem) = &loaded.problem {
        out["problem"] = json!(problem);
    }
    out
}

/// list_hooks and set_hooks.
pub(crate) fn definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "list_hooks",
            "title": "List hooks",
            "description": "The hooks that run when new mail comes in, and what each did lately.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        }),
        json!({
            "name": "set_hooks",
            "title": "Set hooks",
            "description": r#"Replaces every hook. Each one runs once for each new message that matches it. To be woken when mail comes in, give your own OpenCode session id as {"opencode": {"session": "ses_…"}}. A hook can run a command on this Mac, which is why it needs the person's permission."#,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "hooks": {
                        "type": "array",
                        "maxItems": 50,
                        "description": "Every hook, in place of the ones there are.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string", "minLength": 1, "maxLength": 80, "description": "What the hook is called; each has its own name." },
                                "when": {
                                    "type": "object",
                                    "description": "Every part given must match; none matches every new message.",
                                    "properties": {
                                        "from": { "type": "string", "description": r#"An address, or "@domain" for any address there."# },
                                        "label": { "type": "string", "description": "A label or folder's name, or its mailbox id." },
                                        "search": { "type": "string", "maxLength": 500, "description": "The app's search words, as search_mail takes them." },
                                        "important": { "type": "boolean", "description": "true: only mail in Important; false: only Other." }
                                    },
                                    "additionalProperties": false
                                },
                                "run": {
                                    "type": "object",
                                    "description": "What to run.",
                                    "oneOf": [
                                        { "type": "object", "properties": { "command": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "A program and its arguments; the first is its full path." } }, "required": ["command"], "additionalProperties": false },
                                        { "type": "object", "properties": { "url": { "type": "string", "description": "An http URL on this Mac (127.0.0.1 or [::1])." } }, "required": ["url"], "additionalProperties": false },
                                        { "type": "object", "properties": { "opencode": { "type": "object", "properties": { "session": { "type": "string", "description": r#"An OpenCode session id (ses_…), or "new"."# }, "prompt": { "type": "string", "maxLength": 4000, "description": "Words to the session before the message." } }, "required": ["session"], "additionalProperties": false } }, "required": ["opencode"], "additionalProperties": false }
                                    ]
                                },
                                "off": { "type": "boolean", "description": "Keep it, but stop it running." }
                            },
                            "required": ["name", "run"],
                            "additionalProperties": false
                        }
                    }
                },
                "required": ["hooks"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": true, "openWorldHint": true }
        }),
    ]
}

/// Runs one of this file's tools; None when `name` isn't one of them.
pub(crate) async fn call(_served: &Served, agents: &Agents, caller: &Caller, name: &str, arguments: &Value) -> Option<Result<Value, CallError>> {
    Some(match name {
        "list_hooks" => Ok(ok(view(agents))),
        "set_hooks" => set_hooks(agents, caller, arguments),
        _ => return None,
    })
}

/// set_hooks: every hook replaced, for a client the person allowed to change the setup. The hooks
/// are checked as hooks.json is read, so a file the person writes and one an agent sets are held to
/// the same rules.
fn set_hooks(agents: &Agents, caller: &Caller, arguments: &Value) -> Result<Value, CallError> {
    if !agents.clients.allows(&caller.client, Tier::Manage) {
        return Ok(refusal(format!("Changing the setup is off for {} on this Mac. The person can allow it in Crypt › Settings › Agents.", caller.name)));
    }
    if arguments.get("hooks").is_none() {
        return Err(CallError::Invalid("hooks is needed.".into()));
    }
    let hooks = parse(arguments).map_err(CallError::Invalid)?;
    let Ok(bytes) = serde_json::to_vec_pretty(&json!({ "hooks": hooks })) else {
        return Ok(refusal("The hooks couldn't be saved on this Mac."));
    };
    if write(&agents.profile.join(FILE), &bytes).is_err() {
        return Ok(refusal("The hooks couldn't be saved on this Mac."));
    }
    Ok(ok(view(agents)))
}

/// The profile's hook log, kept here and written there.
struct Logs {
    path: PathBuf,
    log: Mutex<Log>,
}

impl Logs {
    /// The profile's log, empty when there is none or it can't be read.
    fn open(profile: &Path) -> Logs {
        Logs { path: profile.join(LOG), log: Mutex::new(read_log(profile)) }
    }

    /// The log for one change; never held while waiting on anything.
    fn lock(&self) -> std::sync::MutexGuard<'_, Log> {
        self.log.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What a stop left: a firing still "running" is never tried again where that could act twice,
    /// and is tried again where its key lets the other end tell (OpenCode's ids, a URL's key).
    fn interrupted(&self, hooks: &[Hook], now: i64) {
        let mut log = self.lock();
        let mut changed = false;
        for firing in &mut log.firings {
            if firing.state != State::Running {
                continue;
            }
            changed = true;
            firing.next_ms = None;
            match hooks.iter().find(|hook| hook.name == firing.hook).map(|hook| &hook.run) {
                Some(Target::Opencode(_) | Target::Url(_)) => {
                    firing.state = State::Retrying;
                    firing.next_ms = Some(now);
                }
                _ => {
                    firing.state = State::Unsure;
                    firing.result = Some(UNSURE.to_owned());
                }
            }
        }
        if changed {
            log.trim();
            self.save(&log);
        }
    }

    /// Moves a firing on, and saves.
    fn set(&self, hook: &str, message: &str, state: State, result: Option<&str>, next_ms: Option<i64>) {
        let mut log = self.lock();
        let Some(firing) = log.firings.iter_mut().rev().find(|firing| firing.hook == hook && firing.message == message) else {
            return;
        };
        firing.state = state;
        firing.result = result.map(str::to_owned);
        firing.next_ms = next_ms;
        log.trim();
        self.save(&log);
    }

    /// Takes a firing on its next try: running now, one try more.
    fn tried(&self, hook: &str, message: &str) -> Option<Firing> {
        let mut log = self.lock();
        let firing = log.firings.iter_mut().rev().find(|firing| firing.hook == hook && firing.message == message)?;
        firing.state = State::Running;
        firing.tries = firing.tries.saturating_add(1);
        firing.next_ms = None;
        firing.result = None;
        let tried = firing.clone();
        self.save(&log);
        Some(tried)
    }

    /// What a run came to: done, failed for good, or due again on its schedule.
    fn finished(&self, hook: &str, message: &str, outcome: Outcome, now: i64) {
        let mut log = self.lock();
        let Some(firing) = log.firings.iter_mut().rev().find(|firing| firing.hook == hook && firing.message == message) else {
            return;
        };
        firing.next_ms = None;
        match outcome {
            Outcome::Done(line) => {
                firing.state = State::Done;
                firing.result = Some(line);
            }
            Outcome::Failed(line) => {
                firing.state = State::Failed;
                firing.result = Some(line);
            }
            Outcome::NotDelivered(line) => {
                if firing.tries as usize > RETRIES.len() {
                    firing.state = State::Failed;
                    firing.result = Some(format!("{line} Gave up after {} tries.", RETRIES.len() + 1));
                } else {
                    let wait = RETRIES[(firing.tries.saturating_sub(1) as usize).min(RETRIES.len() - 1)];
                    firing.state = State::Retrying;
                    firing.next_ms = Some(now.saturating_add(i64::try_from(wait.saturating_mul(1000)).unwrap_or(i64::MAX)));
                    firing.result = Some(line);
                }
            }
        }
        log.trim();
        self.save(&log);
    }

    /// Writes the log beside itself, flushed, and renames it in: a crash leaves the old one whole.
    fn save(&self, log: &Log) {
        let Ok(bytes) = serde_json::to_vec(log) else { return };
        // Best effort: what is in force here stands whether or not this could be written.
        let _ignored = write(&self.path, &bytes);
    }
}

/// Watching for new mail: hooks.json as last read, and the log.
struct Session {
    served: Arc<Served>,
    profile: PathBuf,
    logs: Arc<Logs>,
    /// hooks.json's modified time when it was last read; None when it isn't there.
    seen: Option<SystemTime>,
    hooks: Vec<Hook>,
    /// Why no hook can run, as hooks.json was last read.
    problem: Option<String>,
    /// The runs under way.
    running: Vec<JoinHandle<()>>,
}

impl Session {
    /// The profile's hooks and log as they are now, and what a stop left unfinished.
    fn open(served: Arc<Served>, profile: PathBuf) -> Session {
        let seen = modified(&profile);
        let loaded = load(&profile);
        let logs = Arc::new(Logs::open(&profile));
        logs.interrupted(&loaded.hooks, now());
        Session { served, profile, logs, seen, hooks: loaded.hooks, problem: loaded.problem, running: Vec::new() }
    }

    /// One look: the file if it changed, what arrived, and what is due to try again.
    async fn tick(&mut self) {
        self.running.retain(|handle| !handle.is_finished());
        self.reread();
        if self.logs.lock().after.is_none() {
            self.begin().await;
        } else {
            self.arrivals().await;
            self.due().await;
        }
    }

    /// Reads hooks.json when its modified time changed.
    fn reread(&mut self) {
        let modified = modified(&self.profile);
        if modified == self.seen {
            return;
        }
        self.seen = modified;
        let loaded = load(&self.profile);
        self.hooks = loaded.hooks;
        self.problem = loaded.problem;
    }

    /// The first look ever: what came before it doesn't fire, only what comes after.
    async fn begin(&mut self) {
        let last = match ask(&self.served, Command::NewMail { after: 0, limit: 1, for_notification: false }).await {
            Ok(Answer::Arrivals(page)) => page.last,
            Ok(_) | Err(_) => return,
        };
        let mut log = self.logs.lock();
        log.after = Some(last);
        self.logs.save(&log);
    }

    /// What arrived next: a firing for each hook it sets off, and the feed's place moved past it.
    async fn arrivals(&mut self) {
        let Some(after) = self.logs.lock().after else { return };
        let page = match ask(&self.served, Command::NewMail { after, limit: 100, for_notification: false }).await {
            Ok(Answer::Arrivals(page)) => page,
            Ok(_) | Err(_) => return,
        };
        if page.items.is_empty() {
            // A store rebuilt numbers its arrivals from the start: its last is the place now, or
            // nothing new would ever come.
            if page.last < after {
                let mut log = self.logs.lock();
                log.after = Some(page.last);
                self.logs.save(&log);
            }
            return;
        }
        let now = now();
        let mut seen = Seen::default();
        let mut moved = after;
        let mut fresh = Vec::new();
        for arrival in &page.items {
            // A fault leaves this arrival for the next look, and the place before it.
            let Some(hooks) = self.matched(arrival, &mut seen).await else { break };
            moved = arrival.seq;
            fresh.extend(hooks.iter().map(|hook| firing(hook, arrival, now)));
        }
        let mut log = self.logs.lock();
        log.after = Some(moved);
        for firing in fresh {
            if log.firings.iter().any(|had| had.hook == firing.hook && had.message == firing.message) {
                continue;
            }
            log.firings.push(firing);
        }
        log.trim();
        self.logs.save(&log);
    }

    /// The hooks one arrival sets off, or None when the engine couldn't answer.
    async fn matched(&self, arrival: &Arrival, seen: &mut Seen) -> Option<Vec<Hook>> {
        let mut matched = Vec::new();
        for hook in self.hooks.iter().filter(|hook| !hook.off) {
            if self.matches(hook, arrival, seen).await? {
                matched.push(hook.clone());
            }
        }
        Some(matched)
    }

    /// Whether every part of a hook's when matches this arrival.
    async fn matches(&self, hook: &Hook, arrival: &Arrival, seen: &mut Seen) -> Option<bool> {
        if let Some(from) = hook.when.from.as_deref()
            && !from_matches(from, arrival)
        {
            return Some(false);
        }
        if let Some(label) = hook.when.label.as_deref() {
            let mailboxes = mailboxes(&self.served, seen, &arrival.key, &arrival.message).await?;
            boxes(&self.served, seen).await?;
            let names = seen.boxes.as_ref()?;
            if !labelled(label, &mailboxes, names) {
                return Some(false);
            }
        }
        if let Some(text) = hook.when.search.as_deref()
            && !found(&self.served, seen, hook, text, &arrival.key.id).await?
        {
            return Some(false);
        }
        if let Some(wanted) = hook.when.important
            && important(&self.served, seen, &arrival.key).await? != wanted
        {
            return Some(false);
        }
        Some(true)
    }

    /// The firings whose time has come: at most ten a look, and no more than four running at once.
    async fn due(&mut self) {
        // No valid hooks means nothing runs, retries included: the file has to be put right first.
        if self.problem.is_some() {
            return;
        }
        let mut room = EACH_LOOP.min(AT_ONCE.saturating_sub(self.running.len()));
        if room == 0 {
            return;
        }
        let at = now();
        let due = {
            let log = self.logs.lock();
            let mut due = log
                .firings
                .iter()
                .filter(|firing| matches!(firing.state, State::Retrying | State::Waiting))
                .filter_map(|firing| Some((firing.next_ms.filter(|next_ms| *next_ms <= at)?, firing.at_ms, firing.hook.clone(), firing.message.clone())))
                .collect::<Vec<_>>();
            due.sort();
            due
        };
        for (_, at_ms, hook, message) in due {
            if room == 0 {
                break;
            }
            // The hook is gone or off: what it was due to run doesn't run.
            let Some(config) = self.hooks.iter().find(|config| config.name == hook && !config.off).cloned() else {
                self.logs.set(&hook, &message, State::Failed, Some(OFF), None);
                continue;
            };
            if matches!(config.run, Target::Opencode(_)) && !self.connected().await {
                if at.saturating_sub(at_ms) >= DAY {
                    self.logs.set(&hook, &message, State::Failed, Some(UNCONNECTED), None);
                } else {
                    self.logs.set(&hook, &message, State::Waiting, Some(WAITING), Some(at.saturating_add(MINUTE)));
                }
                continue;
            }
            let Some(firing) = self.logs.tried(&hook, &message) else { continue };
            let text = told(&config, &firing);
            let payload = payload(&firing);
            let key = format!("{}|{}", firing.hook, firing.message);
            let logs = self.logs.clone();
            self.running.push(tokio::spawn(async move {
                let outcome = run(&config.run, &payload, &text, &key).await;
                logs.finished(&firing.hook, &firing.message, outcome, now());
            }));
            room -= 1;
        }
    }

    /// Whether the person pressed Connect in Settings › OpenCode; OpenCode is used only then.
    async fn connected(&self) -> bool {
        matches!(ask(&self.served, Command::OpenCodeStatus).await, Ok(Answer::OpenCode(status)) if status.on)
    }
}

/// What the loop has already asked the engine, so a page of mail costs no more than it must.
#[derive(Default)]
struct Seen {
    /// Each mailbox's name by its id, from Directory once a loop.
    boxes: Option<HashMap<String, String>>,
    /// The conversation whose messages' mailboxes are below, from ReaderTail once a loop.
    tail: Option<Key>,
    /// Each of its messages' id and mailboxes.
    messages: Vec<(String, Vec<String>)>,
    /// Each search hook's hits, once a hook a loop.
    searches: HashMap<String, HashSet<String>>,
    /// What the inbox bundles each conversation as ("People" is Important).
    bundles: HashMap<String, String>,
}

/// Reads a profile's hooks: the ones that can run, and why none can.
fn load(profile: &Path) -> Loaded {
    let bytes = match std::fs::read(profile.join(FILE)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Loaded { hooks: Vec::new(), problem: None },
        Err(_) => return Loaded { hooks: Vec::new(), problem: Some("hooks.json couldn't be read.".to_owned()) },
    };
    let hooks = match serde_json::from_slice::<Value>(&bytes) {
        Ok(value) => parse(&value),
        Err(error) => Err(format!("hooks.json isn't valid: {error}.")),
    };
    match hooks {
        Ok(hooks) => Loaded { hooks, problem: None },
        Err(problem) => Loaded { hooks: Vec::new(), problem: Some(problem) },
    }
}

/// The hooks a hooks.json value names, or one sentence saying what and where. Each hook is read by
/// itself, so a problem names the one that has it, and every rule the loop relies on is checked here
/// too: a name it can show, a run that can work, no two hooks with one name.
fn parse(value: &Value) -> Result<Vec<Hook>, String> {
    let Some(file) = value.as_object() else { return Err(SHAPE.to_owned()) };
    if let Some(key) = file.keys().find(|key| key.as_str() != "hooks") {
        return Err(format!(r#"hooks.json has no "{key}"; it takes "hooks"."#));
    }
    let Some(items) = file.get("hooks").and_then(Value::as_array) else { return Err(SHAPE.to_owned()) };
    let mut hooks: Vec<Hook> = Vec::new();
    for (index, value) in items.iter().enumerate() {
        let place = place(index, value);
        if index >= HOOKS {
            return Err(format!("{place}: Only {HOOKS} hooks can run."));
        }
        let hook = serde_json::from_value::<Hook>(value.clone()).map_err(|error| format!("{place}: {error}."))?;
        if hook.name.trim().is_empty() || hook.name.chars().count() > 80 {
            return Err(format!("{place}: A hook's name must be 1 to 80 characters."));
        }
        if hooks.iter().any(|had| had.name == hook.name) {
            return Err(format!("{place}: A hook's name must be different from every other hook's."));
        }
        for (given, wanted) in [("from", &hook.when.from), ("label", &hook.when.label), ("search", &hook.when.search)] {
            if wanted.as_ref().is_some_and(|wanted| wanted.trim().is_empty()) {
                return Err(format!(r#"{place}: "{given}" can't be empty."#));
            }
        }
        if let Err(why) = check(&hook.run) {
            return Err(format!("{place}: {why}"));
        }
        hooks.push(hook);
    }
    Ok(hooks)
}

/// Where a problem is, as the person sees the hook: "Hook 2 ("Invoices")", or "Hook 2" when it
/// gives no name to show.
fn place(index: usize, value: &Value) -> String {
    match value.get("name").and_then(Value::as_str).map(str::trim) {
        Some(name) if !name.is_empty() => format!("Hook {} ({name:?})", index + 1),
        _ => format!("Hook {}", index + 1),
    }
}

/// The profile's log as it is on disk, empty when there is none or it can't be read.
fn read_log(profile: &Path) -> Log {
    std::fs::read(profile.join(LOG)).ok().and_then(|bytes| serde_json::from_slice::<Log>(&bytes).ok()).unwrap_or_default()
}

/// Writes a file beside itself, flushed, and renames it in: a crash leaves the old one whole.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write as _;
    let tmp = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(&tmp).and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))?;
    inbox_platform::atomic_replace(&tmp, path)
}

/// When hooks.json last changed; None when it isn't there.
fn modified(profile: &Path) -> Option<SystemTime> {
    std::fs::metadata(profile.join(FILE)).and_then(|metadata| metadata.modified()).ok()
}

/// Unix milliseconds, 0 for a clock set before 1970.
fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// A firing a hook is due for one arrival, saved due now: a look that ends before it runs leaves it
/// for the next one, and its name and message keep it from being added again.
fn firing(hook: &Hook, arrival: &Arrival, now: i64) -> Firing {
    Firing {
        hook: hook.name.clone(),
        conversation: arrival.key.id.clone(),
        account: arrival.key.account.clone(),
        message: arrival.message.clone(),
        subject: arrival.subject.clone(),
        from: arrival.from.clone(),
        address: arrival.address.clone(),
        preview: arrival.preview.clone(),
        at_ms: now,
        arrived_ms: arrival.arrived_ms,
        state: State::Retrying,
        tries: 0,
        next_ms: Some(now),
        result: None,
    }
}

/// The JSON a command reads on stdin and a URL gets as its body, the same on every try.
fn payload(firing: &Firing) -> Value {
    json!({
        "hook": firing.hook,
        "message": {
            "conversation": firing.conversation,
            "account": firing.account,
            "message": firing.message,
            "from": firing.from,
            "address": firing.address,
            "subject": firing.subject,
            "preview": firing.preview,
            "arrived": iso(firing.arrived_ms),
        },
    })
}

/// What an OpenCode session is told: the hook's words for it, then the message.
fn told(hook: &Hook, firing: &Firing) -> String {
    let from = match &firing.address {
        Some(address) => format!("{} <{address}>", firing.from),
        None => firing.from.clone(),
    };
    let mail = format!(
        "New mail in Crypt from {from}: \"{}\"\n{}\n\nConversation {}. Read it with Crypt's read_conversation tool.",
        firing.subject, firing.preview, firing.conversation
    );
    match &hook.run {
        Target::Opencode(OpenCodeTarget { prompt: Some(prompt), .. }) if !prompt.trim().is_empty() => format!("{prompt}\n\n{mail}"),
        _ => mail,
    }
}

/// Whether a hook's "from" covers an arrival: the same address, or any address at the domain it
/// names with "@", both case-insensitive.
fn from_matches(wanted: &str, arrival: &Arrival) -> bool {
    let Some(address) = arrival.address.as_deref() else { return false };
    let wanted = wanted.trim().to_lowercase();
    let address = address.trim().to_lowercase();
    match wanted.strip_prefix('@') {
        Some(domain) => address.rsplit_once('@').is_some_and(|(_, there)| there == domain),
        None => address == wanted,
    }
}

/// Whether a message with these mailboxes is in the label or folder a hook names: its id, or its
/// name, case-insensitive.
fn labelled(wanted: &str, mailboxes: &[String], names: &HashMap<String, String>) -> bool {
    let wanted = wanted.trim();
    let lower = wanted.to_lowercase();
    mailboxes.iter().any(|id| id == wanted || names.get(id).is_some_and(|name| name.to_lowercase() == lower))
}

/// Every mailbox's name by its id, from Directory once a loop.
async fn boxes(served: &Served, seen: &mut Seen) -> Option<()> {
    if seen.boxes.is_some() {
        return Some(());
    }
    let page = match ask(served, Command::Directory).await {
        Ok(Answer::Directory(page)) => page,
        Ok(_) | Err(_) => return None,
    };
    seen.boxes = Some(page.boxes.iter().map(|b| (b.id.clone(), b.name.clone())).collect());
    Some(())
}

/// One message's mailboxes, from its conversation's tail, asked once a loop.
async fn mailboxes(served: &Served, seen: &mut Seen, key: &Key, message: &str) -> Option<Vec<String>> {
    if seen.tail.as_ref() != Some(key) {
        let page = match ask(served, Command::ReaderTail { key: key.clone() }).await {
            Ok(Answer::Reader(page)) => page,
            Ok(_) | Err(_) => return None,
        };
        seen.tail = Some(key.clone());
        seen.messages = page.messages.iter().map(|m| (m.header.id.clone(), m.header.mailboxes.clone())).collect();
    }
    Some(seen.messages.iter().find(|(id, _)| id == message).map(|(_, mailboxes)| mailboxes.clone()).unwrap_or_default())
}

/// Whether a hook's search finds a conversation, asked once a hook a loop: every page of it, as
/// the app's own search pages it, so a hit past the first page still counts.
async fn found(served: &Served, seen: &mut Seen, hook: &Hook, text: &str, conversation: &str) -> Option<bool> {
    if let Some(hits) = seen.searches.get(&hook.name) {
        return Some(hits.contains(conversation));
    }
    let mut hits = HashSet::new();
    let mut after = None;
    loop {
        let page = match ask(served, Command::SearchMail { text: text.to_owned(), scope: "@everywhere".into(), limit: 50, after: after.take() }).await {
            Ok(Answer::SearchPage(page)) => page,
            Ok(_) | Err(_) => return None,
        };
        hits.extend(page.hits.iter().map(|hit| hit.row.key.id.clone()));
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    let found = hits.contains(conversation);
    seen.searches.insert(hook.name.clone(), hits);
    Some(found)
}

/// Whether the inbox puts a conversation under Important ("People"), asked once a loop.
async fn important(served: &Served, seen: &mut Seen, key: &Key) -> Option<bool> {
    if let Some(category) = seen.bundles.get(&key.id) {
        return Some(category == "People");
    }
    let summaries = match ask(served, Command::Summaries { scope: "@inboxes".into(), keys: vec![key.clone()] }).await {
        Ok(Answer::Summaries(summaries)) => summaries,
        Ok(_) | Err(_) => return None,
    };
    let category = summaries.first().map(|summary| summary.facts.category.clone()).unwrap_or_default();
    seen.bundles.insert(key.id.clone(), category.clone());
    Some(category == "People")
}
