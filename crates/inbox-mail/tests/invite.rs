//! Calendar invitations from hand-written samples in the shapes Google Calendar, Outlook /
//! Exchange and Apple iCloud really send, plus hostile files that must never panic.
//!
//! Expected instants are worked out by hand: days since 1970-01-01 (2026-01-01 is day 20454:
//! 56 years of 365 days plus 14 leap days), plus the day of the year, times 86400, plus the UTC
//! time of day (the local time minus the zone's offset on that date). Each was also checked with
//! "TZ=<zone> date -j -f ..." on macOS.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use inbox_mail::invite::{self, Invitation, InviteError, Kind, Method, Partstat, When};
use std::time::{Duration, Instant};

fn sample(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/invites/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn one(name: &str) -> Invitation {
    let mut v = invite::parse(&sample(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(v.len(), 1, "{name}");
    v.remove(0)
}

/// The start, which every sample but the CANCEL and REPLY without DTSTART has.
fn start(inv: &Invitation) -> &When {
    inv.start.as_ref().expect("a start")
}

fn check_when(w: &When, utc_ms: i64, zone: Option<&str>, wall: &str) {
    assert_eq!(w.utc_ms, utc_ms, "{w:?}");
    assert_eq!(w.zone.as_deref(), zone, "{w:?}");
    assert_eq!(w.wall, wall, "{w:?}");
}

/// (address, partstat) of every attendee.
fn answers(inv: &Invitation) -> Vec<(&str, Partstat)> {
    inv.attendees.iter().map(|a| (a.address.as_str(), a.partstat.clone())).collect()
}

#[test]
fn google_request() {
    let inv = one("google-request.ics");
    assert_eq!(inv.method, Some(Method::Request));
    assert_eq!(inv.kind, Kind::New);
    assert_eq!(inv.sequence, 0);
    assert_eq!(inv.uid, "5q9m2c1v7hk3p0r8s6t4u2w0xy@google.com");
    assert_eq!(inv.summary, "Design review");
    assert_eq!(inv.location, "Room 4B");
    // The Google footer block is cut; escapes are read.
    assert_eq!(inv.description, "Agenda:\n1. Mocks, round two\n2. Timeline");
    // 2026-12-03 09:30 PST (-08:00, after DST ended on 1 Nov) = 17:30Z. 3 Dec is day 336 of
    // 2026 (334 + 2 days from 1 Jan), so day 20790: 20790 * 86400 + 63000 s.
    check_when(start(&inv), 1_796_319_000_000, Some("America/Los_Angeles"), "2026-12-03T09:30");
    // 10:30 PST = 18:30Z.
    check_when(inv.end.as_ref().unwrap(), 1_796_322_600_000, Some("America/Los_Angeles"), "2026-12-03T10:30");
    assert!(!inv.all_day && !start(&inv).floating && !start(&inv).date_only);
    let org = inv.organizer.as_ref().unwrap();
    assert_eq!((org.name.as_str(), org.address.as_str()), ("Alex Kim", "alex.kim@example.com"));
    assert_eq!(
        answers(&inv),
        [
            ("alex.kim@example.com", Partstat::Accepted),
            ("sam@example.org", Partstat::NeedsAction),
            ("priya@example.net", Partstat::Tentative)
        ]
    );
    let sam = &inv.attendees[1];
    assert_eq!((sam.name.as_str(), sam.role.as_str(), sam.rsvp), ("Sam Lee", "REQ-PARTICIPANT", true));
    assert_eq!(inv.attendees[2].role, "OPT-PARTICIPANT");
    assert_eq!(inv.url.as_deref(), Some("https://meet.google.com/abc-defg-hij"));
    assert_eq!(inv.status.as_deref(), Some("CONFIRMED"));
    assert!(inv.recurrence.is_none() && inv.recurrence_id.is_none());
    assert_eq!(inv.vtimezones.len(), 1);
    assert!(inv.vtimezones[0].starts_with("BEGIN:VTIMEZONE\nTZID:America/Los_Angeles\n"));
}

#[test]
fn google_update_cancel_reply() {
    let up = one("google-update.ics");
    assert_eq!((up.kind, up.sequence), (Kind::Update, 1));
    // 2026-12-04 14:00 PST = 22:00Z: day 20791 * 86400 + 79200 s; end 23:00Z.
    check_when(start(&up), 1_796_421_600_000, Some("America/Los_Angeles"), "2026-12-04T14:00");
    assert_eq!(up.end.unwrap().utc_ms, 1_796_425_200_000);

    let cancel = one("google-cancel.ics");
    assert_eq!(cancel.method, Some(Method::Cancel));
    assert_eq!((cancel.kind, cancel.sequence), (Kind::Cancellation, 2));
    assert_eq!(cancel.status.as_deref(), Some("CANCELLED"));
    assert_eq!(start(&cancel).utc_ms, 1_796_421_600_000);
    assert_eq!(cancel.description, "This event has been cancelled.");

    let reply = one("google-reply.ics");
    assert_eq!(reply.method, Some(Method::Reply));
    assert_eq!(reply.kind, Kind::Reply);
    assert_eq!(answers(&reply), [("priya@example.net", Partstat::Accepted)]);
    assert_eq!(reply.uid, up.uid);
    assert_eq!(start(&reply).utc_ms, 1_796_319_000_000);
}

#[test]
fn google_weekly() {
    let inv = one("google-weekly.ics");
    assert_eq!(inv.kind, Kind::New);
    assert_eq!(inv.summary, "Team standup");
    assert_eq!(inv.description, "15 minutes, cameras optional.");
    assert_eq!(inv.location, "");
    // Monday 2026-12-07 10:00 PST = 18:00Z: day 20794 * 86400 + 64800 s; end 18:15Z.
    check_when(start(&inv), 1_796_666_400_000, Some("America/Los_Angeles"), "2026-12-07T10:00");
    assert_eq!(inv.end.unwrap().utc_ms, 1_796_667_300_000);
    let r = inv.recurrence.unwrap();
    assert_eq!(r.rule, "FREQ=WEEKLY;WKST=SU;UNTIL=20270301T075959Z;BYDAY=MO,WE");
    assert_eq!(r.words.as_deref(), Some("Every week on Monday and Wednesday, until 2027-03-01"));
    assert_eq!(r.exceptions, 2);
    assert_eq!(inv.url.as_deref(), Some("https://meet.google.com/xyz-abcd-efg"));
}

#[test]
fn outlook_request() {
    let inv = one("outlook-request.ics");
    assert_eq!((inv.method.clone(), inv.kind, inv.sequence), (Some(Method::Request), Kind::New, 0));
    assert_eq!(inv.summary, "Q3 planning");
    assert_eq!(inv.location, "Microsoft Teams Meeting");
    assert!(inv.description.starts_with("Hi all,\n\nLet's go over the Q3 plan before the offsite.\n\n____"));
    assert!(inv.description.contains("\nMicrosoft Teams meeting\nJoin on your computer, mobile app or room device\n"));
    assert!(!inv.description.contains('\\') && !inv.description.ends_with('\n'));
    // Windows zone from its VTIMEZONE: DST from the 2nd Sunday of March (8 March 2026) to the
    // 1st Sunday of November, so 2026-06-16 10:30 is PDT (-07:00) = 17:30Z. 16 June is day 166
    // of 2026 (151 + 15), day 20620: 20620 * 86400 + 63000 s.
    check_when(start(&inv), 1_781_631_000_000, Some("Pacific Standard Time"), "2026-06-16T10:30");
    // DTEND quotes its TZID; the zone is kept without the quotes. 11:30 PDT = 18:30Z.
    check_when(inv.end.as_ref().unwrap(), 1_781_634_600_000, Some("Pacific Standard Time"), "2026-06-16T11:30");
    let org = inv.organizer.as_ref().unwrap();
    assert_eq!((org.name.as_str(), org.address.as_str()), ("Doe, Jane", "jane.doe@contoso.com"));
    assert_eq!(inv.attendees.len(), 2);
    assert_eq!(inv.attendees[0].name, "Lee, Sam");
    assert_eq!(inv.attendees[1].name, "Patel, Priya (Finance)");
    // "MAILTO:" in capitals is read too.
    assert_eq!(inv.attendees[1].address, "priya.patel@contoso.com");
    assert!(inv.attendees.iter().all(|a| a.partstat == Partstat::NeedsAction && a.rsvp));
    assert!(inv.url.as_deref().unwrap().starts_with("https://teams.microsoft.com/l/meetup-join/19%3ameeting_"));
}

#[test]
fn outlook_all_day() {
    let inv = one("outlook-allday.ics");
    assert!(inv.all_day && start(&inv).date_only);
    assert_eq!(inv.summary, "Office closed");
    // Midnight UTC of 2026-12-24 (day 357 of 2026: 334 + 23, day 20811); the zone is None.
    check_when(start(&inv), 1_798_070_400_000, None, "2026-12-24");
    check_when(inv.end.as_ref().unwrap(), 1_798_156_800_000, None, "2026-12-25");
    assert!(!start(&inv).floating);
    assert!(inv.vtimezones.is_empty());
}

#[test]
fn outlook_monthly_and_instance() {
    let series = one("outlook-monthly.ics");
    let r = series.recurrence.as_ref().unwrap();
    assert_eq!(r.words.as_deref(), Some("Every month on the second Tuesday, 10 times"));
    assert_eq!(r.exceptions, 0);
    // W. Europe Standard Time in January: +01:00. 2027-01-12 15:00 = 14:00Z. 2027-01-01 is day
    // 20819 (20454 + 365), the 12th is day 20830: 20830 * 86400 + 50400 s.
    check_when(start(&series), 1_799_762_400_000, Some("W. Europe Standard Time"), "2027-01-12T15:00");
    assert_eq!(series.end.as_ref().unwrap().utc_ms, 1_799_766_000_000);
    assert_eq!(series.organizer.as_ref().unwrap().name, "Weber, Anna");

    let one_day = one("outlook-instance.ics");
    assert_eq!(one_day.uid, series.uid);
    assert_eq!((one_day.kind, one_day.sequence), (Kind::Update, 1));
    // 2027-02-09 (day 20858) 16:00 +01:00 = 15:00Z: 20858 * 86400 + 54000 s.
    check_when(start(&one_day), 1_802_185_200_000, Some("W. Europe Standard Time"), "2027-02-09T16:00");
    assert_eq!(one_day.end.as_ref().unwrap().utc_ms, 1_802_188_800_000);
    // The instance it replaces: 15:00 +01:00 = 14:00Z.
    check_when(one_day.recurrence_id.as_ref().unwrap(), 1_802_181_600_000, Some("W. Europe Standard Time"), "2027-02-09T15:00");
    assert!(one_day.recurrence.is_none());
}

#[test]
fn apple_request() {
    let bytes = sample("apple-request.ics");
    assert!(!bytes.contains(&b'\r'), "LF line ends");
    let inv = one("apple-request.ics");
    assert_eq!((inv.method.clone(), inv.kind), (Some(Method::Request), Kind::New));
    // Folded at 75 octets inside "ä": unfolded at the byte level, the character comes back whole.
    assert_eq!(inv.summary, "Quartalsplanung – Überblick über Kosten, Einnahmen und Prioritäten fürs nächste Geschäftsjahr");
    assert_eq!(inv.location, "Café Einstein\nKurfürstenstraße 58, 10785 Berlin");
    // Europe/Berlin in July: CEST (+02:00). 2026-07-09 14:00 = 12:00Z. 9 July is day 189 of 2026
    // (181 + 8), day 20643: 20643 * 86400 + 43200 s. End 15:30 = 13:30Z.
    check_when(start(&inv), 1_783_598_400_000, Some("Europe/Berlin"), "2026-07-09T14:00");
    assert_eq!(inv.end.as_ref().unwrap().utc_ms, 1_783_603_800_000);
    let org = inv.organizer.as_ref().unwrap();
    assert_eq!((org.name.as_str(), org.address.as_str()), ("Jürgen Müller", "juergen@example.de"));
    // The alarm's ATTENDEE is not an attendee of the event.
    assert_eq!(
        answers(&inv),
        [
            ("juergen@example.de", Partstat::Accepted),
            ("sam@example.org", Partstat::NeedsAction),
            ("zoe@example.se", Partstat::Declined)
        ]
    );
    assert_eq!(inv.attendees[0].role, "CHAIR");
    // RFC 6868: ^' is a double quote.
    assert_eq!(inv.attendees[2].name, "Zoë \"Zo\" Ångström");
    assert_eq!(inv.url.as_deref(), Some("https://zoom.us/j/98765432100?pwd=abc"));
}

#[test]
fn apple_floating() {
    let inv = one("apple-floating.ics");
    // Floating: read as UTC, marked floating, shown as written. 2026-12-31 is day 20818.
    check_when(start(&inv), 1_798_758_000_000, None, "2026-12-31T23:00");
    assert!(start(&inv).floating);
    // DTSTART + DURATION:PT1H30M crosses midnight into 2027 (day 20819, 00:30).
    let end = inv.end.as_ref().unwrap();
    check_when(end, 1_798_763_400_000, None, "2027-01-01T00:30");
    assert!(end.floating);
}

#[test]
fn iana_zone_without_vtimezone() {
    let v = invite::parse(&sample("plain-iana.ics")).unwrap();
    assert_eq!(v.len(), 2);
    // No METHOD: a plain event.
    assert_eq!((v[0].method.clone(), v[0].kind), (None, Kind::Other));
    assert!(v[0].organizer.is_none());
    assert_eq!(v[0].location, "178 7th Ave S, New York, NY");
    // From the system database. 2026-11-28 20:00 EST (-05:00) = 2026-11-29 01:00Z: 29 Nov is day
    // 332 of 2026 (304 + 28), day 20786: 20786 * 86400 + 3600 s. End 23:00 EST = 04:00Z.
    check_when(start(&v[0]), 1_795_914_000_000, Some("America/New_York"), "2026-11-28T20:00");
    assert_eq!(v[0].end.as_ref().unwrap().utc_ms, 1_795_924_800_000);
    // 2026-07-04 21:00 EDT (-04:00) = 2026-07-05 01:00Z: day 20639 (20454 + 185).
    check_when(start(&v[1]), 1_783_213_200_000, Some("America/New_York"), "2026-07-04T21:00");
}

#[test]
fn local_times() {
    let g = one("google-request.ics");
    assert_eq!(invite::local(start(&g), -8 * 3600), "2026-12-03 09:30");
    assert_eq!(invite::local(start(&g), 3600), "2026-12-03 18:30");
    let a = one("apple-request.ics");
    assert_eq!(invite::local(start(&a), -8 * 3600), "2026-07-09 04:00");
    assert_eq!(invite::local(start(&a), 3600), "2026-07-09 13:00");
    let n = &invite::parse(&sample("plain-iana.ics")).unwrap()[0];
    assert_eq!(invite::local(start(n), -8 * 3600), "2026-11-28 17:00");
    assert_eq!(invite::local(start(n), 3600), "2026-11-29 02:00");
    // Floating stays as written; a date stays a date.
    let f = one("apple-floating.ics");
    assert_eq!(invite::local(start(&f), -8 * 3600), "2026-12-31 23:00");
    assert_eq!(invite::local(start(&f), 3600), "2026-12-31 23:00");
    let d = one("outlook-allday.ics");
    assert_eq!(invite::local(start(&d), -8 * 3600), "2026-12-24");
    assert_eq!(invite::local(start(&d), 3600), "2026-12-24");
}

#[test]
fn dst_edges() {
    // A time in the spring-forward gap uses the offset before it; a time that happens twice in
    // the fall-back hour is its first occurrence (RFC 5545 3.3.5). 2026-03-08 is day 20520 and
    // 2026-11-01 day 20758.
    let tz = String::from_utf8(sample("google-request.ics")).unwrap();
    let vtimezone = &tz[tz.find("BEGIN:VTIMEZONE").unwrap()..tz.find("END:VTIMEZONE").unwrap() + 15];
    let ics = |zone_block: &str, tzid: &str, local: &str| {
        format!("BEGIN:VCALENDAR\r\n{zone_block}\r\nBEGIN:VEVENT\r\nUID:d\r\nDTSTART;TZID={tzid}:{local}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")
    };
    let utc = |text: String| start(&invite::parse(text.as_bytes()).unwrap()[0]).utc_ms;
    // From the VTIMEZONE: 02:30 doesn't exist on 8 March, read as PST (-8) = 10:30Z; 01:30 on
    // 1 November is first PDT (-7) = 08:30Z.
    assert_eq!(utc(ics(vtimezone, "America/Los_Angeles", "20260308T023000")), 1_772_965_800_000);
    assert_eq!(utc(ics(vtimezone, "America/Los_Angeles", "20261101T013000")), 1_793_521_800_000);
    // From the system database, the same rules: EST (-5) = 07:30Z, then EDT (-4) = 05:30Z.
    assert_eq!(utc(ics("", "America/New_York", "20260308T023000")), 1_772_955_000_000);
    assert_eq!(utc(ics("", "America/New_York", "20261101T013000")), 1_793_511_000_000);
    // An unknown zone with no VTIMEZONE: UTC, the name kept.
    let text = ics("", "Mars/Olympus_Mons", "20261101T013000");
    let v = invite::parse(text.as_bytes()).unwrap();
    let w = start(&v[0]);
    assert_eq!((w.utc_ms, w.zone.as_deref()), (1_793_491_200_000 + 5_400_000, Some("Mars/Olympus_Mons")));
}

#[test]
fn cancel_and_reply_without_start() {
    let cancel = one("cancel-no-start.ics");
    assert_eq!((cancel.method.clone(), cancel.kind), (Some(Method::Cancel), Kind::Cancellation));
    assert_eq!((cancel.uid.as_str(), cancel.sequence), ("mtg-2026-0412@scheduler.example.com", 3));
    assert!(cancel.start.is_none() && cancel.end.is_none() && !cancel.all_day);
    let org = cancel.organizer.as_ref().unwrap();
    assert_eq!((org.name.as_str(), org.address.as_str()), ("Robin Ortiz", "robin@example.com"));
    assert!(cancel.attendees.is_empty() && cancel.vtimezones.is_empty());
    // Only a REQUEST is answered.
    assert_eq!(invite::reply(&cancel, "robin@example.com", Partstat::Accepted, 0, "-//x//EN"), Err(InviteError::NotRequest));

    let reply = one("reply-no-start.ics");
    assert_eq!((reply.method.clone(), reply.kind, reply.sequence), (Some(Method::Reply), Kind::Reply, 2));
    assert!(reply.start.is_none() && reply.end.is_none());
    assert_eq!(answers(&reply), [("sam@example.org", Partstat::Declined)]);
    assert_eq!(reply.attendees[0].name, "Sam Lee");

    // A REQUEST, a PUBLISH or a plain event without DTSTART is still dropped.
    for method in ["METHOD:REQUEST\r\n", "METHOD:PUBLISH\r\n", ""] {
        let ics = format!("BEGIN:VCALENDAR\r\n{method}BEGIN:VEVENT\r\nUID:x\r\nDTEND:20261203T093000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n");
        assert_eq!(invite::parse(ics.as_bytes()), Err(InviteError::NoEvent), "{method}");
    }
    // A REQUEST made by hand with no start is refused, not answered without DTSTART.
    let mut request = one("google-request.ics");
    request.start = None;
    assert_eq!(invite::reply(&request, "sam@example.org", Partstat::Accepted, 0, "-//x//EN"), Err(InviteError::BadValue));
}

const REQUESTS: [&str; 9] = [
    "google-request.ics",
    "google-update.ics",
    "google-weekly.ics",
    "outlook-request.ics",
    "outlook-allday.ics",
    "outlook-monthly.ics",
    "outlook-instance.ics",
    "apple-request.ics",
    "apple-floating.ics",
];

/// CRLF only, every line at most 75 octets.
fn check_wire(text: &str) {
    assert!(text.ends_with("\r\n"));
    for line in text.split("\r\n") {
        assert!(!line.contains('\n') && !line.contains('\r'), "{line:?}");
        assert!(line.len() <= 75, "{} octets: {line:?}", line.len());
    }
}

#[test]
fn replies() {
    // 2026-11-30 00:53:20Z.
    let now = 1_796_000_000_000;
    for name in REQUESTS {
        let inv = one(name);
        let me = inv.attendees.iter().find(|a| a.address == "sam@example.org").unwrap();
        for answer in [Partstat::Accepted, Partstat::Tentative, Partstat::Declined] {
            let text = invite::reply(&inv, "Sam@Example.org", answer.clone(), now, "-//Inbox//Inbox 1.0//EN").unwrap();
            check_wire(&text);
            assert!(text.starts_with("BEGIN:VCALENDAR\r\nPRODID:-//Inbox//Inbox 1.0//EN\r\nVERSION:2.0\r\n"), "{text}");
            assert!(text.contains("\r\nMETHOD:REPLY\r\n") && text.contains("\r\nDTSTAMP:20261130T005320Z\r\n"), "{text}");
            let back = invite::parse(text.as_bytes()).unwrap();
            assert_eq!(back.len(), 1, "{name}");
            let r = &back[0];
            assert_eq!((r.method.clone(), r.kind), (Some(Method::Reply), Kind::Reply), "{name}");
            assert_eq!((r.uid.as_str(), r.sequence), (inv.uid.as_str(), inv.sequence), "{name}");
            assert_eq!(r.recurrence_id, inv.recurrence_id, "{name}");
            assert_eq!(r.start, inv.start, "{name}");
            assert_eq!(r.summary, inv.summary, "{name}");
            assert_eq!(r.organizer, inv.organizer, "{name}");
            assert_eq!(r.attendees.len(), 1, "{name}");
            let a = &r.attendees[0];
            assert_eq!((a.address.as_str(), a.name.as_str(), &a.partstat), ("sam@example.org", me.name.as_str(), &answer), "{name}");
            assert_eq!(r.vtimezones, inv.vtimezones, "{name}");
        }
    }
    // A name with a quote and non-ASCII letters comes back as it was.
    let apple = one("apple-request.ics");
    let text = invite::reply(&apple, "mailto:zoe@example.se", Partstat::Accepted, now, "-//Inbox//EN").unwrap();
    check_wire(&text);
    assert_eq!(invite::parse(text.as_bytes()).unwrap()[0].attendees[0].name, "Zoë \"Zo\" Ångström");
    // RECURRENCE-ID is written with its TZID.
    let inst = one("outlook-instance.ics");
    let text = invite::reply(&inst, "sam@example.org", Partstat::Declined, now, "-//Inbox//EN").unwrap();
    assert!(text.contains("\r\nRECURRENCE-ID;TZID=W. Europe Standard Time:20270209T150000\r\n"), "{text}");
    assert!(text.contains("\r\nDTSTART;TZID=W. Europe Standard Time:20270209T160000\r\n"), "{text}");
    let allday = one("outlook-allday.ics");
    let text = invite::reply(&allday, "sam@example.org", Partstat::Accepted, now, "-//Inbox//EN").unwrap();
    assert!(text.contains("\r\nDTSTART;VALUE=DATE:20261224\r\n"), "{text}");
    assert!(text.contains("\r\nORGANIZER;CN=\"Doe, Jane\":mailto:jane.doe@contoso.com\r\n"), "{text}");
}

#[test]
fn replies_refused() {
    let now = 1_796_000_000_000;
    let inv = one("google-request.ics");
    let r = |inv: &Invitation, me: &str, p: Partstat| invite::reply(inv, me, p, now, "-//Inbox//EN");
    assert_eq!(r(&inv, "nobody@example.com", Partstat::Accepted), Err(InviteError::NotAttendee));
    assert_eq!(r(&inv, "", Partstat::Accepted), Err(InviteError::NotAttendee));
    assert_eq!(r(&inv, "sam@example.org", Partstat::NeedsAction), Err(InviteError::NotAnAnswer));
    let cancel = one("google-cancel.ics");
    assert_eq!(r(&cancel, "sam@example.org", Partstat::Accepted), Err(InviteError::NotRequest));
    let reply = one("google-reply.ics");
    assert_eq!(r(&reply, "priya@example.net", Partstat::Accepted), Err(InviteError::NotRequest));
    let plain = &invite::parse(&sample("plain-iana.ics")).unwrap()[0];
    assert_eq!(r(plain, "sam@example.org", Partstat::Accepted), Err(InviteError::NoOrganizer));
}

#[test]
fn recurrence_words() {
    let cases = [
        ("FREQ=DAILY", Some("Every day")),
        ("FREQ=DAILY;INTERVAL=2", Some("Every 2 days")),
        ("FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR", Some("Every weekday")),
        ("FREQ=WEEKLY;BYDAY=FR;INTERVAL=2", Some("Every 2 weeks on Friday")),
        ("FREQ=WEEKLY;BYDAY=WE,MO", Some("Every week on Monday and Wednesday")),
        ("FREQ=WEEKLY", Some("Every week on Thursday")),
        ("FREQ=MONTHLY;BYMONTHDAY=15", Some("Every month on day 15")),
        ("FREQ=MONTHLY;BYDAY=2TU", Some("Every month on the second Tuesday")),
        ("FREQ=MONTHLY;BYDAY=-1FR", Some("Every month on the last Friday")),
        ("FREQ=MONTHLY;BYDAY=TU;BYSETPOS=2", Some("Every month on the second Tuesday")),
        ("FREQ=YEARLY", Some("Every year")),
        ("FREQ=YEARLY;BYMONTH=12;BYMONTHDAY=3", Some("Every year")),
        ("FREQ=DAILY;COUNT=10", Some("Every day, 10 times")),
        ("FREQ=WEEKLY;BYDAY=MO;UNTIL=20270301", Some("Every week on Monday, until 2027-03-01")),
        ("FREQ=DAILY;INTERVAL=0;COUNT=999999999", None),
        ("FREQ=DAILY;BYHOUR=9,17", None),
        ("FREQ=MONTHLY;BYDAY=MO,TU", None),
        ("FREQ=HOURLY", None),
        ("FREQ=DAILY;COUNT=3;UNTIL=20270101", None),
    ];
    for (rule, expected) in cases {
        // Thursday 2026-12-03, in UTC.
        let ics = format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:x\r\nDTSTART:20261203T093000Z\r\nRRULE:{rule}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n");
        let inv = invite::parse(ics.as_bytes()).unwrap().remove(0);
        let r = inv.recurrence.unwrap();
        assert_eq!(r.rule, rule);
        assert_eq!(r.words.as_deref(), expected, "{rule}");
    }
}

// ---------------------------------------------------------------------------------------------
// Hostile input: Ok or Err, never a panic, each well under a second on a debug build.

fn timed(what: &str, bytes: &[u8]) -> Result<Vec<Invitation>, InviteError> {
    let t = Instant::now();
    let r = invite::parse(bytes);
    let took = t.elapsed();
    assert!(took < Duration::from_secs(1), "{what} took {took:?}");
    if let Ok(v) = &r {
        assert!(v.len() <= 64, "{what}");
        for inv in v {
            assert!(inv.attendees.len() <= 500 && inv.description.len() <= 4096, "{what}");
            if let Some(w) = &inv.start {
                let _shown = invite::local(w, -8 * 3600);
            }
            let _reply = invite::reply(inv, "sam@example.org", Partstat::Accepted, 0, "-//x//EN");
        }
    }
    r
}

#[test]
fn hostile_values() {
    let v = timed("hostile-values.ics", &sample("hostile-values.ics")).unwrap();
    let uids: Vec<&str> = v.iter().map(|i| i.uid.as_str()).collect();
    // Year 99999, month 13 and 30 February have no DTSTART that can be read.
    assert_eq!(uids, ["bogus-zone", "edge", "min"]);
    let bogus = &v[0];
    assert_eq!(bogus.sequence, 0);
    assert_eq!(bogus.recurrence.as_ref().unwrap().words, None);
    assert_eq!(start(bogus).zone.as_deref(), Some("Bogus"));
    // The last second of 9999 plus a week is out of range: no end.
    assert!(v[1].end.is_none());
    assert_eq!(v[1].recurrence.as_ref().unwrap().words, None);
    // An unterminated quote drops the line, an empty ORGANIZER is none, javascript: is no link.
    assert!(v[2].attendees.is_empty() && v[2].organizer.is_none() && v[2].url.is_none());
    assert!(v[2].end.is_none());
}

fn event(i: usize) -> String {
    format!("BEGIN:VEVENT\r\nUID:{i}\r\nDTSTART:20261203T093000Z\r\nEND:VEVENT\r\n")
}

#[test]
fn hostile_generated() {
    // Deeply nested BEGIN with no END.
    let nested = "BEGIN:VCALENDAR\r\n".to_string() + &"BEGIN:VEVENT\r\nDTSTART:20261203T093000Z\r\n".repeat(20_000);
    assert!(nested.len() <= 1024 * 1024);
    assert_eq!(timed("nested", nested.as_bytes()).err(), Some(InviteError::NoEvent));

    // 10,000 attendees: 500 kept.
    let mut many = String::from("BEGIN:VCALENDAR\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\nUID:a\r\nDTSTART:20261203T093000Z\r\nORGANIZER:mailto:o@example.com\r\n");
    for i in 0..10_000 {
        many.push_str(&format!("ATTENDEE;CN=\"Person {i}\";PARTSTAT=ACCEPTED:mailto:p{i}@example.com\r\n"));
    }
    many.push_str("END:VEVENT\r\nEND:VCALENDAR\r\n");
    assert!(many.len() <= 1024 * 1024);
    let v = timed("attendees", many.as_bytes()).unwrap();
    assert_eq!(v[0].attendees.len(), 500);

    // Over 1 MiB.
    let big = format!("BEGIN:VCALENDAR\r\n{}\r\nEND:VCALENDAR\r\n", "X-PAD:".to_string() + &"a".repeat(2 * 1024 * 1024));
    assert_eq!(timed("2 MB", big.as_bytes()).err(), Some(InviteError::TooLarge));

    // One line over 64 KiB is dropped; the rest of the event stays.
    let long = format!(
        "BEGIN:VEVENT\r\nUID:l\r\nDTSTART:20261203T093000Z\r\nDESCRIPTION:{}\r\nSUMMARY:kept\r\nEND:VEVENT\r\n",
        "\r\n x".repeat(70_000)
    );
    let v = timed("long line", long.as_bytes()).unwrap();
    assert_eq!((v[0].description.as_str(), v[0].summary.as_str()), ("", "kept"));

    // BEGIN:VEVENT 1,000 times: 64 kept.
    let thousand = "BEGIN:VCALENDAR\r\n".to_string() + &(0..1000).map(event).collect::<String>() + "END:VCALENDAR\r\n";
    assert_eq!(timed("1000 events", thousand.as_bytes()).unwrap().len(), 64);

    // NUL bytes and invalid UTF-8 everywhere.
    let good = sample("google-request.ics");
    let mut nul = Vec::new();
    let mut junk = Vec::new();
    for (i, b) in good.iter().enumerate() {
        nul.push(*b);
        junk.push(*b);
        if i % 7 == 0 {
            nul.push(0);
        }
        if i % 5 == 0 {
            junk.extend_from_slice(&[0xC3, 0xFF, 0xE2, 0x82]);
        }
    }
    let _parsed = timed("nul", &nul);
    let _parsed = timed("utf-8", &junk);
    let all_junk: Vec<u8> = (0..200_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    let _parsed = timed("random bytes", &all_junk);

    // A thousand distinct unknown zones and 64 zones of 256 observances each.
    let mut zones = String::from("BEGIN:VCALENDAR\r\n");
    for z in 0..64 {
        zones.push_str(&format!("BEGIN:VTIMEZONE\r\nTZID:Z{z}\r\n"));
        for k in 0..300 {
            zones.push_str(&format!(
                "BEGIN:DAYLIGHT\r\nDTSTART:19{:02}0301T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nRRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3\r\nRDATE:20260329T020000,20270328T020000\r\nEND:DAYLIGHT\r\n",
                k % 100
            ));
        }
        zones.push_str("END:VTIMEZONE\r\n");
        if zones.len() > 900_000 {
            break;
        }
    }
    for i in 0..64 {
        zones.push_str(&format!("BEGIN:VEVENT\r\nUID:{i}\r\nDTSTART;TZID=Z{i}:20261203T093000\r\nDTEND;TZID=Unknown/Zone{i}:20261203T103000\r\nRECURRENCE-ID;TZID=Z0:20261203T093000\r\nEND:VEVENT\r\n"));
    }
    zones.push_str("END:VCALENDAR\r\n");
    let _parsed = timed("zones", zones.as_bytes());
}

/// xorshift64: small, seeded, no dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

#[test]
fn mutations_never_panic() {
    let names = [
        "google-request.ics",
        "google-update.ics",
        "google-cancel.ics",
        "google-reply.ics",
        "google-weekly.ics",
        "outlook-request.ics",
        "outlook-allday.ics",
        "outlook-monthly.ics",
        "outlook-instance.ics",
        "apple-request.ics",
        "apple-floating.ics",
        "plain-iana.ics",
        "cancel-no-start.ics",
        "reply-no-start.ics",
    ];
    let samples: Vec<Vec<u8>> = names.iter().map(|n| sample(n)).collect();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for round in 0..5_000 {
        let mut b = samples[round % samples.len()].clone();
        for _ in 0..1 + rng.below(4) {
            match rng.below(5) {
                // Flip a byte to anything.
                0 => {
                    let i = rng.below(b.len());
                    if let Some(x) = b.get_mut(i) {
                        *x = rng.next() as u8;
                    }
                }
                // Truncate.
                1 => b.truncate(rng.below(b.len() + 1)),
                // Duplicate or delete a line.
                2 | 3 => {
                    let lines: Vec<&[u8]> = b.split_inclusive(|c| *c == b'\n').collect();
                    let k = rng.below(lines.len());
                    let mut out = Vec::with_capacity(b.len() + 128);
                    for (i, l) in lines.iter().enumerate() {
                        if i == k && rng.below(2) == 0 {
                            continue;
                        }
                        out.extend_from_slice(l);
                        if i == k {
                            out.extend_from_slice(l);
                        }
                    }
                    b = out;
                }
                // Insert a structural byte (separator, quote, fold, digit).
                _ => {
                    let i = rng.below(b.len() + 1);
                    let set = b";:,\"\\\n \r0-+TZ=";
                    let c = set[rng.below(set.len())];
                    b.insert(i.min(b.len()), c);
                }
            }
        }
        if let Ok(v) = timed("mutation", &b) {
            for inv in &v {
                for me in inv.attendees.iter().map(|a| a.address.as_str()) {
                    if let Ok(text) = invite::reply(inv, me, Partstat::Tentative, 1_796_000_000_000, "-//x//EN") {
                        check_wire(&text);
                        assert!(invite::parse(text.as_bytes()).is_ok(), "round {round}: {text}");
                    }
                }
            }
        }
    }
}
