//! Knowing your mail: a question asked of it from the command menu, and (later in this file) a
//! conversation's gist, the morning brief and who's waiting on whom. Local reads (the engine's
//! read pool) come first; a model only where the person connected OpenCode (Settings › OpenCode),
//! and only for what they asked. Nothing here changes mail.
use crate::*;
use serde::{Deserialize, Serialize};
/// The text rules every side reads mail by (inbox-core's), for the store and the engine.
pub use inbox_core::know_text as text;

/// A request of this kind (`Command::Know`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Know {
    /// A question about the person's mail, answered from the mail alone (the read pool): the
    /// passages found and the sentence that answers best. Answers `KnowAnswer::Asked`.
    Ask { question: String },
    /// That answer written by the model of the OpenCode server this one is connected to, from its
    /// question and passages alone (nothing else is read): answers it back with `answer`,
    /// `cites` and `written` set, or as it came without a connection or a good reply.
    Write { asked: Asked },
    /// The morning brief: what came in from people since `since_ms` and is still unread, what's
    /// on today (invitations, reminders coming back) and who's waiting on the person. Answers
    /// `KnowAnswer::Morning`.
    Morning {
        since_ms: i64,
        /// None means all visible accounts. An empty selection never expands to all.
        #[serde(default)]
        accounts: Option<Vec<String>>,
    },
    /// Words typed in search that found nothing and that the app's own rules couldn't read:
    /// rewritten as search's operators by the model of the OpenCode server this one is connected
    /// to, and checked here (only known operators, and only words that were typed). Answers
    /// `KnowAnswer::Interpreted`, with nothing when there's no connection or no good reading.
    Interpret { text: String },
}
impl Know {
    /// Only reads what is here (the read pool answers it): everything but a written answer.
    pub fn is_read(&self) -> bool {
        match self {
            Know::Ask { .. } => true,
            Know::Write { .. } => false,
            Know::Morning { .. } => true,
            Know::Interpret { .. } => false,
        }
    }
}

/// What a `Know` request answers (`Answer::Know`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum KnowAnswer {
    Asked(Asked),
    Morning(Morning),
    /// Words typed in search, and the search's own words for them when the model gave good ones.
    /// `read`: a model was asked (OpenCode is connected here).
    Interpreted { text: String, query: Option<String>, read: bool },
}

/// A question's answer, with the mail it comes from.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Asked {
    /// The question as asked.
    pub question: String,
    /// The conversations the answer is drawn from, best first (at most four), each with the
    /// passage of its message that was read.
    pub sources: Vec<Source>,
    /// One or two sentences that answer it: the model's (`written`) or the mail's own best
    /// sentence. None when nothing found answers it.
    pub answer: Option<String>,
    /// The sources the answer draws on, as indexes into `sources`, in the order it names them.
    pub cites: Vec<usize>,
    /// Written by the model, rather than a sentence of the mail.
    pub written: bool,
    /// A model could write it (OpenCode is connected here): ask again with `write`.
    pub can_write: bool,
}

/// One conversation an answer is drawn from.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    /// The conversation as rows show it.
    pub row: Summary,
    /// The message the passage is from.
    pub message: String,
    /// Who wrote that message (a name, clean).
    pub from: String,
    pub date_ms: i64,
    /// What was read of it: one to three sentences, at most about 600 characters.
    pub passage: String,
}

/// The morning brief, as the mail here has it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Morning {
    /// Conversations from people since last night, still unread, newest first (at most fifty:
    /// the app names three, one person once), and how many there are in all.
    pub overnight: Vec<Named>,
    pub overnight_total: usize,
    /// Today's all-day and upcoming invitations, soonest first (at most two).
    pub today: Vec<Named>,
    /// Reminders that come back today, soonest first (at most two).
    pub back: Vec<Named>,
    /// Today's follow-ups and open tasks (including overdue tasks), at most two of each.
    #[serde(default)]
    pub followups: Vec<Named>,
    #[serde(default)]
    pub tasks: Vec<Named>,
    /// Conversations someone's still waiting on the person to answer from before last night, newest
    /// first (at most fifty), and how many in all.
    pub waiting: Vec<Named>,
    pub waiting_total: usize,
}

/// One conversation the brief names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Named {
    pub key: Key,
    /// Who (a clean name; the person's first name is the app's to take), or an event's title.
    pub who: String,
    pub subject: String,
    /// When it came, starts or comes back (UTC ms).
    pub at_ms: i64,
    #[serde(default)]
    pub all_day: bool,
}

impl Morning {
    fn sections(&self) -> [(&'static str, &[Named]); 6] {
        [
            ("Unread since last night", &self.overnight),
            ("Waiting for your reply", &self.waiting),
            ("Tasks due", &self.tasks),
            ("Today", &self.today),
            ("Reminders", &self.back),
            ("Follow-ups", &self.followups),
        ]
    }

    pub fn items(&self) -> impl Iterator<Item = &Named> {
        self.sections().into_iter().flat_map(|(_, list)| list)
    }

    /// The desktop clipboard and agents share the same local links. Titles and
    /// display names come from mail: keep them on one line, inside the label.
    pub fn markdown(&self, clock: &LocalClock, visible: impl Fn(&Key) -> bool) -> String {
        fn label(text: &str) -> String {
            let mut out = String::new();
            let mut space = false;
            for c in text.chars().take(240) {
                if c.is_whitespace() {
                    space = !out.is_empty();
                    continue;
                }
                if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
                    continue;
                }
                if space {
                    out.push(' ');
                    space = false;
                }
                if "\\`*_[]<>!|~&".contains(c) {
                    out.push('\\');
                }
                out.push(c);
            }
            out
        }

        let mut out = format!("# Morning brief · {}\n", clock.long_date(clock.now_ms));
        let mut any = false;
        for (heading, list) in self.sections() {
            let mut first = true;
            for item in list.iter().filter(|n| visible(&n.key)) {
                let Some(link) = item.key.mail_link(None) else { continue };
                if first {
                    out.push_str(&format!("\n## {heading}\n\n"));
                    first = false;
                    any = true;
                }
                let mut title = label(&item.subject);
                if title.is_empty() {
                    title.push_str("(No subject)");
                }
                let who = label(&item.who);
                let when = if item.at_ms < clock.at(0, 0, 0) {
                    clock.day_month(item.at_ms)
                } else if item.all_day {
                    String::new()
                } else {
                    clock.time(item.at_ms)
                };
                out.push_str(&format!("- [{title}]({link})"));
                for detail in [who, when].iter().filter(|s| !s.is_empty()) {
                    out.push_str(" · ");
                    out.push_str(detail);
                }
                out.push('\n');
            }
        }
        if !any {
            out.push_str("\nNothing to report.\n");
        }
        out
    }
}
