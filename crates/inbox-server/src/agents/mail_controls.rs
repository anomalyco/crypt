//! The mail controls: reminders, drafts, scheduled sends, files, unsubscribing, labels, quiet and
//! follow-ups, and the screener. Each is one existing engine command, so dispatch's schema, tier
//! and explicit confirm checks are all that stand between an agent and the engine.

use serde_json::json;

use super::Tier;
use super::catalog::{Action, Spec, object};

/// An account as the engine names it ("gmail:<uuid>").
const ACCOUNT: &str = "^[A-Za-z0-9][A-Za-z0-9_.:@-]{0,127}$";
/// The base64 of 2 MiB, the most one attach_bytes call carries: 4 characters for every 3 bytes.
const ATTACHED: usize = 2_796_204;

/// This file's tools' definitions, in order.
pub(super) fn commands() -> Vec<Spec> {
    vec![
        Spec {
            group: "Mail",
            name: "snooze_conversation",
            description: "Reminds the person later: takes a conversation out of the inbox until a time, then brings it back unread at the top. It waits in Crypt's own Snoozed by Inbox label or folder.",
            tier: Tier::Organize,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "The conversation's account id from list_accounts or list_mailboxes." },
                "conversation": { "type": "string", "minLength": 1, "description": "A conversation id from list_conversations or search_mail." },
                "until_ms": { "type": "integer", "minimum": 1, "description": "When it comes back, in Unix milliseconds (UTC); it must be ahead of now." }
            }), &["account", "conversation", "until_ms"]),
            action: Action::Engine(|a| json!({ "Snooze": {
                "key": { "account": a["account"], "id": a["conversation"] },
                "until_ms": a["until_ms"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "list_snoozes",
            description: "Conversations the person reminded themselves about: each with its account, conversation, when it is due back, where it waits, and whether it is away or returned.",
            tier: Tier::Read,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "An account id from list_accounts; every account's when left out." }
            }), &[]),
            action: Action::Engine(|a| json!({ "Snoozes": a["account"] })),
        },
        Spec {
            group: "Mail",
            name: "unsnooze_conversation",
            description: "Brings a snoozed conversation back to the inbox now, as read as it was.",
            tier: Tier::Organize,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "The conversation's account id from list_accounts or list_mailboxes." },
                "conversation": { "type": "string", "minLength": 1, "description": "The snoozed conversation's id from list_snoozes or list_conversations." }
            }), &["account", "conversation"]),
            action: Action::Engine(|a| json!({ "Unsnooze": {
                "account": a["account"], "id": a["conversation"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "list_drafts",
            description: "The Drafts list: local drafts and drafts on an account's server, newest first, each with its id, revision, recipients, subject and date. Provider drafts are read-only and have revision 0.",
            tier: Tier::Read,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "An account id from list_accounts; every account's when left out." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "default": 100, "description": "How many drafts; 1 to 100." }
            }), &[]),
            action: Action::Engine(|a| json!({ "DraftRows": {
                "account": a["account"],
                "limit": a["limit"].as_u64().unwrap_or(100)
            }})),
        },
        Spec {
            group: "Mail",
            name: "read_draft",
            description: "One saved draft: its account, from, To, Cc, Bcc, subject, body, quote, revision and files. read_draft takes an id from write_draft or list_drafts.",
            tier: Tier::Read,
            confirm: false,
            schema: object(json!({
                "draft": { "type": "string", "minLength": 1, "description": "A draft id from write_draft or list_drafts." }
            }), &["draft"]),
            action: Action::Engine(|a| json!({ "GetDraft": a["draft"] })),
        },
        Spec {
            group: "Mail",
            name: "discard_draft",
            description: "Discards a draft at its current revision. It leaves Drafts and nothing is sent.",
            tier: Tier::Organize,
            confirm: true,
            schema: object(json!({
                "draft": { "type": "string", "minLength": 1, "description": "The draft's id from list_drafts or read_draft." },
                "revision": { "type": "integer", "minimum": 1, "description": "The draft's current revision." }
            }), &["draft", "revision"]),
            action: Action::Engine(|a| json!({ "DiscardDraft": {
                "id": a["draft"], "revision": a["revision"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "send_later",
            description: "Sends a draft later: it waits in the outbox and goes at a time at least ten seconds ahead (Unix milliseconds in UTC). undo_send takes it back to a draft until then.",
            tier: Tier::Send,
            confirm: false,
            schema: object(json!({
                "draft": { "type": "string", "minLength": 1, "description": "The draft's id from write_draft or list_drafts." },
                "revision": { "type": "integer", "minimum": 1, "description": "The draft's current revision." },
                "at_ms": { "type": "integer", "minimum": 1, "description": "When it goes, in Unix milliseconds (UTC); at least ten seconds ahead." }
            }), &["draft", "revision", "at_ms"]),
            action: Action::Engine(|a| json!({ "SendLater": {
                "id": a["draft"], "revision": a["revision"], "at_ms": a["at_ms"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "reschedule_send",
            description: "Changes when a scheduled message goes, by the operation send_draft or send_later answered and a new time at least ten seconds ahead.",
            tier: Tier::Send,
            confirm: false,
            schema: object(json!({
                "op": { "type": "integer", "description": "The operation send_draft or send_later answered." },
                "at_ms": { "type": "integer", "minimum": 1, "description": "When it goes now, in Unix milliseconds (UTC); at least ten seconds ahead." }
            }), &["op", "at_ms"]),
            action: Action::Engine(|a| json!({ "Reschedule": {
                "op": a["op"], "at_ms": a["at_ms"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "list_attachments",
            description: "One conversation's files, newest first: each with its message and part ids, name, type, size, sender and date. Inline pictures, signatures and encrypted messages' parts are left out.",
            tier: Tier::Read,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "The conversation's account id from list_accounts or list_mailboxes." },
                "conversation": { "type": "string", "minLength": 1, "description": "A conversation id from list_conversations or search_mail." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 200, "default": 100, "description": "How many files; 1 to 200." },
                "cursor": { "type": "string", "minLength": 1, "description": "The next cursor from a previous call, for the page after it." }
            }), &["account", "conversation"]),
            action: Action::Engine(|a| json!({ "Files": {
                "text": "",
                "scope": "",
                "conversation": { "account": a["account"], "id": a["conversation"] },
                "after": a["cursor"],
                "limit": a["limit"].as_u64().unwrap_or(100)
            }})),
        },
        Spec {
            group: "Mail",
            name: "attach_bytes",
            description: "Adds a file to a draft from base64 bytes, with its name and type; Crypt copies the bytes, so the message is complete on its own. At most 2 MiB in one call.",
            tier: Tier::Organize,
            confirm: false,
            schema: object(json!({
                "draft": { "type": "string", "minLength": 1, "description": "The draft's id from write_draft or list_drafts." },
                "name": { "type": "string", "minLength": 1, "maxLength": 255, "description": "The file's name, extension included, as the message will carry it." },
                "mime": { "type": "string", "minLength": 1, "maxLength": 255, "description": "The file's type, such as application/pdf." },
                "bytes": { "type": "string", "minLength": 1, "maxLength": ATTACHED, "description": "The bytes, standard base64 (padded); at most 2 MiB." }
            }), &["draft", "name", "mime", "bytes"]),
            action: Action::Engine(|a| json!({ "AttachBytes": {
                "draft": a["draft"], "name": a["name"], "mime": a["mime"], "bytes": a["bytes"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "remove_attachment",
            description: "Takes a file off a draft by its id from read_draft, and answers the draft with its new revision.",
            tier: Tier::Organize,
            confirm: true,
            schema: object(json!({
                "draft": { "type": "string", "minLength": 1, "description": "The draft's id from read_draft." },
                "file": { "type": "string", "minLength": 1, "description": "The file's id from read_draft's attachments." }
            }), &["draft", "file"]),
            action: Action::Engine(|a| json!({ "RemoveAttachment": {
                "draft": a["draft"], "id": a["file"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "unsubscribe",
            description: "Unsubscribes from a mailing list the message offers: one_click posts the list's RFC 8058 one-click confirmation, and mail sends the list's own unsubscribe message through the ten-second hold, which undo_send takes back. Both are the engine's; opening the list's page with OpenCode is the app's own path, not this control.",
            tier: Tier::Send,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "The message's account id from list_accounts or list_mailboxes." },
                "conversation": { "type": "string", "minLength": 1, "description": "The conversation the message is in, from list_conversations or search_mail." },
                "message": { "type": "string", "minLength": 1, "description": "A message id from read_conversation." },
                "how": { "type": "string", "enum": ["one_click", "mail"], "description": "one_click posts the list's own confirmation; mail sends its unsubscribe message." }
            }), &["account", "conversation", "message", "how"]),
            action: Action::Engine(|a| json!({ "Unsubscribe": {
                "key": { "account": a["account"], "id": a["conversation"] },
                "message": a["message"],
                "how": match a["how"].as_str() { Some("mail") => "Mail", _ => "OneClick" }
            }})),
        },
        Spec {
            group: "Mail",
            name: "create_label",
            description: "Creates a label in a Gmail account. A name with a slash nests it: Projects/2026 is made under Projects.",
            tier: Tier::Organize,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "The Gmail account's id from list_accounts or list_mailboxes." },
                "name": { "type": "string", "minLength": 1, "maxLength": 225, "description": "The label's name; a slash nests it." }
            }), &["account", "name"]),
            action: Action::Engine(|a| json!({ "CreateLabel": {
                "account": a["account"], "name": a["name"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "rename_label",
            description: "Renames a Gmail label; labels nested under it move with it.",
            tier: Tier::Organize,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "The Gmail account's id from list_accounts or list_mailboxes." },
                "label": { "type": "string", "minLength": 1, "description": "The label's mailbox id from list_mailboxes." },
                "name": { "type": "string", "minLength": 1, "maxLength": 225, "description": "The label's new name; a slash nests it." }
            }), &["account", "label", "name"]),
            action: Action::Engine(|a| json!({ "RenameLabel": {
                "account": a["account"], "label": a["label"], "name": a["name"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "delete_label",
            description: "Deletes a Gmail label. Its conversations lose only that label and are not deleted; label_impact says how many would be in no mailbox but All Mail.",
            tier: Tier::Manage,
            confirm: true,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "The Gmail account's id from list_accounts or list_mailboxes." },
                "label": { "type": "string", "minLength": 1, "description": "The label's mailbox id from list_mailboxes." }
            }), &["account", "label"]),
            action: Action::Engine(|a| json!({ "DeleteLabel": {
                "account": a["account"], "label": a["label"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "label_impact",
            description: "What deleting a label would do: its conversations, its messages, and how many conversations would then be in no mailbox but All Mail.",
            tier: Tier::Read,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "The Gmail account's id from list_accounts or list_mailboxes." },
                "label": { "type": "string", "minLength": 1, "description": "The label's mailbox id from list_mailboxes." }
            }), &["account", "label"]),
            action: Action::Engine(|a| json!({ "LabelImpact": {
                "account": a["account"], "label": a["label"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "undo_label",
            description: "Takes back a label change (create, rename or delete) by the undo number it answered.",
            tier: Tier::Organize,
            confirm: false,
            schema: object(json!({
                "undo": { "type": "integer", "description": "The undo number create_label, rename_label or delete_label answered." }
            }), &["undo"]),
            action: Action::Engine(|a| json!({ "UndoLabel": a["undo"] })),
        },
        Spec {
            group: "Mail",
            name: "list_quiet",
            description: "Muted conversations and blocked senders.",
            tier: Tier::Read,
            confirm: false,
            schema: object(json!({}), &[]),
            action: Action::Engine(|_| json!("Quiet")),
        },
        Spec {
            group: "Mail",
            name: "mute_conversation",
            description: "Mutes a conversation, or unmutes it: its later replies stay out of the inbox unless they are to the person alone. It is not moved by this; update_conversations done does that.",
            tier: Tier::Organize,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "The conversation's account id from list_accounts or list_mailboxes." },
                "conversation": { "type": "string", "minLength": 1, "description": "A conversation id from list_conversations or search_mail." },
                "on": { "type": "boolean", "description": "true mutes it, false unmutes it." }
            }), &["account", "conversation", "on"]),
            action: Action::Engine(|a| json!({ "Mute": {
                "key": { "account": a["account"], "id": a["conversation"] },
                "on": a["on"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "set_follow_up",
            description: "Reminds the person if no reply: the conversation comes back to the inbox, unread and at the top, at a time at least a minute ahead (Unix milliseconds in UTC) unless someone else writes in it first. Gmail accounts only.",
            tier: Tier::Organize,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "The Gmail account's id from list_accounts or list_mailboxes." },
                "conversation": { "type": "string", "minLength": 1, "description": "A conversation id from list_conversations or search_mail." },
                "until_ms": { "type": "integer", "minimum": 1, "description": "When it comes back, in Unix milliseconds (UTC); at least a minute ahead." }
            }), &["account", "conversation", "until_ms"]),
            action: Action::Engine(|a| json!({ "FollowUp": {
                "target": { "Conversation": { "account": a["account"], "id": a["conversation"] } },
                "until_ms": a["until_ms"]
            }})),
        },
        Spec {
            group: "Mail",
            name: "cancel_follow_up",
            description: "Forgets a follow-up on a conversation, waiting or returned.",
            tier: Tier::Organize,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "The conversation's account id from list_accounts or list_mailboxes." },
                "conversation": { "type": "string", "minLength": 1, "description": "The conversation's id from list_follow_ups or list_conversations." }
            }), &["account", "conversation"]),
            action: Action::Engine(|a| json!({ "Unfollow": {
                "Conversation": { "account": a["account"], "id": a["conversation"] }
            }})),
        },
        Spec {
            group: "Mail",
            name: "list_follow_ups",
            description: "Follow-ups waiting and returned, for one account or all.",
            tier: Tier::Read,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "An account id from list_accounts; every account's when left out." }
            }), &[]),
            action: Action::Engine(|a| json!({ "FollowUps": a["account"] })),
        },
        Spec {
            group: "Mail",
            name: "set_screener",
            description: "Turns the screener on or off. On, mail from a first-time sender to the Important split is held out of the inbox from then on until the person says yes or no; off, everything it holds goes back to the inbox.",
            tier: Tier::Manage,
            confirm: false,
            schema: object(json!({
                "on": { "type": "boolean", "description": "true turns it on, false turns it off." }
            }), &["on"]),
            action: Action::Engine(|a| json!({ "Screener": { "on": a["on"] } })),
        },
        Spec {
            group: "Mail",
            name: "list_screened",
            description: "Whether the screener is on, and the senders it holds, newest first.",
            tier: Tier::Read,
            confirm: false,
            schema: object(json!({}), &[]),
            action: Action::Engine(|_| json!("ScreenedSenders")),
        },
        Spec {
            group: "Mail",
            name: "choose_sender",
            description: "Chooses what to do with a sender: keep (Cleanup leaves them out), yes (the screener lets their mail into the inbox), no (it keeps them out), or null to take the choice back.",
            tier: Tier::Manage,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "The sender's account id from list_accounts or list_mailboxes." },
                "sender": { "type": "string", "minLength": 3, "maxLength": 320, "description": "The sender's address." },
                "choice": { "type": ["string", "null"], "enum": ["keep", "yes", "no", null], "description": "keep leaves them out of Cleanup; yes lets the screener's held mail into the inbox; no keeps it out; null takes the choice back." }
            }), &["account", "sender", "choice"]),
            action: Action::Engine(|a| json!({ "SenderChoice": {
                "account": a["account"], "sender": a["sender"], "choice": a["choice"]
            }})),
        },
    ]
}
