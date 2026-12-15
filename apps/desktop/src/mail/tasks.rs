//! Turn one conversation into an action for a calendar day. The command
//! field edits its title and the choices set its date; neither opens the mail.
use super::*;
use inbox_api::{AgendaKind, MailTask};
use inbox_core::Group;

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Edit,
    ChooseDay,
    Save(String),
    Complete(Key, MailTask),
}

#[derive(Clone, Debug)]
pub(super) struct Editor {
    key: Key,
    original: Option<MailTask>,
    subject: String,
    /// Set when the field has moved on to choosing a custom day.
    title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    key: Key,
    before: Option<MailTask>,
    after: Option<MailTask>,
}

impl Change {
    pub(crate) fn command(self) -> inbox_api::Command {
        let Self { key, before, after } = self;
        let revision = before.map(|v| v.revision);
        match after {
            Some(t) => inbox_api::Command::SetTask { key, title: t.title, due: t.due, revision },
            None => inbox_api::Command::CompleteTask { key, revision: revision.unwrap_or_default() },
        }
    }
}

fn iso(clock: &LocalClock, day: i64) -> String {
    let d = clock.civil(day);
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

fn date(clock: &LocalClock, name: &str) -> Option<i64> {
    if name.len() == 10 && name.as_bytes()[4] == b'-' {
        return Some(clock.resolve_wall(inbox_api::task_date(name)?));
    }
    clock.parse_when(name).map(|at| clock.start_of_day(at))
}

pub fn task_at(row: &inbox_api::AgendaItem) -> Option<MailTask> {
    let AgendaKind::Task { revision, due } = &row.kind else { return None };
    Some(MailTask { revision: *revision, title: row.title.clone(), due: due.clone() })
}

impl Mail {
    pub fn task_allowed(&self, key: &Key) -> bool {
        !self.picking() && !self.browsing() && *self.reply() == Reply::Closed
            && !self.in_spam(key) && !self.in_trash(key)
    }

    fn task_target(&self) -> Option<Editor> {
        if self.browsing() {
            let p = self.browse_place()?;
            let row = p.agenda.as_ref()?.page.items.get(p.at)?;
            return Some(Editor { key: row.key.clone(), original: Some(task_at(row)?), subject: row.title.clone(), title: None });
        }
        let Item::Thread(key) = self.cursor()? else { return None };
        if !self.task_allowed(&key) { return None; }
        let row = self.summary(&key)?;
        let subject = crate::words::subject(&row.facts.subject).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(240).collect();
        Some(Editor { key, original: row.task.clone(), subject, title: None })
    }

    pub fn task_placeholder(&self) -> Option<&str> {
        self.task_editor.as_ref().map(|e| if e.title.is_some() { "Friday or YYYY-MM-DD" } else { e.subject.as_str() })
    }

    pub(super) fn back_to_task_title(&mut self) -> Option<Effects> {
        let title = self.task_editor.as_mut()?.title.take()?;
        self.command_verb = "Task ".into();
        self.set_overlay(Overlay::Commands { query: format!("Task {title}"), active: 0 });
        Some(vec![Effect::SetQuery(title)])
    }

    fn task_input(&self) -> &str {
        self.command_query().strip_prefix(self.command_verb()).unwrap_or_default().trim()
    }

    fn task_title(&self, edit: &Editor) -> String {
        if let Some(title) = &edit.title { return title.clone(); }
        let input = self.task_input();
        if input.is_empty() { edit.subject.clone() } else { input.to_owned() }
    }

    pub fn task_problem(&self) -> Option<&'static str> {
        let edit = self.task_editor.as_ref()?;
        if edit.title.is_some() {
            if !self.task_input().is_empty() && date(self.clock(), self.task_input()).is_none() {
                return Some("Enter a weekday or a date in YYYY-MM-DD format.");
            }
        } else if self.task_input().chars().count() > 240 || self.task_input().contains(char::is_control) {
            return Some("Use one line of up to 240 characters.");
        }
        None
    }

    pub(super) fn task_choices(&self) -> Vec<Command> {
        let Some(edit) = &self.task_editor else { return vec![] };
        let clock = self.clock();
        let choice = |label, action| Command {
            group: Group::Conversation, label, event: Event::Task(action), keys: vec![], chord: None, checked: None,
        };
        if self.task_problem().is_some() { return vec![]; }
        let day = |at| {
            let due = iso(clock, at);
            let name = clock.due_label(&due);
            let label = if at == clock.at(0, 0, 0) || at == clock.at(1, 0, 0) {
                format!("{name} · {}", clock.day_month(at))
            } else {
                format!("{} · {name}", clock.render("EEEE", at))
            };
            choice(label, Act::Save(due))
        };
        if edit.title.is_some() && !self.task_input().is_empty() {
            return date(clock, self.task_input()).map(day).into_iter().collect();
        }
        let mut dates = Vec::new();
        if let Some(t) = &edit.original && let Some(at) = date(clock, &t.due) { dates.push(at); }
        for n in [0, 1, 7] {
            let at = clock.at(n, 0, 0);
            if !dates.contains(&at) { dates.push(at); }
        }
        let mut rows: Vec<_> = dates.into_iter().map(day).collect();
        if edit.title.is_none() {
            rows.push(choice("Choose date…".into(), Act::ChooseDay));
        }
        rows
    }

    pub(super) fn task_event(&mut self, act: Act, now: f64) -> Effects {
        let mut fx = vec![];
        let (verb, value) = match act {
            Act::Edit => {
                let Some(edit) = self.task_target() else { return self.target_gone(now) };
                let value = edit.original.as_ref().map(|t| t.title.clone()).unwrap_or_default();
                self.task_editor = Some(edit);
                ("Task ", value)
            }
            Act::ChooseDay => {
                let Some(mut edit) = self.task_editor.take() else { return fx };
                edit.title = Some(self.task_title(&edit));
                self.task_editor = Some(edit);
                ("Due ", String::new())
            }
            Act::Save(due) => {
                let Some(edit) = self.task_editor.take() else { return fx };
                let title = self.task_title(&edit);
                self.set_overlay(Overlay::None);
                if !edit.original.as_ref().is_some_and(|t| t.title == title && t.due == due) {
                    let after = Some(MailTask { revision: 0, title, due });
                    self.unsub_asks.push(Req::Task { change: Box::new(Change { key: edit.key, before: edit.original, after }), undo: false });
                }
                return fx;
            }
            Act::Complete(key, task) => {
                self.unsub_asks.push(Req::Task { change: Box::new(Change { key, before: Some(task), after: None }), undo: false });
                return fx;
            }
        };
        self.command_verb = verb.into();
        self.set_overlay(Overlay::Commands { query: format!("{verb}{value}"), active: 0 });
        fx.push(Effect::SetQuery(value));
        fx.push(Effect::Focus(FocusTarget::Commands));
        fx
    }

    pub(super) fn task_answer(&mut self, delta: Change, undo: bool, result: Result<Answer, Fault>, now: f64, fx: &mut Effects) {
        let Change { key, before, after } = delta;
        let Ok(Answer::Task(task)) = result else {
            let why = if matches!(result, Err(Fault::Invalid)) { "Task or conversation changed. Check Agenda." } else { "Couldn’t save the task." };
            self.show_notice(NoticeKind::Failed, why.to_owned(), None, UndoRef::None, now, fx);
            if self.in_agenda() { self.browse.refresh = true; }
            self.start_load(LoadKind::Buffer);
            return;
        };
        if let Some(row) = self.list.summary_mut(&key) { row.task.clone_from(&task); }
        if let Some(row) = self.reader.summary.as_mut().filter(|r| r.key == key) { row.task.clone_from(&task); }
        if let Some(row) = self.finder.as_mut().and_then(|f| f.hits.iter_mut().find(|h| h.row.key == key)) {
            row.row.task.clone_from(&task);
        }
        if self.in_agenda() { self.browse.refresh = true; }
        if let Some(f) = &mut self.finder && inbox_core::search_text::asks_for_tasks(&f.query) {
            f.stale = true;
            self.ask_find(None);
        }
        self.revs.list += 1;
        self.revs.reader += 1;
        let title = task.as_ref().or(before.as_ref()).map(|t| t.title.clone());
        let (label, action) = if undo {
            // A restored task has a fresh revision. Rebind only our preceding
            // undo for that exact task, never one for an edit by another client.
            if let (Some(restored), Some(old)) = (&task, &after) {
                for entry in self.history.iter_mut().rev() {
                    if let UndoRef::Task(edit) = &mut entry.undo && edit.key == key
                        && edit.before.as_ref().is_some_and(|t| t.revision == old.revision)
                    {
                        edit.before = Some(restored.clone());
                        break;
                    }
                }
            }
            ("Task change undone".into(), UndoRef::None)
        } else {
            let label = if let Some(t) = &task {
                format!("Task in Agenda · {}", self.clock().due_label(&t.due))
            } else { "Task completed".to_owned() };
            (label, UndoRef::Task(Box::new(Change { key, before: task, after: before })))
        };
        fx.extend(self.compose_own_notice(NoticeKind::Info, label, title, action, if undo { PLAIN_SECS } else { UNDO_SECS }, now));
    }
}
