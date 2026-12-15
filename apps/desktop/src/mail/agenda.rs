//! The agenda shares the browser's Back stack, list focus and open-message
//! behavior. Weeks start on the selected day, not at a fixed UTC offset.
use super::browse::{Place, Source};
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Export {
    Choose,
    Item,
    Shown,
}

#[derive(Clone, Debug, Default)]
pub struct Week {
    pub page: inbox_api::Agenda,
    pub first: i64,
    pub reading: bool,
    pub failed: bool,
    pub(super) reset: bool,
    revision: u64,
    queue: Vec<(Key, String)>,
}

impl Week {
    pub fn loadable<'a>(&'a self, mail: &'a Mail) -> impl Iterator<Item = &'a (Key, String)> {
        self.page.pending.iter().filter(|(key, _)| !mail.text_wont_come(&key.account)).take(12)
    }

    pub(super) fn unsent(&mut self, key: Key, message: String) {
        self.reading = false;
        self.queue.push((key, message));
    }
}

impl Mail {
    pub fn in_agenda(&self) -> bool {
        self.browse_place().is_some_and(|p| matches!(p.source, Source::Agenda { .. }))
    }

    /// Only export the week on screen, never the previous week's rows while
    /// paging, or an unfinished batch of invitations.
    pub fn agenda_selection(&self) -> Option<(&[inbox_api::AgendaItem], usize, i64)> {
        let p = self.browse_place()?;
        let week = p.agenda.as_ref()?;
        if !self.browsing() || p.busy || p.failed || p.want.is_some() || week.reset
            || week.reading || !week.queue.is_empty() || week.page.items.is_empty()
        {
            return None;
        }
        Some((&week.page.items, p.at, week.first))
    }

    pub(super) fn agenda_source(&self) -> (Source, String, String) {
        let space = self.space_for(&self.route.scope);
        let account = self.finder.as_ref().and_then(|f| f.account.as_deref())
            .or_else(|| self.dir.account_of(&self.route.scope).map(|a| a.info.id.as_str()));
        let accounts = self.find_accounts()
            .filter(|a| account.is_none_or(|id| id == a.info.id) && space.is_none_or(|s| s.accounts.contains(&a.info.id)))
            .map(|a| a.info.id.clone()).collect();
        let name = account.and_then(|id| self.dir.account(id)).map(|a| &a.info.name).or_else(|| space.map(|s| &s.name));
        let title = name.map_or_else(|| "Agenda".to_owned(), |name| format!("Agenda in {name}"));
        (Source::Agenda { accounts, start_ms: self.clock.at(0, 0, 0), end_ms: self.clock.at(7, 0, 0) }, title, "No tasks, invitations or reminders this week.".to_owned())
    }

    pub(super) fn agenda_week(&mut self, by: i32) {
        let Some(p) = &mut self.browse.place else { return };
        let Source::Agenda { start_ms, end_ms, .. } = &mut p.source else { return };
        let first = if by == 0 { self.clock.at(0, 0, 0) } else { self.clock.day_start(*start_ms, 7 * i64::from(by.signum())) };
        *start_ms = first;
        *end_ms = self.clock.day_start(first, 7);
        self.browse.round += 1;
        p.round = self.browse.round;
        p.busy = false;
        p.failed = false;
        p.want = Some(None);
        if let Some(week) = &mut p.agenda {
            week.reading = false;
            week.reset = true;
            week.queue.clear();
        }
        self.browse.rev += 1;
    }

    pub(super) fn agenda_landed(p: &mut Place, first: i64, page: inbox_api::Agenda, revision: u64) {
        let week = p.agenda.get_or_insert_with(Week::default);
        let cursor = week.page.items.get(p.at);
        // On refresh, the same meeting stays selected even if another item
        // arrives before it. A new week starts with its first item.
        p.at = if week.reset || week.first != first {
            0
        } else {
            cursor.and_then(|old| page.items.iter().position(|row| row == old ||
                (row.key == old.key && matches!((&row.kind, &old.kind),
                    (inbox_api::AgendaKind::Task { .. }, inbox_api::AgendaKind::Task { .. })))))
                .unwrap_or(p.at).min(page.items.len().saturating_sub(1))
        };
        p.total = page.items.len();
        p.capped = page.more;
        p.answered = true;
        week.reset = false;
        week.first = first;
        week.page = page;
        week.revision = revision;
    }

    /// Load only the small batch the person requested. The engine's normal
    /// invitation read doesn't mark the message read or send an RSVP.
    pub(super) fn load_invitations(&mut self) {
        let Some(p) = self.browse_place() else { return };
        let Some(week) = p.agenda.as_ref() else { return };
        if week.reading || !week.queue.is_empty() || p.busy || p.want.is_some() { return; }
        let mut queue: Vec<_> = week.loadable(self).cloned().collect();
        queue.reverse();
        if let Some(week) = self.browse.place.as_mut().and_then(|p| p.agenda.as_mut()) {
            week.failed = false;
            week.queue = queue;
        }
        self.browse.rev += 1;
    }

    pub(super) fn agenda_pump(&mut self, out: &mut Vec<Req>) {
        let Some(p) = &mut self.browse.place else { return };
        let Some(week) = &mut p.agenda else { return };
        if week.reading || p.busy || p.failed || p.want.is_some() { return; }
        if let Some((key, message)) = week.queue.pop() {
            week.reading = true;
            out.push(Req::AgendaInvitation { round: p.round, key, message });
        } else if week.revision != self.latest {
            self.browse.refresh = true;
        }
    }

    pub(super) fn agenda_read(&mut self, round: u64, ok: bool) {
        let Some(week) = self.browse.place.as_mut().filter(|p| p.round == round).and_then(|p| p.agenda.as_mut()) else { return };
        week.reading = false;
        week.failed |= !ok;
        if week.queue.is_empty() {
            self.browse.refresh = true;
        }
        self.browse.rev += 1;
        self.revs.list += 1;
    }
}
