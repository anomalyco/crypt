//! Accounts' named controls: the accounts here and one account's state, its name, roles, sync,
//! writes and IMAP password, adding an IMAP account, and the Google clients an account signs in
//! with. Each is one existing engine command (or the directory read behind one), so dispatch's
//! schema, tier and explicit confirm checks are all that stand between an agent and the engine.

use serde_json::{Value, json};

use super::Tier;
use super::catalog::{Action, Spec, object};

/// An account as the engine names it ("gmail:<uuid>").
const ACCOUNT: &str = "^[A-Za-z0-9][A-Za-z0-9_.:@-]{0,127}$";

/// This file's tools' definitions, in order.
pub(super) fn commands() -> Vec<Spec> {
    vec![
        Spec {
            group: "Accounts",
            name: "list_accounts",
            description: "The accounts on this Mac: each one's id, name, address, kind, how its sync stands, what it may change on its server, and its folders with their roles. The account ids are what account_state and the other per-account tools take.",
            tier: Tier::Read,
            confirm: false,
            schema: object(json!({}), &[]),
            action: Action::Engine(|_| json!("Directory")),
        },
        Spec {
            group: "Accounts",
            name: "account_state",
            description: "One account in full: its sync state and trouble, what of its mail is still coming, its addresses and identities, the client it signs in with, what it may change on the server, and the folders it can file into.",
            tier: Tier::Read,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "An account's id from list_accounts." }
            }), &["account"]),
            action: Action::Account,
        },
        Spec {
            group: "Accounts",
            name: "set_account_role",
            description: "Names the folder an IMAP account uses for a role its server doesn't: sent, drafts, archive, junk or trash. mailbox null clears it. The folder ids come from list_accounts.",
            tier: Tier::Manage,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT },
                "role": { "type": "string", "enum": ["sent", "drafts", "archive", "junk", "trash"] },
                "mailbox": { "type": ["string", "null"], "minLength": 1, "maxLength": 1024, "description": "A folder's id from list_accounts, or null to clear the role." }
            }), &["account", "role"]),
            action: Action::Engine(|a| json!({ "SetMailboxRole": {
                "account": a["account"],
                "role": a["role"],
                "mailbox": optional(a, "mailbox")
            }})),
        },
        Spec {
            group: "Accounts",
            name: "rename_account",
            description: "Changes an account's name in Crypt. Its id, addresses, mail and sign-in stay as they are.",
            tier: Tier::Manage,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT },
                "name": { "type": "string", "minLength": 1, "maxLength": 256, "description": "The account's new name in Crypt." }
            }), &["account", "name"]),
            action: Action::Engine(|a| json!({ "RenameAccount": { "account": a["account"], "name": a["name"] } })),
        },
        Spec {
            group: "Accounts",
            name: "remove_account",
            description: "Removes an account from Crypt, with its sign-in and the mail kept on this Mac. The mail on its server is not changed.",
            tier: Tier::Manage,
            confirm: true,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "An account's id from list_accounts." }
            }), &["account"]),
            action: Action::Engine(|a| json!({ "Remove": a["account"] })),
        },
        Spec {
            group: "Accounts",
            name: "sync_account",
            description: "Checks this account for new mail now, as Try now does, and answers when that round ends.",
            tier: Tier::Organize,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT, "description": "An account's id from list_accounts." }
            }), &["account"]),
            action: Action::Engine(|a| json!({ "Sync": a["account"] })),
        },
        Spec {
            group: "Accounts",
            name: "allow_account_writes",
            description: "Lets Crypt change mail on an IMAP or Microsoft account's server: mark, star, file and trash. archive and trash name the folders those actions use when the server names none; without them those two actions are refused. The folder ids come from list_accounts.",
            tier: Tier::Manage,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT },
                "archive": { "type": ["string", "null"], "minLength": 1, "maxLength": 1024, "description": "The folder Archive files into, when the server names none." },
                "trash": { "type": ["string", "null"], "minLength": 1, "maxLength": 1024, "description": "The folder trash goes to, when the server names none." }
            }), &["account"]),
            action: Action::Engine(|a| json!({ "ConfigureImapWrites": {
                "account": a["account"],
                "archive": optional(a, "archive"),
                "trash": optional(a, "trash")
            }})),
        },
        Spec {
            group: "Accounts",
            name: "set_imap_password",
            description: "Replaces an IMAP account's kept password: Crypt signs in with the new one and keeps it only if that works. A Google account is signed in again with add_account.",
            tier: Tier::Manage,
            confirm: false,
            schema: object(json!({
                "account": { "type": "string", "minLength": 1, "maxLength": 128, "pattern": ACCOUNT },
                "password": { "type": "string", "minLength": 1, "maxLength": 4096, "writeOnly": true, "description": "The account's new password; it goes only to Crypt's own credential store." }
            }), &["account", "password"]),
            action: Action::Engine(|a| json!({ "SetImapPassword": { "account": a["account"], "password": a["password"] } })),
        },
        Spec {
            group: "Accounts",
            name: "add_imap_account",
            description: "Adds an IMAP account, checking its incoming server before keeping it; nothing is added if the sign-in fails. The password is kept in Crypt's own credential store. New Gmail and Google Workspace accounts come here too, with an app password (imap.gmail.com, port 993, Implicit); Microsoft accounts are added with add_account.",
            tier: Tier::Manage,
            confirm: false,
            schema: object(json!({
                "name": { "type": "string", "minLength": 1, "maxLength": 256, "description": "The account's name in Crypt." },
                "host": { "type": "string", "minLength": 1, "maxLength": 255, "description": "The incoming IMAP server." },
                "port": { "type": "integer", "minimum": 1, "maximum": 65535 },
                "tls": { "type": "string", "enum": ["Implicit", "Starttls"] },
                "user": { "type": "string", "minLength": 1, "maxLength": 320, "description": "The sign-in name." },
                "password": { "type": "string", "minLength": 1, "maxLength": 4096, "writeOnly": true, "description": "The account's password; it goes only to Crypt's own credential store." },
                "receive_only": { "type": "boolean", "description": "Read mail and never send." },
                "smtp": {
                    "type": "object",
                    "properties": {
                        "host": { "type": "string", "minLength": 1, "maxLength": 255, "description": "The outgoing server." },
                        "port": { "type": "integer", "minimum": 1, "maximum": 65535 },
                        "tls": { "type": "string", "enum": ["Implicit", "Starttls"] }
                    },
                    "required": ["host", "port", "tls"],
                    "additionalProperties": false,
                    "description": "The outgoing server, when it isn't the one Crypt finds."
                },
                "identity": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "minLength": 1, "maxLength": 200 },
                        "address": { "type": "string", "minLength": 3, "maxLength": 320, "pattern": "^[^\\s@]+@[^\\s@]+$" }
                    },
                    "required": ["name", "address"],
                    "additionalProperties": false,
                    "description": "The From name and address new mail starts from, when they differ from the account's sign-in."
                }
            }), &["name", "host", "port", "tls", "user", "password"]),
            action: Action::Engine(add_imap),
        },
        Spec {
            group: "Google clients",
            name: "list_google_clients",
            description: "The Google OAuth clients the person added, with each one's id and name, its shortened client id, its Cloud project, and the accounts signed in with it.",
            tier: Tier::Read,
            confirm: false,
            schema: object(json!({}), &[]),
            action: Action::Engine(|_| json!("ListGoogleClients")),
        },
        Spec {
            group: "Google clients",
            name: "add_google_client",
            description: "Adds a Google OAuth client from its client ID and secret, checking it with Google first and keeping the secret in Crypt's own credential store. domain is an internal client's organisation.",
            tier: Tier::Manage,
            confirm: false,
            schema: object(json!({
                "name": { "type": "string", "minLength": 1, "maxLength": 100, "description": "The client's name in Crypt." },
                "client_id": { "type": "string", "minLength": 1, "maxLength": 512, "description": "The OAuth client ID from Google Cloud." },
                "secret": { "type": "string", "minLength": 1, "maxLength": 512, "writeOnly": true, "description": "The OAuth client secret; it goes only to Crypt's own credential store." },
                "domain": { "type": ["string", "null"], "maxLength": 255, "description": "An internal client's organisation, such as example.com." }
            }), &["name", "client_id", "secret"]),
            action: Action::Engine(add_google_client),
        },
        Spec {
            group: "Google clients",
            name: "rename_google_client",
            description: "Renames a Google OAuth client. The id or name from list_google_clients names it.",
            tier: Tier::Manage,
            confirm: false,
            schema: object(json!({
                "client": { "type": "string", "minLength": 1, "maxLength": 200, "description": "The client's id or name from list_google_clients." },
                "name": { "type": "string", "minLength": 1, "maxLength": 100, "description": "The client's new name in Crypt." }
            }), &["client", "name"]),
            action: Action::Engine(|a| json!({ "RenameGoogleClient": { "client": a["client"], "name": a["name"] } })),
        },
        Spec {
            group: "Google clients",
            name: "remove_google_client",
            description: "Removes a Google OAuth client and its kept secret. Refused while an account signs in with it.",
            tier: Tier::Manage,
            confirm: true,
            schema: object(json!({
                "client": { "type": "string", "minLength": 1, "maxLength": 200, "description": "The client's id or name from list_google_clients." }
            }), &["client"]),
            action: Action::Engine(|a| json!({ "RemoveGoogleClient": { "client": a["client"] } })),
        },
        Spec {
            group: "Google clients",
            name: "adopt_google_clients",
            description: "Adopts every Google client a configuration file still names as a named client now, as Crypt does at start. Each account's client_adoption then says how it went.",
            tier: Tier::Manage,
            confirm: false,
            schema: object(json!({}), &[]),
            action: Action::Engine(|_| json!("AdoptClients")),
        },
    ]
}

