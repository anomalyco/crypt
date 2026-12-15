//! Named groups of inboxes, local to this profile. A group is a virtual mailbox,
//! so the reader, search, splits and bulk actions share the same membership.

use super::*;
use inbox_api::{InboxSpace, SPACE_SCOPE};
use inbox_core::Group;

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    New,
    Edit(String),
    Toggle(String),
    Save,
    Remove,
    Confirm,
    Cancel,
}

pub(super) struct Editor {
    original: Option<String>,
    accounts: Vec<String>,
    removing: bool,
}

impl Mail {
    pub fn spaces(&self) -> &[InboxSpace] {
        &self.spaces
    }

    pub fn restore_spaces(&mut self, spaces: Vec<InboxSpace>) {
        self.spaces = spaces;
        self.refresh_spaces();
    }

    /// An account can disappear while this window is open. Never turn an empty
    /// group into All inboxes or show a departed account's cached count.
    pub(super) fn refresh_spaces(&mut self) {
        self.dir.unified.retain(|b| !b.id.starts_with(SPACE_SCOPE));
        let Some(inbox) = self.dir.unified.iter().find(|b| b.id == "@inboxes").cloned() else { return };
        let mut boxes = Vec::new();
        for group in &self.spaces {
            let mut count = inbox_api::Count::default();
            let mut any = false;
            for a in &self.dir.accounts {
                if group.accounts.contains(&a.info.id) && let Some(b) = self.dir.inbox_of(&a.info.id) {
                    count.total += b.count.total;
                    count.unread += b.count.unread;
                    any = true;
                }
            }
            if !any { continue }
            let Ok(json) = serde_json::to_string(group) else { continue };
            boxes.push(inbox_api::BoxInfo {
                id: format!("{SPACE_SCOPE}{json}"), name: group.name.clone(), leaf: group.name.clone(),
                count, provider: None, ..inbox.clone()
            });
        }
        // Keep spaces beside All inboxes, above the filing destinations.
        self.dir.unified.splice(1..1, boxes);
    }

    pub(crate) fn space_for(&self, scope: &MailScope) -> Option<&InboxSpace> {
        let MailScope::Mailbox(id) = scope else { return None };
        if !id.as_str().starts_with(SPACE_SCOPE) { return None }
        let name = &self.dir.mailbox(id)?.name;
        self.spaces.iter().find(|g| g.name == *name)
    }

    pub fn editing_space(&self) -> bool {
        self.space_editor.is_some()
    }

    fn space_name(&self) -> &str {
        self.command_query().strip_prefix(self.command_verb()).unwrap_or_default().trim()
    }

