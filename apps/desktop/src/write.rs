//! Draft with OpenCode (⌘J): a message written in the person's own voice by the OpenCode server
//! Settings › OpenCode connected, put in the open draft as if they had typed it. In a reply with
//! nothing written yet ⌘J writes it at once; with words there (or in a new message) it opens one
//! line in the composer's foot to ask for a change ("shorter", "say no politely"), and Return
//! there rewrites the words in place. Each version is one step of the message's own undo, so ⌘Z
//! goes back through them. Nothing here sends or saves: the draft saves as typing does.

use inbox_api::{Answer, Command, Fault, WriteProblem, Written};
use rune::TextEdit;

use crate::compose::{Composer, Field, Mode};

/// The change line's field (keyed "compose-…": the composer's, for the app's key dispatch).
pub const FIELD_KEY: &str = "compose-write-field";
/// The change line.
pub const ROW_KEY: &str = "compose-write";

/// What the person did: ⌘J, Return on the change line (or ⌘J there), Escape there, ⌘Z or ⇧⌘Z
/// there with nothing typed (true: on), Try again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Start,
    Change,
    Close,
    Step(bool),
    Again,
}

/// What ⌘J and the change line know of the open draft.
#[derive(Default)]
pub struct Writer {
    /// The draft the change line is for: it shows only while that draft is open.
    pub draft: Option<String>,
    /// The change line is showing.
    pub open: bool,
    /// The change asked for, as typed.
    pub field: TextEdit,
    /// A request on its way.
    pub asking: Option<Asking>,
    /// Why the last request wrote nothing, and when the model's limit ends (Limit).
    pub problem: Option<(WriteProblem, Option<i64>)>,
    /// The last request, for Try again.
    last: Option<Request>,
}

/// One request's words, kept for Try again (a Command is sent once).
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    account: String,
    conversation: Option<String>,
    message: Option<String>,
    to: Vec<String>,
    draft: String,
    instruction: Option<String>,
    signature: String,
}

impl Request {
    pub fn command(&self) -> Command {
        let r = self.clone();
        Command::WriteDraft { account: r.account, conversation: r.conversation, message: r.message, to: r.to, draft: r.draft, instruction: r.instruction, signature: r.signature }
    }
}

/// A request on its way: its answer is put in only if the person's words are still as they were.
pub struct Asking {
    pub id: u64,
    pub draft: String,
    /// The person's words when it was asked (an engine filling in the signature isn't a change).
    pub words: String,
    /// The change that was sent, if any: only its words go from the change line when it lands.
    pub instruction: Option<String>,
}

/// What ⌘J does now.
pub enum Start {
    /// Ask for this, now.
    Ask(Request),
    /// Give the keys to the change line.
    Field,
    /// Nothing (no draft, or a request already on its way).
    Nothing,
}

impl Writer {
    /// The change line shows for this draft.
    pub fn shows(&self, draft: Option<&str>) -> bool {
        self.open && draft.is_some() && self.draft.as_deref() == draft
    }
    /// A request is on its way for this draft.
    pub fn writing(&self, draft: Option<&str>) -> bool {
        self.asking.as_ref().is_some_and(|a| Some(a.draft.as_str()) == draft)
    }
}

/// The person's words in the message: what comes before an untouched signature.
fn words(c: &Composer) -> String {
    c.body.text[..c.words_end()].to_owned()
}

/// The request for the open draft: its conversation and the message it answers, who it goes
/// to, the words so far when they're to be rewritten, and the change asked for.
fn request(c: &Composer, draft: String, instruction: Option<String>) -> Option<Request> {
    let d = c.draft.as_ref()?;
    let mut to: Vec<String> = Vec::new();
    for f in [Field::To, Field::Cc] {
        for t in c.tokens(f) {
            let a = crate::compose::address_of(t).trim().to_lowercase();
            if !a.is_empty() && !to.contains(&a) {
                to.push(a);
            }
        }
    }
    // The signature Inbox put there, while it's still as it was put.
    let signature = if !d.fields.signature.is_empty() && c.body.text.ends_with(d.fields.signature.as_str()) { d.fields.signature.clone() } else { String::new() };
    Some(Request {
        account: d.account.clone(),
        conversation: d.thread.as_ref().map(|(_, c)| c.clone()),
        message: d.parent.clone(),
        to,
        draft,
        instruction,
        signature,
    })
}

/// The change line belongs to the open draft from now on (a new one starts empty).
fn adopt(c: &mut Composer) -> Option<String> {
    let id = c.draft.as_ref()?.id.clone();
    if c.writer.draft.as_deref() != Some(id.as_str()) {
        c.writer = Writer { draft: Some(id.clone()), ..Writer::default() };
    }
    Some(id)
}

/// ⌘J: write the reply now when nothing is written yet, else open the change line.
pub fn start(c: &mut Composer) -> Start {
    let Some(id) = adopt(c) else { return Start::Nothing };
    c.writer.open = true;
    c.revision += 1;
    if c.writer.writing(Some(&id)) {
        return Start::Nothing;
    }
    let reply = c.draft.as_ref().is_some_and(|d| d.thread.is_some() && matches!(d.mode, Mode::Reply | Mode::ReplyAll));
    if reply && words(c).trim().is_empty() {
        return request(c, String::new(), None).map_or(Start::Nothing, Start::Ask);
    }
    Start::Field
}

