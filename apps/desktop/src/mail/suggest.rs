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
            .filter(|r| !self.suggest.gone.iter().any(|id| id == &r.id))
            .collect()
    }

    pub fn suggest_at(&self) -> usize {
        self.suggest.at
    }

    pub fn suggest_way(&self, r: &Recommendation) -> Option<UnsubWay> {
        let (message, _, u) = r.unsubscribe.as_ref()?;
        self.unsub_way(&r.account, message, u)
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
        if !matches!(self.route.scope, MailScope::Inboxes)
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
            let dest = match first.suggested_split.as_str() {
                "feed" => "Feed",
                "other" => "Other",
                _ => "Important",
            };
            vec![
                format!("Move {} to {dest}?", first.name),
                "1 triage suggestion".to_owned(),
            ]
        } else {
            vec![format!("{} suggestions ready", super::dir::grouped(items.len()))]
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
                if !matches!(self.route.scope, MailScope::Inboxes) {
                    fx.extend(self.step(Event::SetScope(MailScope::Inboxes), now));
                }
                self.suggest.route = Some(self.route.clone());
                self.suggest.at = 0;
                self.suggest.gone.clear();
                self.suggest_refresh();
            }
            Act::Close => self.suggest.route = None,
            Act::Move(d) => {
                let n = self.suggestions().len();
                if n > 0 {
                    self.suggest.at =
                        (self.suggest.at as i64 + i64::from(d)).clamp(0, n as i64 - 1) as usize;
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
                if let Some(sender) = self
                    .suggestions()
                    .get(self.suggest.at)
                    .map(|r| r.sender.clone())
                {
                    self.suggest.route = None;
                    fx.extend(self.step(Event::FindWith(format!("from:{sender}")), now));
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
            match (self.suggest_way(&rec), &rec.unsubscribe) {
                (Some(way), Some((message, _, _))) => {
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
        now: f64,
    ) -> Effects {
        let mut fx = Effects::new();
        let Some(rec) = self
            .suggestions()
            .into_iter()
            .find(|r| r.unsubscribe.as_ref().is_some_and(|(m, _, _)| m == id))
            .cloned()
        else {
            return fx;
        };
        let (Some(way), Some((message, conversation, _))) =
            (self.suggest_way(&rec), rec.unsubscribe.clone())
        else {
            return fx;
        };
        let key = Key::new(rec.account.clone(), conversation);
        match way {
            UnsubWay::Page(url) => fx.push(Effect::OpenUrl(url)),
            UnsubWay::Agent(url) if page_instead => fx.push(Effect::OpenUrl(url)),
            UnsubWay::Agent(_) => {
                self.unsub.insert(message.clone(), UnsubState::Sending);
                self.unsub_asks.push(Req::Unsubscribe {
                    key,
                    message,
                    how: inbox_api::UnsubscribeHow::Agent,
                });
            }
            UnsubWay::OneClick => {
                self.unsub.insert(message.clone(), UnsubState::Sending);
                self.unsub_asks.push(Req::Unsubscribe {
                    key,
                    message,
                    how: inbox_api::UnsubscribeHow::OneClick,
                });
            }
            UnsubWay::Mail => {
                self.unsub.insert(message.clone(), UnsubState::Sending);
                self.unsub_asks.push(Req::Unsubscribe {
                    key,
                    message,
                    how: inbox_api::UnsubscribeHow::Mail,
                });
            }
        }
        self.unsub_asks.push(Req::ApplyRecommendation {
            id: rec.id.clone(),
            action: RecommendationAction::MoveToOther,
        });
        self.suggest.gone.push(rec.id);
        let left = self.suggestions().len();
        self.suggest.at = self.suggest.at.min(left.saturating_sub(1));
        if left == 0 {
            self.suggest.route = None;
        }
        self.show_notice_for(
            NoticeKind::Info,
            format!("Unsubscribed from {}. Future mail goes to Other.", rec.name),
            None,
            UndoRef::None,
            4.0,
            now,
            &mut fx,
        );
        self.revs.list += 1;
        fx
    }

    pub fn suggest_refresh(&mut self) {
        if self.suggest.asking {
            self.suggest.again = true;
        } else {
            self.suggest.asking = true;
            self.unsub_asks.push(Req::Recommendations);
        }
    }

    pub(super) fn suggest_changed(&mut self, list: bool) {
        if list {
            self.suggest_refresh();
        }
    }

    pub(super) fn suggest_answered(&mut self, answer: Option<Vec<Recommendation>>) {
        self.suggest.asking = false;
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