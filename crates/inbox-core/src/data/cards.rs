//! The demo's mail for smart cards and the impostor guard: a sign-in code an hour old, three
//! sign-ins that just came (a magic link, a bank's code, a device code), a
//! flight and a concert booking marked up as airlines and ticket sellers mark theirs (schema.org
//! JSON-LD), an invoice in plain words, and two messages that aren't who they say: someone using
//! Ana Ruiz's name from another address, and a look-alike of the person's own mail domain; and a newsletter with a tracking pixel and
//! links through a redirector. Built
//! after the rest of the mailbox and with none of its random draws, so nothing else in the demo
//! moves. All senders are invented.

use std::sync::Arc;

use super::{body_text, mailboxes_for, preview, thread_flags};
use crate::model::{Account, Address, Body, Category, Message, MessageId, Thread, ThreadId};
use crate::time::{HOUR_MS, LocalClock, MINUTE_MS};

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

struct Card {
    account: &'static str,
    category: Category,
    subject: String,
    from: Address,
    body: Body,
    date_ms: i64,
    unread: bool,
}

fn addr(name: &str, email: &str) -> Address {
    Address { name: name.into(), email: email.into() }
}

/// A wall clock as JSON-LD writes it, with the place's offset after it.
fn iso(clock: &LocalClock, t: i64, offset: &str) -> String {
    let c = clock.civil(t);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:00{offset}", c.year, c.month, c.day, c.hour, c.minute)
}

fn long(clock: &LocalClock, t: i64) -> String {
    let c = clock.civil(t);
    format!("{} {}, {}", MONTHS[(c.month - 1) as usize], c.day, c.year)
}

fn page(ld: &str, rows: &str) -> String {
    format!(
        r#"<script type="application/ld+json">{ld}</script><div style="background:#ffffff;padding:32px 20px;font-family:-apple-system,Helvetica,Arial,sans-serif;color:#1f1f1f">
<table role="presentation" width="100%" style="max-width:520px;margin:0 auto">{rows}</table></div>"#
    )
}