/// Return (or ⌘J) on the change line: the words rewritten as it asks, or, with nothing written
/// yet, written as it says. None when there's nothing to ask (an empty line on an empty new
/// message) or a request is on its way.
pub fn change(c: &mut Composer) -> Option<Request> {
    let id = adopt(c)?;
    if c.writer.writing(Some(&id)) {
        return None;
    }
    let instruction = Some(c.writer.field.text.trim().to_owned()).filter(|t| !t.is_empty());
    let words = words(c);
    let thread = c.draft.as_ref().is_some_and(|d| d.thread.is_some());
    if instruction.is_none() && words.trim().is_empty() && !thread {
        return None;
    }
    request(c, if words.trim().is_empty() { String::new() } else { words }, instruction)
}

/// Try again: the last request, as it was.
pub fn again(c: &mut Composer) -> Option<Request> {
    let id = adopt(c)?;
    if c.writer.writing(Some(&id)) {
        return None;
    }
    c.writer.last.clone()
}

/// `request` went as engine request `id` (None: it couldn't be sent).
pub fn asked(c: &mut Composer, request: Request, id: Option<u64>) {
    let Some(draft) = c.draft.as_ref().map(|d| d.id.clone()) else { return };
    let instruction = request.instruction.clone();
    c.writer.problem = None;
    c.writer.last = Some(request);
    match id {
        Some(id) => c.writer.asking = Some(Asking { id, draft, words: words(c), instruction }),
        None => c.writer.problem = Some((WriteProblem::Away, None)),
    }
    c.revision += 1;
}

/// The engine's answer to request `id`. Returns whether the message's words changed (the app
/// saves the draft then, as after typing).
pub fn answer(c: &mut Composer, id: u64, result: Result<Answer, Fault>) -> bool {
    let Some(asking) = c.writer.asking.take_if(|a| a.id == id) else { return false };
    c.revision += 1;
    let written = match result {
        Ok(Answer::Written(w)) => w,
        _ => Written { text: String::new(), problem: Some(WriteProblem::Away), resumes_at_ms: None },
    };
    if let Some(p) = written.problem {
        c.writer.problem = Some((p, written.resumes_at_ms));
        return false;
    }
    let text = written.text.trim_end();
    // Gone, or written in since: the person's words stay as they are.
    if text.is_empty() || c.draft.as_ref().map(|d| d.id.as_str()) != Some(asking.draft.as_str()) || words(c) != asking.words {
        if text.is_empty() {
            c.writer.problem = Some((WriteProblem::Empty, None));
        }
        return false;
    }
    let end = c.words_end();
    // One step of the message's undo: ⌘Z there brings back the words before it.
    c.body.undo_group(|e| {
        e.set_selection(0, end);
        e.insert(text);
    });
    c.body.set_caret(text.len());
    // Only the change that was asked for goes: words typed on the line since it was sent stay.
    if asking.instruction.as_deref() == Some(c.writer.field.text.as_str()) {
        c.writer.field.replace_text("");
    }
    c.writer.problem = None;
    c.edited(Field::Body);
    true
}

/// The message was typed in: a request on its way is let go (its answer would replace what
/// they're writing), and what went wrong before is no longer the news.
pub fn typed(c: &mut Composer) {
    let Some(id) = c.draft.as_ref().map(|d| d.id.clone()) else { return };
    let now = words(c);
    if c.writer.asking.as_ref().is_some_and(|a| a.draft == id && a.words != now) {
        c.writer.asking = None;
        c.revision += 1;
    }
    if c.writer.problem.is_some() && c.writer.draft.as_deref() == Some(id.as_str()) {
        c.writer.problem = None;
        c.revision += 1;
    }
}

/// ⌘Z or ⇧⌘Z on the empty change line: the message steps back or on through its versions.
/// Returns whether it changed.
pub fn step(c: &mut Composer, redo: bool) -> bool {
    let before = c.body.text.clone();
    if redo {
        c.body.redo();
    } else {
        c.body.undo();
    }
    if c.body.text == before {
        return false;
    }
    c.edited(Field::Body);
    c.revision += 1;
    true
}

/// A draft begun here took the engine's id: the change line and a request on its way follow it.
pub fn renamed(c: &mut Composer, from: &str, to: &str) {
    if c.writer.draft.as_deref() == Some(from) {
        c.writer.draft = Some(to.to_owned());
    }
    if let Some(a) = c.writer.asking.as_mut().filter(|a| a.draft == from) {
        a.draft = to.to_owned();
    }
}

/// Escape on the change line: it goes (a request on its way still lands).
pub fn close(c: &mut Composer) {
    c.writer.open = false;
    c.writer.problem = None;
    c.revision += 1;
}

/// Settings › OpenCode connected: "OpenCode isn't connected." is no longer so, and goes.
pub fn connected(c: &mut Composer) {
    if matches!(c.writer.problem, Some((WriteProblem::Off, _))) {
        c.writer.problem = None;
        c.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connecting_clears_only_not_connected() {
        let mut c = Composer::new(None);
        c.writer.problem = Some((WriteProblem::Off, None));
        let was = c.revision;
        connected(&mut c);
        assert_eq!(c.writer.problem, None);
        assert!(c.revision > was, "the change line redraws without the line");
        c.writer.problem = Some((WriteProblem::Limit, Some(1)));
        connected(&mut c);
        assert_eq!(c.writer.problem, Some((WriteProblem::Limit, Some(1))), "a limit still stands once connected");
    }
}
