//! The tools that change mail: actions on conversations and their undo, drafts, and sending (only
//! for a client the person allowed). Each goes through the engine's own command, as the app's do.

use std::collections::HashMap;

use inbox_api::{Answer, Command, ComposeMode, Draft, DraftFields, DraftServer, Fault, MailAction, Outgoing};
use serde_json::{Map, Value, json};

use super::{Agents, Tier, ask};
use super::tools::{CallError, Caller, fault_words, iso, locate, ok, refusal, revision};
use crate::http::Served;

/// The changing tools' definitions, in order.
pub(crate) fn definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "update_conversations",
            "title": "Change conversations",
            "description": "Changes conversations: mark them done, put them back in the inbox, mark them read or unread, star or unstar them, trash them, mark them as spam or not, add or remove a label, or move them. Each change in done has an operation that undo takes back; unchanged ones were already so.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "conversations": {
                        "type": "array",
                        "items": {"type": "string", "minLength": 1},
                        "minItems": 1,
                        "maxItems": 100,
                        "description": "Conversation ids from list_conversations or search_mail; 1 to 100."
                    },
                    "action": {
                        "type": "string",
                        "enum": ["done", "inbox", "read", "unread", "star", "unstar", "trash", "spam", "not_spam", "untrash", "add_label", "remove_label", "move"],
                        "description": "What to do with every one of them."
                    },
                    "label": {
                        "type": "string",
                        "minLength": 1,
                        "description": "A mailbox id from list_mailboxes; used by add_label, remove_label and move."
                    }
                },
                "required": ["conversations", "action"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
        }),
        json!({
            "name": "undo",
            "title": "Undo a change",
            "description": "Takes back one change, by the operation number that update_conversations answered.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "operation": {"type": "integer", "description": "The operation to take back."}
                },
                "required": ["operation"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "openWorldHint": false}
        }),
        json!({
            "name": "write_draft",
            "title": "Write a draft",
            "description": "Writes a draft: a new message, or a reply, reply all or forward to one message. It appears in Drafts in Crypt, where the person can read and send it; send_draft sends it when the person allowed sending for this agent.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "to": {"type": "array", "items": {"type": "string"}, "maxItems": 100, "description": "The To addresses."},
                    "cc": {"type": "array", "items": {"type": "string"}, "maxItems": 100, "description": "The Cc addresses."},
                    "bcc": {"type": "array", "items": {"type": "string"}, "maxItems": 100, "description": "The Bcc addresses."},
                    "subject": {"type": "string", "maxLength": 2048, "description": "The subject line."},
                    "body": {"type": "string", "maxLength": 200000, "description": "The words of the message, as plain text. A reply's quoted original is added by Crypt."},
                    "reply_to": {"type": "string", "minLength": 1, "description": "A message id from read_conversation to reply to, reply all to or forward."},
                    "mode": {"type": "string", "enum": ["reply", "reply_all", "forward"], "description": "Only with reply_to; reply by default."},
                    "account": {"type": "string", "minLength": 1, "description": "The account to write in; by default the reply's own account, else an account that can send."},
                    "from": {"type": "string", "minLength": 1, "description": "An address of that account to write from."},
                    "draft": {"type": "string", "minLength": 1, "description": "An existing draft id, with revision, to change instead of writing a new one."},
                    "revision": {"type": "integer", "minimum": 1, "description": "The draft's revision, with draft."}
                },
                "required": ["body"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "openWorldHint": false}
        }),
        json!({
            "name": "send_draft",
            "title": "Send a draft",
            "description": "Sends a draft. The message is held for about ten seconds before it goes, during which undo_send takes it back; it only works when the person allowed sending for this agent.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "draft": {"type": "string", "minLength": 1, "description": "The draft's id."},
                    "revision": {"type": "integer", "minimum": 1, "description": "The draft's revision."}
                },
                "required": ["draft", "revision"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": true, "idempotentHint": false, "openWorldHint": true}
        }),
        json!({
            "name": "undo_send",
            "title": "Take back a send",
            "description": "Takes back a send during its hold, and the message becomes a draft again; only during the hold.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "operation": {"type": "integer", "description": "The operation send_draft answered."}
                },
                "required": ["operation"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "openWorldHint": false}
        }),
    ]
}

