//! On-device adaptive triage suggestions in the desktop app (zero LLMs):
//! quietly surfaces learned demote/promote suggestions in the inbox band and in a calm
//! list-place view reachable from ⌘K "Review suggestions".
use inbox_api::{Key, Recommendation, RecommendationAction, RecommendationKind};
use inbox_core::{Hotkey, Key as K, MailScope, Route};

use super::{Effect, Effects, Event, Mail, NoticeKind, Req, UndoRef, UnsubState, UnsubWay};

/// Actions for the Suggestions surface (`Event::Suggest`).
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Open,
    Close,
    Move(i32),
    At(usize),
    Point(usize, [f32; 2]),
    /// Apply the primary suggested action on the focused row.
    Primary,
    /// Apply a specific action on the focused row (or row `usize` via button press).
    Apply(RecommendationAction),
    ApplyAt(usize, RecommendationAction),
    Dismiss,
    DismissAt(usize),
    /// Show the focused sender's mail as a search.
    Show,
}

/// Suggestions state held by `Mail`.
#[derive(Clone, Debug, Default)]
pub struct Suggest {
    items: Vec<Recommendation>,
    asking: bool,
    again: bool,
    /// Active when opened on this route.
    route: Option<Route>,
    at: usize,
    /// Recommendation ids acted on or dismissed locally before the next refresh lands.
    gone: Vec<String>,
    point: Option<[f32; 2]>,
    /// Keep the confirmation tied to the sender, message and method shown.
    confirm: Option<(String, String, UnsubWay)>,
}

impl Mail {
    /// Suggestions view is currently on screen.
    pub fn suggesting(&self) -> bool {
        self.suggest.route.as_ref() == Some(&self.route)
            && self.finder.is_none()
            && self.browse_place().is_none()
            && self.open_key().is_none()
            && !self.composing_new()
    }

    /// Any sender-level list overlay (Cleanup, Screener, or Suggestions) is on screen.
    pub fn sender_overlay(&self) -> bool {
        self.cleaning() || self.screening() || self.suggesting()
    }

    /// Pending recommendations, minus those already acted on in this session.
    pub fn suggestions(&self) -> Vec<&Recommendation> {
        self.suggest
            .items
            .iter()
            .filter(|r| !self.suggest.gone.contains(&r.id))
            .filter(|r| self.find_accounts().any(|a| a.info.id == r.account))
            .filter(|r| r.kind != RecommendationKind::UnsubscribeCandidate
                || self.suggest_way(r).is_some()
                || self.suggest_sending(r))
            .collect()
    }

    pub fn suggest_at(&self) -> usize {
        self.suggest.at
    }

    pub fn suggest_way(&self, r: &Recommendation) -> Option<UnsubWay> {
        let (message, _, u) = r.unsubscribe.as_ref()?;
        if matches!(self.unsub.get(message), Some(UnsubState::Sending | UnsubState::Mailing(_) | UnsubState::Done)) {
            return None;
        }
        self.unsub_way(&r.account, message, u)
    }

    pub fn suggest_sending(&self, r: &Recommendation) -> bool {
        r.unsubscribe.as_ref().is_some_and(|(id, _, _)| self.unsub.get(id) == Some(&UnsubState::Sending))
    }

    fn suggestion_scope(&self) -> Option<String> {
        match &self.route.scope {
            MailScope::Mailbox(id) if id.as_str().starts_with(inbox_api::SPACE_SCOPE) => Some(id.as_str().to_owned()),
            scope => self.dir.account_of(scope).map(|a| a.info.id.clone()),
        }
    }

    fn suggestion_inbox(&self) -> bool {
        match &self.route.scope {
            MailScope::Inboxes => true,
            MailScope::Mailbox(id) => self.dir.mailbox(id).is_some_and(|b| super::dir::Role::of(&b.role) == super::dir::Role::Inbox),
            MailScope::Starred => false,
        }
    }

    pub(super) fn suggest_has(&self, message_id: &str) -> bool {
        self.suggesting()
            && self
                .suggestions()
                .iter()
                .any(|r| r.unsubscribe.as_ref().is_some_and(|(m, _, _)| m == message_id))
    }