    pub fn space_prompt(&self) -> Option<&'static str> {
        let edit = self.space_editor.as_ref()?;
        if edit.removing { return Some("Remove this space?") }
        let name = self.space_name();
        if name.chars().count() > 48 { return Some("Use up to 48 characters") }
        if self.spaces.iter().any(|g| Some(&g.name) != edit.original.as_ref() && g.name.to_lowercase() == name.to_lowercase()) {
            return Some("That space name is taken");
        }
        if edit.accounts.len() < 2 { return Some("Choose at least two inboxes") }
        if name.is_empty() { return Some("Name this space") }
        None
    }

    pub(super) fn space_choices(&self) -> Vec<Command> {
        let Some(edit) = self.space_editor.as_ref() else { return vec![] };
        let choice = |label, act, checked| Command {
            group: Group::Settings, label, event: Event::Space(act), keys: vec![], chord: None, checked,
        };
        if edit.removing {
            return vec![choice("Keep space".into(), Act::Cancel, None), choice("Remove space".into(), Act::Confirm, None)];
        }
        let mut rows = Vec::new();
        for a in self.find_accounts().filter(|a| self.dir.inbox_of(&a.info.id).is_some()) {
            let label = match a.info.address.as_ref().filter(|s| !s.eq_ignore_ascii_case(&a.info.name)) {
                Some(address) => format!("{} · {address}", a.info.name),
                None => a.info.name.clone(),
            };
            rows.push(choice(label, Act::Toggle(a.info.id.clone()), Some(edit.accounts.contains(&a.info.id))));
        }
        if self.space_prompt().is_none() {
            let label = if edit.original.is_some() { "Save changes" } else { "Create space" };
            rows.push(choice(label.into(), Act::Save, None));
        }
        if edit.original.is_some() {
            rows.push(choice("Remove space…".into(), Act::Remove, None));
        }
        rows
    }

    pub(super) fn space_event(&mut self, act: Act, now: f64) -> Effects {
        let mut fx = vec![];
        match act {
            Act::New | Act::Edit(_) => {
                let existing = match act {
                    Act::Edit(name) => {
                        let Some(group) = self.spaces.iter().find(|g| g.name == name) else { return fx };
                        Some(group.clone())
                    }
                    _ => None,
                };
                let verb = if existing.is_some() { "Edit space " } else { "New space " };
                let original = existing.as_ref().map(|g| g.name.clone());
                let name = original.clone().unwrap_or_default();
                let mut accounts = existing.map(|g| g.accounts).unwrap_or_default();
                accounts.retain(|a| self.dir.inbox_of(a).is_some());
                self.space_editor = Some(Editor { original, accounts, removing: false });
                self.command_verb = verb.into();
                self.set_overlay(Overlay::Commands { query: format!("{verb}{name}"), active: 0 });
                fx.push(Effect::SetQuery(name));
                fx.push(Effect::Focus(FocusTarget::Commands));
            }
            Act::Toggle(id) => {
                if self.dir.inbox_of(&id).is_none() { return fx }
                let Some(edit) = self.space_editor.as_mut() else { return fx };
                if edit.accounts.contains(&id) {
                    edit.accounts.retain(|a| *a != id);
                } else {
                    edit.accounts.push(id);
                }
                self.revs.overlay += 1;
            }
            Act::Remove | Act::Cancel => {
                let Some(edit) = self.space_editor.as_mut() else { return fx };
                edit.removing = act == Act::Remove;
                if let Overlay::Commands { active, .. } = &mut self.overlay { *active = 0 }
                self.revs.overlay += 1;
            }
            Act::Save | Act::Confirm => {
                if act == Act::Save && self.space_prompt().is_some() { return fx }
                let Some(edit) = self.space_editor.as_ref() else { return fx };
                if edit.removing != (act == Act::Confirm) { return fx }
                let current = self.space_for(&self.route.scope).map(|g| &g.name);
                let open = edit.original.is_none() || current == edit.original.as_ref();
                let at = self.spaces.iter().position(|g| Some(&g.name) == edit.original.as_ref());
                let mut name = None;
                if edit.removing {
                    let Some(at) = at else { return fx };
                    self.spaces.remove(at);
                } else {
                    let mut accounts = edit.accounts.clone();
                    accounts.retain(|a| self.dir.inbox_of(a).is_some());
                    accounts.sort();
                    accounts.dedup();
                    if accounts.len() < 2 { return fx }
                    let group = InboxSpace { name: self.space_name().to_owned(), accounts };
                    name = Some(group.name.clone());
                    match at {
                        Some(at) => self.spaces[at] = group,
                        None => self.spaces.push(group),
                    }
                }
                self.set_overlay(Overlay::None);
                self.refresh_spaces();
                self.revs.dir += 1;
                fx.push(Effect::SavePanes);
                if open {
                    let scope = self.dir.unified.iter()
                        .find(|b| b.id.starts_with(SPACE_SCOPE) && Some(&b.name) == name.as_ref())
                        .map_or(MailScope::Inboxes, |b| MailScope::Mailbox(m::MailboxId::new(b.id.clone())));
                    fx.extend(self.step_inner(Event::SetScope(scope), now));
                }
                fx.push(Effect::Focus(FocusTarget::List));
            }
        }
        fx
    }
}