/// Runs one of the changing tools; None when `name` isn't one of them.
pub(crate) async fn call(served: &Served, agents: &Agents, caller: &Caller, name: &str, arguments: &Value) -> Option<Result<Value, CallError>> {
    Some(match name {
        "update_conversations" => update_conversations(served, arguments).await,
        "undo" => undo(served, arguments).await,
        "write_draft" => write_draft(served, arguments).await,
        "send_draft" => send_draft(served, agents, caller, arguments).await,
        "undo_send" => undo_send(served, arguments).await,
        _ => return None,
    })
}

/// Changes every conversation one way, and answers each change's operation for undo.
async fn update_conversations(served: &Served, arguments: &Value) -> Result<Value, CallError> {
    let args = object(arguments)?;
    let conversations = match args.get("conversations") {
        Some(Value::Array(items)) if (1..=100).contains(&items.len()) => items.iter().map(|v| v.as_str().map(str::to_owned).ok_or_else(|| CallError::Invalid("conversations must be an array of 1 to 100 conversation ids.".into()))).collect::<Result<Vec<_>, _>>()?,
        _ => return Err(CallError::Invalid("conversations must be an array of 1 to 100 conversation ids.".into())),
    };
    let name = text(args, "action")?.ok_or_else(|| CallError::Invalid("action is needed.".into()))?;
    let label = text(args, "label")?;
    // What every conversation gets; None for "inbox", which is each account's own inbox.
    let same = match name {
        "done" => Some(MailAction::Archive),
        "inbox" | "untrash" => None,
        "read" => Some(MailAction::Read(true)),
        "unread" => Some(MailAction::Read(false)),
        "star" => Some(MailAction::Star(true)),
        "unstar" => Some(MailAction::Star(false)),
        "trash" => Some(MailAction::Trash),
        "spam" => Some(MailAction::Spam(true)),
        "not_spam" => Some(MailAction::Spam(false)),
        "add_label" | "remove_label" | "move" => {
            let label = label.ok_or_else(|| CallError::Invalid(format!("label is needed for {name}.")))?;
            Some(match name {
                "add_label" => MailAction::Label { collection: label.to_owned(), apply: true },
                "remove_label" => MailAction::Label { collection: label.to_owned(), apply: false },
                _ => MailAction::Move { collection: label.to_owned() },
            })
        }
        _ => return Err(CallError::Invalid("action must be done, inbox, read, unread, star, unstar, trash, spam, not_spam, untrash, add_label, remove_label or move.".into())),
    };
    // Back to the inbox is a move to each account's own inbox (the app's shift-E); the engine
    // names no box for it, so the directory says where it is.
    let inboxes: HashMap<String, String> = if same.is_none() {
        let page = match ask(served, Command::Directory).await {
            Ok(Answer::Directory(page)) => page,
            Ok(_) => return Ok(refusal(fault_words(&Fault::Invalid))),
            Err(fault) => return Ok(refusal(fault_words(&fault))),
        };
        page.boxes.into_iter().filter(|b| b.role == "inbox").map(|b| (b.account, b.id)).collect()
    } else {
        HashMap::new()
    };
    // The list the action is taken from: where those conversations were shown.
    let scope = match name {
        "done" => "@inboxes",
        "not_spam" => "@junk",
        "untrash" => "@trash",
        _ => "@live",
    };
    let mut rev = match revision(served).await {
        Ok(revision) => revision,
        Err(v) => return Ok(v),
    };
    let mut done = Vec::new();
    let mut unchanged = Vec::new();
    let mut failed = Vec::new();
    for id in &conversations {
        let key = match locate(served, id).await {
            Ok(key) => key,
            Err(v) => {
                failed.push(json!({"id": id, "why": refused(&v)}));
                continue;
            }
        };
        let Some(action) = same.clone().or_else(|| inboxes.get(&key.account).map(|inbox| MailAction::Move { collection: inbox.clone() })) else {
            failed.push(json!({"id": id, "why": "Its account has no inbox."}));
            continue;
        };
        let mut result = ask(served, Command::SubmitMail { key: key.clone(), scope: scope.to_owned(), revision: rev, action: action.clone() }).await;
        if matches!(result, Err(Fault::Stale)) {
            // The mail changed since the revision was read: read it again, and this one again.
            match revision(served).await {
                Ok(revision) => rev = revision,
                // What's done stays listed, so it can be undone.
                Err(v) => {
                    failed.push(json!({"id": id, "why": refused(&v)}));
                    continue;
                }
            }
            result = ask(served, Command::SubmitMail { key, scope: scope.to_owned(), revision: rev, action }).await;
        }
        match result {
            Ok(Answer::Action(operation)) => done.push(json!({"id": id, "operation": operation})),
            // Already as asked: nothing changed, and so nothing to undo.
            Ok(_) => unchanged.push(json!(id)),
            Err(fault) => failed.push(json!({"id": id, "why": fault_words(&fault)})),
        }
    }
    let mut answer = json!({"done": done});
    if !unchanged.is_empty() {
        answer["unchanged"] = json!(unchanged);
    }
    if !failed.is_empty() {
        answer["failed"] = json!(failed);
    }
    Ok(ok(answer))
}

