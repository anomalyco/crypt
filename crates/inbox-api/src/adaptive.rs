//! On-device adaptive sender triage signals and explainable recommendations.
//! Pure deterministic statistics over local interactive behavior — zero LLMs, zero cloud.
use crate::SenderChoiceKind;
use crate::mail::Unsubscribe;
use serde::{Deserialize, Serialize};

/// Interactive user behavioral signal kinds recorded locally per sender.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BehaviorSignal {
    Opened,
    Replied,
    ArchivedUnopened,
    DeletedUnopened,
    StarredOrPinned,
    MovedSplit,
}

/// Recommendation category produced by the on-device adaptive ranker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecommendationKind {
    DemoteToFeed,
    DemoteToOther,
    UnsubscribeCandidate,
    PromoteToImportant,
}

impl RecommendationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DemoteToFeed => "demote_to_feed",
            Self::DemoteToOther => "demote_to_other",
            Self::UnsubscribeCandidate => "unsubscribe_candidate",
            Self::PromoteToImportant => "promote_to_important",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "demote_to_feed" => Some(Self::DemoteToFeed),
            "demote_to_other" => Some(Self::DemoteToOther),
            "unsubscribe_candidate" => Some(Self::UnsubscribeCandidate),
            "promote_to_important" => Some(Self::PromoteToImportant),
            _ => None,
        }
    }
}

/// Action a user or organize-tier agent may apply to a recommendation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecommendationAction {
    MoveToFeed,
    MoveToOther,
    MoveToImportant,
    /// A separate, confirmed unsubscribe through the message, never a split change.
    Unsubscribe,
    Keep,
}

/// Learned engagement stats for one `(account, sender)` pair.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SenderInsight {
    pub account: String,
    pub sender: String,
    pub domain: String,
    pub name: String,
    /// Current default split ("important", "feed", or "other") when recent mail exists.
    pub current_split: Option<String>,
    /// Explicit sender override stored in `sender_choice`, if any.
    pub choice: Option<SenderChoiceKind>,
    pub opened: u32,
    pub replied: u32,
    pub archived_unopened: u32,
    pub deleted_unopened: u32,
    pub starred_or_pinned: u32,
    pub moved_split: u32,
    /// Time-decayed Beta-Binomial engagement probability in [0, 1].
    pub p_engage: f64,
    /// Effective time-decayed sample count (`pos_weight + neg_weight`).
    pub effective_samples: f64,
    /// Sample-size confidence in [0, 1).
    pub confidence: f64,
    /// Whether non-freemail domain statistics contributed to the prior.
    pub domain_fallback_used: bool,
    pub last_event_ms: i64,
    /// Transparent plain-English explanation of the learned score.
    pub why: String,
}

/// One actionable, explainable, dismissible triage recommendation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recommendation {
    /// Deterministic recommendation id: `<kind>|<account>|<sender>`.
    pub id: String,
    pub account: String,
    pub sender: String,
    pub name: String,
    pub kind: RecommendationKind,
    /// Split where this sender's mail currently lands ("important", "feed", or "other").
    pub current_split: String,
    /// Recommended destination split. Unsubscribing leaves the current split alone.
    pub suggested_split: String,
    /// Plain-English explanation citing exact behavioral counts.
    pub reason: String,
    /// Actions applicable to this recommendation, ordered by relevance.
    pub actions: Vec<RecommendationAction>,
    pub p_engage: f64,
    pub confidence: f64,
    pub opened: u32,
    pub replied: u32,
    pub archived_unopened: u32,
    pub deleted_unopened: u32,
    pub starred_or_pinned: u32,
    pub last_event_ms: i64,
    /// Newest unsubscribable message from this sender, if `List-Unsubscribe` exists:
    /// `(message_id, conversation_id, Unsubscribe)`.
    pub unsubscribe: Option<(String, String, Unsubscribe)>,
}

/// Build the canonical recommendation identifier.
pub fn recommendation_id(kind: RecommendationKind, account: &str, sender: &str) -> String {
    format!("{}|{}|{}", kind.as_str(), account, sender.trim().to_ascii_lowercase())
}

/// Parse a canonical recommendation identifier into `(kind, account, sender)`.
pub fn parse_recommendation_id(id: &str) -> Option<(RecommendationKind, &str, &str)> {
    let mut parts = id.splitn(3, '|');
    let kind = RecommendationKind::parse(parts.next()?)?;
    let account = parts.next()?.trim();
    let sender = parts.next()?.trim();
    if account.is_empty() || sender.is_empty() {
        return None;
    }
    Some((kind, account, sender))
}