//! The local agenda: dates learned from this account's mail and reminders.
use crate::Key;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Agenda {
    pub items: Vec<AgendaItem>,
    /// Only headers are here. Reading these is a separate, explicit action.
    pub pending: Vec<(Key, String)>,
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgendaItem {
    pub key: Key,
    /// The exact invitation. Reminders open the conversation instead.
    pub message: Option<String>,
    pub title: String,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub all_day: bool,
    /// Opaque identity of a personal calendar copy, never the invitation's UID.
    #[serde(default)]
    pub calendar_id: String,
    /// Original date-only start and exclusive end at UTC midnight. The reader
    /// may be in a different time zone from the engine that resolved start_ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dates: Option<(i64, Option<i64>)>,
    pub kind: AgendaKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgendaKind {
    Event { location: String, recurring: bool, tentative: bool },
    Reminder,
    FollowUp,
    /// A due date is a calendar day, independent of the current time zone.
    Task { revision: i64, due: String },
}

/// A personal snapshot of these occurrences. Calendar apps that ignore VTODO
/// can still show due dates and reminders without blocking availability.
/// No scheduling method, organizer, guests, alarms or recurrence instructions.
pub fn agenda_icalendar(items: &[AgendaItem], now_ms: i64) -> Result<String, inbox_mail::invite::InviteError> {
    use inbox_mail::invite::{InviteError, calendar_time, escape, fold};
    if items.is_empty() {
        return Err(InviteError::NoEvent);
    }
    let stamp = calendar_time(now_ms, false)?;
    let mut out = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Anomaly//Crypt Agenda//EN\r\n");
    for item in items {
        if item.calendar_id.len() != 64 || !item.calendar_id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(InviteError::BadValue);
        }
        out.push_str("BEGIN:VEVENT\r\n");
        fold(&format!("UID:{}@agenda.crypt", item.calendar_id), &mut out);
        fold(&format!("DTSTAMP:{stamp}"), &mut out);
        let (start, end) = if item.all_day {
            item.dates.ok_or(InviteError::BadValue)?
        } else {
            (item.start_ms, item.end_ms)
        };
        let value = if item.all_day { ";VALUE=DATE" } else { "" };
        fold(&format!("DTSTART{value}:{}", calendar_time(start, item.all_day)?), &mut out);
        if let Some(end) = end.filter(|t| *t > start) {
            fold(&format!("DTEND{value}:{}", calendar_time(end, item.all_day)?), &mut out);
        }
        let prefix = match &item.kind {
            AgendaKind::Event { location, tentative, .. } => {
                if !location.is_empty() {
                    fold(&format!("LOCATION:{}", escape(location)), &mut out);
                }
                if *tentative {
                    out.push_str("STATUS:TENTATIVE\r\n");
                }
                ""
            }
            AgendaKind::Reminder => "Reminder: ",
            AgendaKind::FollowUp => "Follow up: ",
            AgendaKind::Task { .. } => "Task: ",
        };
        if !prefix.is_empty() {
            out.push_str("TRANSP:TRANSPARENT\r\n");
        }
        let title = if item.title.trim().is_empty() { "(No subject)" } else { &item.title };
        fold(&format!("SUMMARY:{prefix}{}", escape(title)), &mut out);
        out.push_str("END:VEVENT\r\n");
    }
    out.push_str("END:VCALENDAR\r\n");
    Ok(out)
}

/// One open task per conversation. Each edit gets a fresh revision so a stale
/// completion or undo can't replace newer work in another window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailTask {
    pub revision: i64,
    pub title: String,
    /// Local calendar date, YYYY-MM-DD.
    pub due: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskRow {
    pub key: Key,
    pub task: MailTask,
}