/// Takes back one change; its real outcome follows as mail receipts.
async fn undo(served: &Served, arguments: &Value) -> Result<Value, CallError> {
    let args = object(arguments)?;
    let operation = integer(args, "operation")?.ok_or_else(|| CallError::Invalid("operation is needed.".into()))?;
    match ask(served, Command::UndoMail(operation)).await {
        Ok(_) => Ok(ok(json!({"undone": operation}))),
        Err(fault) => Ok(refusal(fault_words(&fault))),
    }
}

/// Writes a draft, or changes the fields of one, and answers where Inbox keeps it.
async fn write_draft(served: &Served, arguments: &Value) -> Result<Value, CallError> {
    let args = object(arguments)?;
    let body = text(args, "body")?.ok_or_else(|| CallError::Invalid("body is needed.".into()))?;
    if body.chars().count() > 200_000 {
        return Err(CallError::Invalid("body is at most 200,000 characters.".into()));
    }
    let (to, cc, bcc) = (texts(args, "to")?, texts(args, "cc")?, texts(args, "bcc")?);
    let subject = text(args, "subject")?;
    let reply_to = text(args, "reply_to")?;
    let mode = text(args, "mode")?;
    let account = text(args, "account")?;
    let from = text(args, "from")?;
    let existing = text(args, "draft")?;
    let revision = integer(args, "revision")?;
    if existing.is_some() && (reply_to.is_some() || mode.is_some()) {
        return Err(CallError::Invalid("reply_to and mode are only for a new draft, not with draft.".into()));
    }
    if mode.is_some() && reply_to.is_none() {
        return Err(CallError::Invalid("mode is only used with reply_to.".into()));
    }
    if existing.is_none() && revision.is_some() {
        return Err(CallError::Invalid("revision is only used with draft.".into()));
    }
    let compose = match (reply_to.is_some(), mode) {
        (false, _) => ComposeMode::New,
        (true, None | Some("reply")) => ComposeMode::Reply,
        (true, Some("reply_all")) => ComposeMode::ReplyAll,
        (true, Some("forward")) => ComposeMode::Forward,
        (true, Some(_)) => return Err(CallError::Invalid("mode must be reply, reply_all or forward.".into())),
    };
    let saved = match existing {
        Some(id) => {
            let Some(revision) = revision else {
                return Err(CallError::Invalid("revision is needed with draft.".into()));
            };
            let current = match ask(served, Command::GetDraft(id.to_owned())).await {
                Ok(Answer::Draft(draft)) => draft,
                // A draft that isn't there is a missing row, not a sick store.
                Ok(_) | Err(Fault::Storage | Fault::Invalid) => return Ok(refusal("No draft with that id. Use the draft write_draft answered.")),
                Err(fault) => return Ok(refusal(fault_words(&fault))),
            };
            if account.is_some_and(|account| account != current.account) {
                return Err(CallError::Invalid("account is not the draft's own account.".into()));
            }
            let fields = fields_to_save(&current, body, to, cc, bcc, subject);
            match ask(served, Command::SaveDraft { from: from.map(str::to_owned), id: id.to_owned(), revision, fields }).await {
                Ok(Answer::Draft(draft)) => draft,
                Ok(_) => return Ok(refusal(fault_words(&Fault::Invalid))),
                Err(fault) => return Ok(refusal(fault_words(&fault))),
            }
        }
        None => {
            let account = match account {
                Some(account) => account.to_owned(),
                None => {
                    let page = match ask(served, Command::Directory).await {
                        Ok(Answer::Directory(page)) => page,
                        Ok(_) => return Ok(refusal(fault_words(&Fault::Invalid))),
                        Err(fault) => return Ok(refusal(fault_words(&fault))),
                    };
                    let account = match reply_to {
                        Some(parent) => page.accounts.iter().filter(|a| parent.strip_prefix(&a.info.id).is_some_and(|rest| rest.starts_with(':'))).max_by_key(|a| a.info.id.len()),
                        None => page.accounts.iter().find(|a| a.rights.can_send).or_else(|| page.accounts.first()),
                    };
                    let Some(account) = account else { return Ok(refusal("Specify the account to write this draft in.")); };
                    account.info.id.clone()
                }
            };
            let begun = match ask(served, Command::BeginDraft { from: from.map(str::to_owned), account, mode: compose, parent: reply_to.map(str::to_owned), id: None }).await {
                Ok(Answer::Draft(draft)) => draft,
                Ok(_) => return Ok(refusal(fault_words(&Fault::Invalid))),
                Err(fault) => return Ok(refusal(fault_words(&fault))),
            };
            let fields = fields_to_save(&begun, body, to, cc, bcc, subject);
            match ask(served, Command::SaveDraft { from: from.map(str::to_owned), id: begun.id, revision: begun.revision, fields }).await {
                Ok(Answer::Draft(draft)) => draft,
                Ok(_) => return Ok(refusal(fault_words(&Fault::Invalid))),
                Err(fault) => return Ok(refusal(fault_words(&fault))),
            }
        }
    };
    Ok(ok(json!({
        "draft": saved.id,
        "revision": saved.revision,
        "account": saved.account,
        "from": saved.from,
        "to": saved.fields.to,
        "subject": saved.fields.subject,
        "saved": server_word(&saved.server),
    })))
}