    /// Calm one-line inbox band prompt when suggestions are ready (longest first, then compact).
    pub fn suggestions_line(&self) -> Option<(Vec<String>, String)> {
        if !self.suggestion_inbox() || self.band_scope() != &self.route.scope
            || self.sender_overlay()
            || self.finder.is_some()
            || self.open_key().is_some()
            || self.composing_new()
        {
            return None;
        }
        let items = self.suggestions();
        let first = items.first()?;
        let named = if items.len() == 1 {
            if first.kind == RecommendationKind::UnsubscribeCandidate {
                vec![format!("Unsubscribe from {}?", first.name), "Unsubscribe?".to_owned()]
            } else {
                let dest = match first.suggested_split.as_str() {
                    "feed" => "Feed",
                    "other" => "Other",
                    _ => "Important",
                };
                vec![format!("Move {} to {dest}?", first.name)]
            }
        } else if items.iter().all(|r| r.kind == RecommendationKind::UnsubscribeCandidate) {
            vec![format!("Unsubscribe from {} lists?", super::dir::grouped(items.len()))]
        } else {
            vec![format!("{} suggestions", super::dir::grouped(items.len()))]
        };
        let compact = if items.len() == 1 {
            "1 suggestion".to_owned()
        } else {
            format!("{} suggestions", super::dir::grouped(items.len()))
        };
        Some((named, compact))
    }

    pub(super) fn suggest_key(&self, key: Hotkey) -> Option<Event> {
        let act = match key {
            Hotkey { key: K::Escape, .. } => Act::Close,
            Hotkey { key: K::Down | K::Char('j'), primary: false, shift: false } => Act::Move(1),
            Hotkey { key: K::Up | K::Char('k'), primary: false, shift: false } => Act::Move(-1),
            Hotkey { key: K::Enter, primary: false, shift: false } => Act::Primary,
            Hotkey { key: K::Char('f'), primary: false, shift: false } => {
                Act::Apply(RecommendationAction::MoveToFeed)
            }
            Hotkey { key: K::Char('o'), primary: false, shift: false } => {
                Act::Apply(RecommendationAction::MoveToOther)
            }
            Hotkey { key: K::Char('i'), primary: false, shift: false } => {
                Act::Apply(RecommendationAction::MoveToImportant)
            }
            Hotkey { key: K::Char('u'), primary: false, shift: false } => {
                Act::Apply(RecommendationAction::Unsubscribe)
            }
            Hotkey { key: K::Char('d') | K::Char('x'), primary: false, shift: false } => {
                Act::Dismiss
            }
            Hotkey { key: K::Char('v'), primary: false, shift: false } => Act::Show,
            _ => return None,
        };
        Some(Event::Suggest(act))
    }