/// An IMAP account as the engine's Add takes it: only the parts a caller may name, never a
/// certificate path or the fixture's files.
fn add_imap(arguments: &Value) -> Value {
    let smtp = match arguments.get("smtp") {
        Some(smtp) => json!({
            "host": smtp["host"],
            "port": smtp["port"],
            "tls": smtp["tls"],
            "chosen": true
        }),
        None => Value::Null,
    };
    let connection = json!({
        "name": arguments["name"],
        "host": arguments["host"],
        "user": arguments["user"],
        "port": arguments["port"],
        "tls": arguments["tls"],
        "password": arguments["password"],
        "test_ca": Value::Null,
        "fixture_secret_file": false,
        "smtp": smtp,
        "receive_only": arguments["receive_only"].as_bool().unwrap_or(false)
    });
    match arguments.get("identity") {
        Some(identity) => json!({ "Add": { "ImapWithIdentity": { "connection": connection, "identity": identity } } }),
        None => json!({ "Add": { "Imap": connection } }),
    }
}

/// A Google OAuth client from its ID and secret; never a downloaded file's path.
fn add_google_client(arguments: &Value) -> Value {
    json!({ "AddGoogleClient": {
        "name": arguments["name"],
        "source": { "Parts": { "client_id": arguments["client_id"], "secret": arguments["secret"] } },
        "domain": optional(arguments, "domain"),
        "api_base": Value::Null
    }})
}

/// An optional argument, as the engine's `Option` fields take it: null when left out.
fn optional(arguments: &Value, key: &str) -> Value {
    match arguments.get(key) {
        Some(value) => value.clone(),
        None => Value::Null,
    }
}