/// Sends a draft for a client the person allowed to send, through the engine's hold. Asked
/// once and never again: a send that fails may still have frozen the message.
async fn send_draft(served: &Served, agents: &Agents, caller: &Caller, arguments: &Value) -> Result<Value, CallError> {
    if !agents.clients.allows(&caller.client, Tier::Send) {
        return Ok(refusal(format!("Sending is off for {} on this Mac. The person can allow it in Crypt › Settings › Agents. The draft is saved in Drafts.", caller.name)));
    }
    let args = object(arguments)?;
    let id = text(args, "draft")?.ok_or_else(|| CallError::Invalid("draft is needed.".into()))?;
    let revision = integer(args, "revision")?.ok_or_else(|| CallError::Invalid("revision is needed.".into()))?;
    match ask(served, Command::SendDraft { id: id.to_owned(), revision }).await {
        Ok(Answer::Submission(outgoing)) => Ok(ok(sent(&outgoing))),
        Ok(_) => Ok(refusal(fault_words(&Fault::Invalid))),
        // The draft isn't there (sent already, or discarded) or isn't at that revision: nothing was
        // sent by this call, and it isn't tried again.
        Err(Fault::Storage | Fault::Invalid) => Ok(refusal("No draft with that id is waiting to be sent: it was sent already or discarded. Nothing was sent.")),
        Err(Fault::Stale) => Ok(refusal("That draft changed since that revision. Nothing was sent; write_draft answers its current revision.")),
        Err(fault) => Ok(refusal(fault_words(&fault))),
    }
}