    pub(super) fn suggest_step(&mut self, act: Act, now: f64) -> Effects {
        let mut fx = Effects::new();
        match act {
            Act::Open => {
                self.browse_leave();
                let searched = self.finder.as_ref().and_then(|f| f.account.clone());
                if self.finder.is_some() {
                    self.close_finder(&mut fx);
                }
                if searched.is_some() || !self.suggestion_inbox() {
                    let account = searched.or_else(|| self.dir.account_of(&self.route.scope).map(|a| a.info.id.clone()));
                    let inbox = account.as_deref().and_then(|a| self.dir.inbox_of(a))
                        .and_then(|b| self.scope_of_place(&b.id)).unwrap_or(MailScope::Inboxes);
                    fx.extend(self.step(Event::SetScope(inbox), now));
                }
                if self.open_key().is_some() {
                    self.set_selection(super::Selection::Empty);
                }
                self.suggest.confirm = None;
                self.suggest.route = Some(self.route.clone());
                self.suggest.at = 0;
                self.suggest_refresh();
            }
            Act::Close => {
                self.suggest.route = None;
                self.suggest.confirm = None;
            }
            Act::Move(d) => {
                let n = self.suggestions().len();
                if n > 0 {
                    self.suggest.at =
                        (self.suggest.at as i64 + i64::from(d)).clamp(0, n as i64 - 1) as usize;
                    fx.push(Effect::RevealKey(format!("suggest-row-{}", self.suggest.at), 0.5));
                }
            }
            Act::At(n) => self.suggest.at = n,
            Act::Point(n, at) => {
                if self.suggest.point != Some(at) {
                    self.suggest.point = Some(at);
                    self.suggest.at = n;
                }
            }
            Act::Primary => {
                if let Some(rec) = self.suggestions().get(self.suggest.at).map(|r| (*r).clone())
                    && let Some(&action) = rec.actions.first()
                {
                    self.apply_suggestion(rec, action, now, &mut fx);
                }
            }
            Act::Apply(action) => {
                if let Some(rec) = self.suggestions().get(self.suggest.at).map(|r| (*r).clone())
                    && rec.actions.contains(&action)
                {
                    self.apply_suggestion(rec, action, now, &mut fx);
                }
            }
            Act::ApplyAt(n, action) => {
                self.suggest.at = n;
                if let Some(rec) = self.suggestions().get(n).map(|r| (*r).clone())
                    && rec.actions.contains(&action)
                {
                    self.apply_suggestion(rec, action, now, &mut fx);
                }
            }
            Act::Dismiss => {
                if let Some(rec) = self.suggestions().get(self.suggest.at).map(|r| (*r).clone()) {
                    self.dismiss_suggestion(rec, now, &mut fx);
                }
            }
            Act::DismissAt(n) => {
                self.suggest.at = n;
                if let Some(rec) = self.suggestions().get(n).map(|r| (*r).clone()) {
                    self.dismiss_suggestion(rec, now, &mut fx);
                }
            }
            Act::Show => {
                if let Some((sender, account)) = self.suggestions().get(self.suggest.at)
                    .map(|r| (r.sender.clone(), r.account.clone()))
                {
                    self.suggest.route = None;
                    fx.extend(self.step(Event::FindOpen, now));
                    if let Some(f) = &mut self.finder {
                        f.account = Some(account);
                    }
                    let query = format!("from:{} ", super::find::quote(&sender));
                    fx.push(Effect::SetFind(query.clone()));
                    self.find(query, &mut fx);
                }
            }
        }
        self.revs.list += 1;
        fx
    }

    fn apply_suggestion(
        &mut self,
        rec: Recommendation,
        action: RecommendationAction,
        now: f64,
        fx: &mut Effects,
    ) {
        if action == RecommendationAction::Unsubscribe {
            if self.suggest_sending(&rec) { return; }
            match (self.suggest_way(&rec), &rec.unsubscribe) {
                (Some(way), Some((message, _, _))) => {
                    self.suggest.confirm = Some((rec.id.clone(), message.clone(), way.clone()));
                    fx.push(Effect::ConfirmUnsubscribe(message.clone(), way));
                    return;
                }
                _ => {
                    self.show_notice_for(
                        NoticeKind::Info,
                        format!("{} has no unsubscribe link.", rec.name),
                        None,
                        UndoRef::None,
                        4.0,
                        now,
                        fx,
                    );
                    return;
                }
            }
        }
        self.unsub_asks.push(Req::ApplyRecommendation {
            id: rec.id.clone(),
            action,
        });
        self.suggest.gone.push(rec.id.clone());
        let left = self.suggestions().len();
        self.suggest.at = self.suggest.at.min(left.saturating_sub(1));
        if left == 0 {
            self.suggest.route = None;
        }
        let said = match action {
            RecommendationAction::MoveToFeed => {
                format!("Future mail from {} goes to Feed.", rec.name)
            }
            RecommendationAction::MoveToOther => {
                format!("Future mail from {} goes to Other.", rec.name)
            }
            RecommendationAction::MoveToImportant => {
                format!("Future mail from {} goes to Important.", rec.name)
            }
            RecommendationAction::Keep => {
                format!("{} stays in Important.", rec.name)
            }
            RecommendationAction::Unsubscribe => {
                format!("Unsubscribing from {}.", rec.name)
            }
        };
        self.show_notice_for(NoticeKind::Info, said, None, UndoRef::None, 4.0, now, fx);
    }