fn cards(clock: &LocalClock) -> Vec<Card> {
    let now = clock.now_ms;
    let leaves = clock.at(3, 9, 30);
    let lands = clock.at(3, 18, 5);
    let flight_ld = format!(
        r#"{{"@context":"http://schema.org","@type":"FlightReservation","reservationNumber":"K7Q2MX","underName":{{"@type":"Person","name":"Jordan Ellis"}},"reservationFor":{{"@type":"Flight","flightNumber":"418","airline":{{"@type":"Airline","name":"Northwind Air","iataCode":"NW"}},"departureAirport":{{"@type":"Airport","name":"San Francisco","iataCode":"SFO"}},"departureTime":"{}","arrivalAirport":{{"@type":"Airport","name":"New York JFK","iataCode":"JFK"}},"arrivalTime":"{}"}}}}"#,
        iso(clock, leaves, "-08:00"),
        iso(clock, lands, "-05:00")
    );
    let flight = page(
        &flight_ld,
        &format!(
            r#"<tr><td style="font-size:24px;font-weight:700;color:#111111">Your trip is booked</td></tr>
<tr><td style="font-size:14px;color:#6b6b6b;padding:6px 0 22px">Confirmation K7Q2MX</td></tr>
<tr><td style="font-size:16px;font-weight:600">NW 418 · San Francisco (SFO) to New York (JFK)</td></tr>
<tr><td style="font-size:15px;color:#444444;padding-top:4px">Departs {} at 9:30 AM · arrives 6:05 PM</td></tr>
<tr><td style="font-size:13px;color:#8a8a8a;padding-top:26px">Check in opens 24 hours before departure. Northwind Air</td></tr>"#,
            long(clock, leaves)
        ),
    );
    let show = clock.at(12, 20, 0);
    let event_ld = format!(
        r#"{{"@context":"http://schema.org","@type":"EventReservation","reservationNumber":"FH-20931","underName":{{"@type":"Person","name":"Jordan Ellis"}},"reservationFor":{{"@type":"MusicEvent","name":"The Lantern Quartet","startDate":"{}","location":{{"@type":"Place","name":"Fieldhouse Hall","address":{{"@type":"PostalAddress","streetAddress":"40 Mill Lane","addressLocality":"Northfield"}}}}}}}}"#,
        iso(clock, show, "-05:00")
    );
    let event = page(
        &event_ld,
        &format!(
            r#"<tr><td style="font-size:24px;font-weight:700;color:#111111">You're going to The Lantern Quartet</td></tr>
<tr><td style="font-size:15px;color:#444444;padding:8px 0 18px">{} · doors 7:30 PM · Fieldhouse Hall, 40 Mill Lane</td></tr>
<tr><td style="font-size:14px;color:#6b6b6b">2 tickets · booking FH-20931. Show this email at the door.</td></tr>"#,
            long(clock, show)
        ),
    );
    let due = clock.at(16, 0, 0);
    let letter = r#"<div style="background:#ffffff;padding:28px 20px;font-family:Georgia,serif;color:#1f1f1f"><table role="presentation" width="100%" style="max-width:560px;margin:0 auto">
<tr><td><img src="https://cdn.fieldnotesweekly.example/masthead.png" width="560" height="120" alt="Fieldnotes Weekly"></td></tr>
<tr><td style="font-size:26px;font-weight:700;padding-top:18px">Issue 48: the quiet tools</td></tr>
<tr><td style="font-size:17px;line-height:27px;padding-top:10px">This week: notebooks that last a decade, a workshop that runs on one bench, and why the best instructions fit on a card.</td></tr>
<tr><td style="padding-top:16px"><a href="https://www.google.com/url?q=https%3A%2F%2Ffieldnotesweekly.example%2Fissue%2F48&amp;sa=D">Read the issue</a></td></tr>
<tr><td style="font-size:12px;color:#8a8a8a;padding-top:28px">You're getting Fieldnotes Weekly because you subscribed. <a href="https://www.google.com/url?q=https%3A%2F%2Ffieldnotesweekly.example%2Funsubscribe">Unsubscribe</a></td></tr>
</table><img src="https://open.fieldnotesweekly.example/o/9f2c4e.gif" width="1" height="1" alt=""></div>"#;
    vec![
        Card {
            account: "personal",
            category: Category::Notifications,
            subject: "Your Lumen sign-in code".into(),
            from: addr("Lumen", "no-reply@lumen.example"),
            body: Body::Plain("Your sign-in code is 482913.\n\nIt expires in 10 minutes. If you didn't try to sign in to Lumen, you can ignore this message.\n\nLumen".into()),
            // Over an hour old: its ten minutes long gone, it's offered nowhere (sign-in mail).
            date_ms: now - 75 * MINUTE_MS,
            unread: true,
        },
        // Sign-in mail that just came (the app's mail/signin.rs): a magic link, a bank's code and
        // a code host's device code, each saying how long it lasts.
        Card {
            account: "personal",
            category: Category::Notifications,
            subject: "Sign in to Harbor".into(),
            from: addr("Harbor", "no-reply@harbor.example"),
            body: Body::Html(r#"<div style="background:#f4f4f2;padding:40px 20px;font-family:-apple-system,Helvetica,Arial,sans-serif;color:#1f1f1f">
<table role="presentation" width="100%" style="max-width:480px;margin:0 auto;background:#ffffff;border-radius:12px">
<tr><td style="padding:36px 36px 10px;font-size:22px;font-weight:700;color:#111111">Sign in to Harbor</td></tr>
<tr><td style="padding:0 36px 24px;font-size:15px;line-height:24px;color:#444444">Use the button below to sign in. This link expires in 15 minutes and can only be used once.</td></tr>
<tr><td style="padding:0 36px 28px"><a href="https://harbor.example/auth/magic?token=hb_7Qx2LmV9pKd3&amp;email=jordan" style="display:inline-block;background:#1f1f1f;color:#ffffff;text-decoration:none;font-weight:600;font-size:15px;padding:12px 22px;border-radius:8px">Sign in to Harbor</a></td></tr>
<tr><td style="padding:0 36px 34px;font-size:13px;line-height:20px;color:#8a8a8a">If you didn't try to sign in, you can ignore this email. Someone may have typed your address by mistake.</td></tr>
</table></div>"#.into()),
            date_ms: now - MINUTE_MS,
            unread: true,
        },
        Card {
            account: "personal",
            category: Category::Notifications,
            subject: "Your Kestrel Bank verification code".into(),
            from: addr("Kestrel Bank", "security@kestrelbank.example"),
            body: Body::Plain("Your Kestrel Bank verification code is 705218.

It expires in 10 minutes. Kestrel Bank will never call, text or email to ask you for this code.

If you didn't try to sign in, call the number on the back of your card.

Kestrel Bank".into()),
            date_ms: now - 4 * MINUTE_MS,
            unread: true,
        },
        Card {
            account: "personal",
            category: Category::Notifications,
            subject: "Your Forgeline device code".into(),
            from: addr("Forgeline", "noreply@forgeline.example"),
            body: Body::Plain("Hi Jordan,

Someone (hopefully you) is signing in to the Forgeline CLI on another device. Enter this code at https://forgeline.example/login/device to finish:

W3K9-QT2F

The code expires in 15 minutes. If this wasn't you, you can ignore this email.

Forgeline".into()),
            date_ms: now - 7 * MINUTE_MS,
            unread: true,
        },
        Card {
            account: "personal",
            category: Category::Notifications,
            subject: "Your trip to New York: confirmation K7Q2MX".into(),
            from: addr("Northwind Air", "reservations@northwindair.example"),
            body: Body::Html(flight),
            date_ms: now - 2 * HOUR_MS - 40 * MINUTE_MS,
            unread: true,
        },
        Card {
            account: "personal",
            category: Category::Notifications,
            subject: "Your tickets for The Lantern Quartet".into(),
            from: addr("Fieldhouse", "tickets@fieldhouse.example"),
            body: Body::Html(event),
            date_ms: now - 6 * HOUR_MS,
            unread: false,
        },
        Card {
            account: "studio",
            category: Category::Receipts,
            subject: "Invoice INV-2041 from Studio North".into(),
            from: addr("Studio North", "billing@studionorth.example"),
            body: Body::Plain(format!(
                "Hi Jordan,\n\nHere's invoice INV-2041 for November.\n\nDesign retainer €1.000,00\nIllustration €204,00\nAmount due: €1.204,00\nDue date: {}\n\nThank you,\nStudio North",
                long(clock, due)
            )),
            date_ms: now - 5 * HOUR_MS,
            unread: true,
        },
        Card {
            account: "personal",
            category: Category::People,
            subject: "Quick favour".into(),
            from: addr("Ana Ruiz", "ana.ruiz.desk@quickpost.example"),
            body: Body::Plain("Hi Jordan,\n\nAre you around? I'm stuck in a meeting and need two gift cards for a client today. Could you pick them up and send me the numbers? I'll pay you back tonight.\n\nAna".into()),
            date_ms: now - 50 * MINUTE_MS,
            unread: true,
        },
        Card {
            account: "personal",
            category: Category::Notifications,
            subject: "Your Postbox password expires today".into(),
            from: addr("Postbox", "security@p0stbox.example"),
            body: Body::Plain("Your Postbox password expires today. Keep your current password to avoid losing access to your mail:\n\nhttps://p0stbox.example/keep-password\n\nPostbox Security".into()),
            date_ms: now - 4 * HOUR_MS,
            unread: true,
        },
        Card {
            account: "personal",
            category: Category::Newsletters,
            subject: "Fieldnotes Weekly: the quiet tools".into(),
            from: addr("Fieldnotes Weekly", "issue@fieldnotesweekly.example"),
            body: Body::Html(letter.into()),
            date_ms: now - 35 * MINUTE_MS,
            unread: true,
        },
    ]
}

/// The cards' conversations, each one message to the person, numbered on from the rest.
pub(super) fn threads(clock: &LocalClock, accounts: &[Account], owner: &str, next_id: &mut dyn FnMut() -> ThreadId) -> Vec<Thread> {
    let mut out = vec![];
    for c in cards(clock) {
        let Some(account) = accounts.iter().find(|a| a.id.as_str() == c.account) else { continue };
        let id = next_id();
        let me = Address { name: owner.into(), email: account.address.clone() };
        let text = body_text(&c.body);
        let messages = vec![Message {
            id: MessageId::new(format!("{id}-m0")),
            from: c.from,
            to: vec![me],
            cc: Vec::new(),
            date_ms: c.date_ms,
            preview: preview(&text),
            text,
            body: c.body,
            quoted: None,
            attachments: Vec::new(),
            invite: None,
            auto: false,
        }];
        let (has_attachments, has_invite, last_ms) = thread_flags(&messages);
        out.push(Thread {
            id,
            account: account.id.clone(),
            subject: c.subject,
            mailboxes: mailboxes_for(account, None, &[]),
            category: c.category,
            team: false,
            unread: c.unread,
            unread_tail: 1,
            starred: false,
            last_ms,
            has_attachments,
            has_invite,
            messages: Arc::from(messages),
            rev: 0,
        });
    }
    out
}
