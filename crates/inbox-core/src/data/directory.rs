//! Everyone and everything here is invented. Domains use the reserved .example TLD.

use crate::model::{Account, AccountId, Address, Filing, Mailbox, MailboxId, MailboxRole, Provider};

pub(crate) const OWNER: &str = "Jordan Ellis";

pub(crate) fn accounts() -> Vec<Account> {
    let account = |id: &str, name: &str, address: &str, provider, filing, mark_hue| Account {
        id: AccountId::new(id),
        name: name.into(),
        address: address.into(),
        owner_name: OWNER.into(),
        provider,
        filing,
        mark_hue,
    };
    vec![
        account("personal", "Personal", "jordan.ellis@postbox.example", Provider::Gmail, Filing::Labels, 255.0),
        account("work", "Work", "jordan@fieldnote.example", Provider::Outlook, Filing::Folders, 160.0),
        account("family", "Family", "jellis@cloudbox.example", Provider::Icloud, Filing::Folders, 355.0),
        account("club", "Rowing club", "secretary@riverside-rowing.example", Provider::Imap, Filing::Folders, 45.0),
        account("studio", "Studio", "jordan@ellis-studio.example", Provider::Nightmail, Filing::Labels, 285.0),
    ]
}

/// An account's mailboxes: key, name and role, in the order its provider lists them.
type MailboxSeeds = &'static [(&'static str, &'static str, MailboxRole)];

const MAILBOXES: [(&str, MailboxSeeds); 5] = [
    (
        "personal",
        &[
            ("inbox", "Inbox", MailboxRole::Inbox),
            ("archive", "All mail", MailboxRole::Archive),
            ("trash", "Trash", MailboxRole::Trash),
            ("travel", "Travel", MailboxRole::Custom),
            ("home", "Home", MailboxRole::Custom),
            ("family", "Family", MailboxRole::Custom),
            ("money", "Money", MailboxRole::Custom),
        ],
    ),
    (
        "work",
        &[
            ("inbox", "Inbox", MailboxRole::Inbox),
            ("archive", "Archive", MailboxRole::Archive),
            ("trash", "Deleted items", MailboxRole::Trash),
            ("hiring", "Hiring", MailboxRole::Custom),
            ("larkspur", "Larkspur", MailboxRole::Custom),
            ("builds", "Builds", MailboxRole::Custom),
        ],
    ),
    (
        "family",
        &[
            ("inbox", "Inbox", MailboxRole::Inbox),
            ("archive", "Archive", MailboxRole::Archive),
            ("trash", "Trash", MailboxRole::Trash),
            ("school", "School", MailboxRole::Custom),
            ("house", "House", MailboxRole::Custom),
        ],
    ),
    (
        "club",
        &[
            ("inbox", "Inbox", MailboxRole::Inbox),
            ("archive", "Archive", MailboxRole::Archive),
            ("trash", "Trash", MailboxRole::Trash),
            ("committee", "Committee", MailboxRole::Custom),
        ],
    ),
    (
        "studio",
        &[
            ("inbox", "Inbox", MailboxRole::Inbox),
            ("archive", "All mail", MailboxRole::Archive),
            ("trash", "Trash", MailboxRole::Trash),
            ("clients", "Clients", MailboxRole::Custom),
            ("invoices", "Invoices", MailboxRole::Custom),
        ],
    ),
];

pub(crate) fn mailboxes() -> Vec<Mailbox> {
    MAILBOXES
        .iter()
        .flat_map(|(account, boxes)| {
            boxes.iter().map(move |(key, name, role)| Mailbox {
                id: mailbox_id(account, key),
                account: AccountId::new(*account),
                name: (*name).into(),
                role: *role,
            })
        })
        .collect()
}

pub(crate) fn mailbox_id(account: &str, key: &str) -> MailboxId {
    MailboxId::new(format!("{account}:{key}"))
}

const PEOPLE: [(&str, &str, &str); 35] = [
    // Work, Fieldnote
    ("priya", "Priya Raman", "priya@fieldnote.example"),
    ("marcus", "Marcus Bell", "marcus@fieldnote.example"),
    ("hana", "Hana Sato", "hana@fieldnote.example"),
    ("tomas", "Tomás Ortega", "tomas@fieldnote.example"),
    ("grace", "Grace Liu", "grace@fieldnote.example"),
    ("dev", "Dev Malhotra", "dev@fieldnote.example"),
    ("ines", "Inês Duarte", "ines@fieldnote.example"),
    ("olu", "Olu Adeyemi", "olu@fieldnote.example"),
    ("kemi", "Kemi Adebayo", "kemi.adebayo@larkspur.example"),
    ("felix", "Felix Brandauer", "felix@quarrylegal.example"),
    ("noor", "Noor Haddad", "noor@haddad.example"),
    // Personal
    ("ana", "Ana Ruiz", "ana.ruiz@postbox.example"),
    ("sam", "Sam Whitaker", "samw@lumen.example"),
    ("leah", "Leah Goldberg", "leah.goldberg@postbox.example"),
    ("kofi", "Kofi Mensah", "kofi@mensah.example"),
    ("maya", "Maya Chen", "maya.chen@postbox.example"),
    ("ben", "Ben Ellis", "ben.ellis@postbox.example"),
    ("carol", "Carol Ellis", "carol.ellis@oldmail.example"),
    ("nora", "Nora Lindqvist", "nora@lindqvist-lettings.example"),
    ("yusuf", "Yusuf Kaya", "yusuf.kaya@postbox.example"),
    ("tara", "Tara Quinn", "frontdesk@elmstreetdental.example"),
    // Family
    ("sasha", "Sasha Ellis", "sasha@cloudbox.example"),
    ("anjali", "Anjali Patel", "office@hillside-primary.example"),
    ("danny", "Danny Reyes", "danny.reyes@cloudbox.example"),
    ("ruth", "Ruth Morgan", "ruth.morgan@oldmail.example"),
    // Rowing club
    ("fergus", "Fergus Doyle", "captain@riverside-rowing.example"),
    ("rita", "Rita Okoye", "treasurer@riverside-rowing.example"),
    ("henrik", "Henrik Aas", "coach@riverside-rowing.example"),
    ("lucy", "Lucy Brennan", "lucy.brennan@postbox.example"),
    // Studio clients
    ("juliet", "Juliet Marsh", "juliet@wrenandfox.example"),
    ("theo", "Theo Brandt", "theo@brandtcycles.example"),
    ("amara", "Amara Nwosu", "amara@nwosu-architects.example"),
    ("oskar", "Oskar Feld", "oskar@inkwellprint.example"),
    ("mira", "Mira Castell", "mira@castellbakehouse.example"),
    // A shop's help desk
    ("northlight", "Northlight Cameras Support", "support@northlightcameras.example"),
];

/// A person in the directory by their short id. Unknown ids are a bug in the scripts; they
/// come out as an "Unknown" sender rather than a panic.
pub(crate) fn person(id: &str) -> Address {
    PEOPLE
        .iter()
        .find(|(key, ..)| *key == id)
        .map(|(_, name, email)| Address { name: (*name).into(), email: (*email).into() })
        .unwrap_or_else(|| Address { name: "Unknown".into(), email: format!("{id}@unknown.example") })
}