    fn dismiss_suggestion(&mut self, rec: Recommendation, now: f64, fx: &mut Effects) {
        self.unsub_asks
            .push(Req::DismissRecommendation { id: rec.id.clone() });
        self.suggest.gone.push(rec.id);
        let left = self.suggestions().len();
        self.suggest.at = self.suggest.at.min(left.saturating_sub(1));
        if left == 0 {
            self.suggest.route = None;
        }
        self.show_notice_for(
            NoticeKind::Info,
            format!("Dismissed suggestion for {}.", rec.name),
            None,
            UndoRef::None,
            4.0,
            now,
            fx,
        );
    }

    pub(super) fn suggest_unsubscribe_now(
        &mut self,
        id: &str,
        page_instead: bool,
    ) -> Effects {
        let mut fx = Effects::new();
        let Some((rec_id, target, confirmed)) = self.suggest.confirm.take() else { return fx };
        let Some(rec) = self.suggestions().into_iter().find(|r| r.id == rec_id).cloned() else { return fx };
        let Some((message, conversation, _)) = &rec.unsubscribe else { return fx };
        if message != id || target != id || self.suggest_way(&rec).as_ref() != Some(&confirmed) {
            return fx;
        }
        let how = match confirmed {
            UnsubWay::Page(url) => return vec![Effect::OpenUrl(url)],
            UnsubWay::Agent(url) if page_instead => return vec![Effect::OpenUrl(url)],
            UnsubWay::Agent(_) => {
                if !self.agent_unsub_ok() {
                    self.set_agent_unsub_ok(true);
                    fx.push(Effect::SavePanes);
                }
                inbox_api::UnsubscribeHow::Agent
            }
            UnsubWay::OneClick => inbox_api::UnsubscribeHow::OneClick,
            UnsubWay::Mail => inbox_api::UnsubscribeHow::Mail,
        };
        self.unsub.insert(message.clone(), UnsubState::Sending);
        self.unsub_asks.push(Req::Unsubscribe {
            key: Key::new(rec.account, conversation.clone()), message: message.clone(), how,
        });
        self.revs.list += 1;
        fx
    }

    pub(super) fn suggest_route_changed(&mut self, scope_changed: bool) {
        self.suggest.route = None;
        self.suggest.confirm = None;
        if scope_changed {
            self.suggest.items.clear();
            self.suggest_refresh();
        }
    }

    pub(super) fn suggest_failed(&mut self, id: &str) {
        self.suggest.gone.retain(|gone| gone != id);
        self.revs.list += 1;
    }

    pub fn suggest_refresh(&mut self) {
        if self.suggest.asking {
            self.suggest.again = true;
        } else {
            self.suggest.asking = true;
            self.unsub_asks.push(Req::Recommendations(self.suggestion_scope()));
        }
    }

    pub(super) fn suggest_changed(&mut self, list: bool) {
        if list {
            self.suggest_refresh();
        }
    }

    pub(super) fn suggest_answered(&mut self, scope: Option<String>, answer: Option<Vec<Recommendation>>) {
        self.suggest.asking = false;
        if scope != self.suggestion_scope() {
            self.suggest.again = false;
            self.suggest_refresh();
            return;
        }
        if std::mem::take(&mut self.suggest.again) {
            self.suggest_refresh();
        }
        if let Some(items) = answer {
            self.suggest
                .gone
                .retain(|id| items.iter().any(|r| &r.id == id));
            self.suggest.items = items;
            self.suggest.at = self
                .suggest
                .at
                .min(self.suggestions().len().saturating_sub(1));
            self.revs.list += 1;
        }
    }
}

pub fn kind_action_label(kind: RecommendationKind) -> &'static str {
    match kind {
        RecommendationKind::DemoteToFeed => "Move to Feed",
        RecommendationKind::DemoteToOther => "Move to Other",
        RecommendationKind::UnsubscribeCandidate => "Unsubscribe",
        RecommendationKind::PromoteToImportant => "Move to Important",
    }
}