/// Takes a held send back, leaving its draft.
async fn undo_send(served: &Served, arguments: &Value) -> Result<Value, CallError> {
    let args = object(arguments)?;
    let operation = integer(args, "operation")?.ok_or_else(|| CallError::Invalid("operation is needed.".into()))?;
    match ask(served, Command::UndoSend(operation)).await {
        Ok(Answer::Draft(draft)) => Ok(ok(json!({"draft": draft.id, "undone": operation}))),
        Ok(_) => Ok(ok(json!({"undone": operation}))),
        Err(fault) => Ok(refusal(fault_words(&fault))),
    }
}

/// What a send's answer says: its operation, its state, and while it is held, when it goes.
fn sent(outgoing: &Outgoing) -> Value {
    let held = outgoing.state == "held";
    let mut answer = json!({"operation": outgoing.id, "state": outgoing.state});
    if held {
        answer["sends_at"] = json!(iso(outgoing.due_ms));
    }
    if !outgoing.draft.fields.to.is_empty() {
        answer["to"] = json!(outgoing.draft.fields.to);
    }
    answer
}

/// The fields a save writes: the draft's own, what the caller gave in place of them, and the
/// body as the app saves it, the person's words then the quoted original.
fn fields_to_save(draft: &Draft, body: &str, to: Option<Vec<String>>, cc: Option<Vec<String>>, bcc: Option<Vec<String>>, subject: Option<&str>) -> DraftFields {
    let body = if draft.quote.is_empty() { body.to_owned() } else { format!("{body}\n\n{}", draft.quote) };
    DraftFields {
        to: to.unwrap_or_else(|| draft.fields.to.clone()),
        cc: cc.unwrap_or_else(|| draft.fields.cc.clone()),
        bcc: bcc.unwrap_or_else(|| draft.fields.bcc.clone()),
        subject: subject.map_or_else(|| draft.fields.subject.clone(), str::to_owned),
        body,
    }
}

/// Where a draft is saved, as one word.
fn server_word(server: &DraftServer) -> &'static str {
    match server {
        DraftServer::Local => "local",
        DraftServer::Pending => "pending",
        DraftServer::Saving => "saving",
        DraftServer::Saved { .. } => "saved",
        DraftServer::Waiting { .. } => "waiting",
        DraftServer::Off { .. } => "off",
        DraftServer::Conflict { .. } => "conflict",
        DraftServer::DeletedElsewhere => "deleted",
        DraftServer::SentElsewhere => "sent",
    }
}

/// The arguments object itself, or the sentence for arguments that aren't one.
fn object(arguments: &Value) -> Result<&Map<String, Value>, CallError> {
    match arguments {
        Value::Object(args) => Ok(args),
        _ => Err(CallError::Invalid("The arguments must be an object.".into())),
    }
}

/// A string argument; None when the caller left it out.
fn text<'a>(args: &'a Map<String, Value>, name: &str) -> Result<Option<&'a str>, CallError> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(v)) => Ok(Some(v)),
        Some(_) => Err(CallError::Invalid(format!("{name} must be a string."))),
    }
}

/// A list of strings (addresses, or ids); None when the caller left it out.
fn texts(args: &Map<String, Value>, name: &str) -> Result<Option<Vec<String>>, CallError> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => items.iter().map(|v| v.as_str().map(str::to_owned).ok_or_else(|| CallError::Invalid(format!("{name} must be an array of strings.")))).collect::<Result<_, _>>().map(Some),
        Some(_) => Err(CallError::Invalid(format!("{name} must be an array of strings."))),
    }
}

/// A whole-number argument; None when the caller left it out.
fn integer(args: &Map<String, Value>, name: &str) -> Result<Option<i64>, CallError> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_i64().map(Some).ok_or_else(|| CallError::Invalid(format!("{name} must be a whole number."))),
    }
}

/// The sentence a refusal answer carries, for one conversation's place in a batch.
fn refused(v: &Value) -> String {
    v["content"][0]["text"].as_str().unwrap_or("Crypt couldn't do that.").to_owned()
}
