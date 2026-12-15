//! A promotion is only eligible when its own subject gives a complete,
//! unambiguous last day. Dates are civil days, not 24-hour timers.
use crate::{Result, Store};
use crate::autopilot::{NewRun, RuleMail, RunOp};
use inbox_api::{Key, LocalClock, rules};
use inbox_api::mail::MailAction;
use rusqlite::{OptionalExtension, params};

const DAY: i64 = 86_400_000;

fn month(word: &str) -> Option<usize> {
    let names = ["january", "february", "march", "april", "may", "june",
        "july", "august", "september", "october", "november", "december"];
    names.iter().position(|&name| word == name || word == &name[..3]).map(|n| n + 1)
}

/// An explicit year and either ISO order or a named month. No guesses from
/// a locale, the date of receipt, "tonight", a countdown or a message body.
fn deadline(subject: &str, received: i64) -> Option<i64> {
    if subject.len() > 512 || subject.contains(['\r', '\n', '/', '?']) || subject.chars().any(char::is_control) { return None; }
    let lower = subject.trim().trim_end_matches(['!', '.', ' ']).to_ascii_lowercase();
    let mut words: Vec<_> = lower.split_whitespace().collect();
    let last = words.pop()?;
    let iso = if last.len() == 10 && last.is_ascii() {
        last.to_owned()
    } else {
        if last.len() != 4 || !last.bytes().all(|b| b.is_ascii_digit()) { return None; }
        let second = words.pop()?.trim_end_matches(',');
        let first = words.pop()?;
        let (m, d) = match month(first) {
            Some(m) => (m, second),
            None => (month(second)?, first),
        };
        if d.len() > 2 || !d.bytes().all(|b| b.is_ascii_digit()) { return None; }
        format!("{last}-{m:02}-{d:0>2}")
    };
    let end = inbox_api::task_date(&iso)? / DAY;
    if !(0..=45).contains(&(end - received.div_euclid(DAY))) { return None; }
    // Even an inbox promotion can be an order, a balance or an update to
    // a previous offer. Be narrow about both the date and what expires.
    let prefix = words.join(" ");
    let terms = prefix.split(|c: char| !c.is_ascii_alphanumeric()).filter(|s| !s.is_empty());
    if terms.clone().any(|w| matches!(w,
        "re" | "fw" | "fwd" | "important" | "purchase" | "return" | "returns" | "bill" | "statement" | "warranty" | "service" | "access" |
        "receipt" | "invoice" | "order" | "orders" | "payment" |
        "delivery" | "shipment" | "booking" | "reservation" | "ticket" | "tickets" |
        "trial" | "subscription" | "renewal" | "account" | "password" | "verification" |
        "security" | "login" | "balance" | "points" | "miles" | "credit" | "gift" |
        "reward" | "rewards" | "voucher" | "refund" | "confirmed" | "membership" |
        "not" | "never" | "changed" | "change" | "correction" | "extended" | "extension"
    ) || (w.len() == 4 && w.bytes().all(|b| b.is_ascii_digit()))) { return None; }
    if terms.clone().filter(|w| matches!(*w, "ends" | "expires" | "through")).count() != 1 {
        return None;
    }
    let phrase = terms.collect::<Vec<_>>().join(" ");
    let phrase = phrase.strip_suffix(" on").unwrap_or(&phrase);
    let (what, when) = phrase.strip_suffix(" valid through").map_or_else(
        || phrase.rsplit_once(' '), |s| Some((s, "through")))?;
    let kind = what.split_whitespace().next_back()?;
    if !matches!(when, "ends" | "expires" | "through") ||
        !(matches!(kind, "sale" | "discount" | "deal" | "offer" | "coupon" | "promotion" | "promo")
          || (kind == "off" && prefix.contains("% off"))) {
        return None;
    }
    Some(end)
}

pub(super) fn register(db: &rusqlite::Connection) -> Result<()> {
    use rusqlite::functions::FunctionFlags as F;
    db.create_scalar_function(c"inbox_offer_day", 3, F::SQLITE_UTF8 | F::SQLITE_DETERMINISTIC | F::SQLITE_DIRECTONLY, |ctx| {
        let s = inbox_source::Signals::from_bits(ctx.get(2)?);
        if !s.known || !s.unsubscribe || !(s.bulk || s.campaign)
            || s.auto || s.calendar || s.reply_token || s.mixed || s.list {
            return Ok(None);
        }
        Ok(deadline(&ctx.get::<String>(0)?, ctx.get(1)?))
    })?;
    Ok(())
}

// Search and the delayed rule use the very same eligibility checks. Read
// from the live inbox, not an old classification or the scheduled snapshot.
const OFFERS: &str = "FROM scope_slot x
    CROSS JOIN entries e ON (e.a,e.conversation)=(x.a,x.id)
    JOIN compose_headers h ON (h.a,h.entry)=(e.a,e.id)
    JOIN mail_signals s ON (s.a,s.entry)=(e.a,e.id)
    WHERE x.scope='@inboxes' AND x.kind='Promotions' AND x.u>0 AND x.f=0
      AND e.unread=1 AND e.starred=0 AND instr(e.endpoint,'@')>1 AND h.refs='[]'
      AND lower(trim(e.endpoint)) NOT IN (
          SELECT lower(trim(endpoint)) FROM accounts WHERE endpoint IS NOT NULL
          UNION SELECT lower(trim(address)) FROM send_as WHERE address IS NOT NULL)
      AND NOT EXISTS(SELECT 1 FROM entries other WHERE (other.a,other.conversation)=(e.a,e.conversation) AND other.id<>e.id)
      AND NOT EXISTS(SELECT 1 FROM memberships m JOIN collections b ON (b.a,b.id)=(m.a,m.box)
          WHERE (m.a,m.entry)=(e.a,e.id) AND b.role IN ('junk','trash','sent','drafts','custom','flagged','important'))
      AND NOT EXISTS(SELECT 1 FROM parts p WHERE (p.a,p.entry)=(e.a,e.id) AND p.filename IS NOT NULL)
      AND NOT EXISTS(SELECT 1 FROM server_attachment g WHERE (g.a,g.entry)=(e.a,e.id))
      AND NOT EXISTS(SELECT 1 FROM calendar_event v WHERE (v.a,v.entry)=(e.a,e.id))
      AND NOT EXISTS(SELECT 1 FROM pinned_conversation p WHERE (p.a,p.conversation)=(x.a,x.id))
      AND NOT EXISTS(SELECT 1 FROM watched_conversation w WHERE (w.a,w.conversation)=(x.a,x.id))
      AND NOT EXISTS(SELECT 1 FROM mail_task t WHERE (t.a,t.conversation)=(x.a,x.id))
      AND NOT EXISTS(SELECT 1 FROM snoozes z WHERE (z.a,z.conversation)=(x.a,x.id))
      AND NOT EXISTS(SELECT 1 FROM followups u WHERE (u.a,u.conversation)=(x.a,x.id) AND u.state IN ('waiting','returned'))
      AND NOT EXISTS(SELECT 1 FROM compose_draft d WHERE d.a=x.a AND CASE WHEN json_valid(d.data) THEN json_extract(d.data,'$.thread')=x.id ELSE 1 END)
      AND NOT EXISTS(SELECT 1 FROM conversation_viewed v WHERE (v.a,v.conversation)=(x.a,x.id))
      AND NOT EXISTS(SELECT 1 FROM filing_override o WHERE (o.a,o.conversation)=(x.a,x.id))
      AND NOT EXISTS(SELECT 1 FROM sender_choice c WHERE (c.a,c.sender)=(e.a,lower(trim(e.endpoint))))
      AND NOT EXISTS(SELECT 1 FROM correspondent c WHERE (c.a,c.address)=(e.a,lower(trim(e.endpoint))) AND c.written>0)
      AND NOT EXISTS(SELECT 1 FROM write_job j JOIN write_group g ON g.id=j.op WHERE (g.a,j.entry)=(e.a,e.id))";

pub(super) fn expired_filter(before: usize) -> String {
    format!("e.row_id IN (SELECT e.row_id {OFFERS} AND inbox_offer_day(h.subject,e.date_ms,s.bits)<?{before})")
}

impl Store {
    /// A delivery eligible after the rule was enabled, never backfilled
    /// history. Keep only the entry and last valid day, not a copy of the mail.
    pub fn schedule_offer(&self, mail: &RuleMail, since: i64, clock: LocalClock) -> Result<()> {
        let Some(end) = deadline(&mail.facts.subject, mail.date_ms).filter(|&d| d >= clock.today()) else { return Ok(()) };
        self.db.execute(&format!(
            "INSERT OR IGNORE INTO offer_schedule(a,entry,last_day)
             SELECT e.a,e.id,?4 {OFFERS} AND x.a=?1 AND x.id=?2 AND e.id=?3
             AND inbox_offer_day(h.subject,e.date_ms,s.bits)=?4
             AND EXISTS(SELECT 1 FROM arrival v WHERE v.seq=?5 AND v.at_ms>=?6)"),
            params![mail.account, mail.conversation, mail.entry, end, mail.seq, since])?;
        Ok(())
    }

    /// Give the sender's last day and the following local day in full.
    pub fn due_offers(&self, a: &str, clock: LocalClock) -> Result<Vec<String>> {
        Ok(self.db.prepare_cached("SELECT entry FROM offer_schedule WHERE a=?1 AND last_day<=?2 ORDER BY last_day,entry LIMIT 100")?
            .query_map(params![a, clock.today() - 2], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn forget_offer(&self, a: &str, entry: &str) -> Result<()> {
        self.db.execute("DELETE FROM offer_schedule WHERE a=?1 AND entry=?2", [a, entry])?;
        Ok(())
    }

    pub fn due_offer(&self, a: &str, entry: &str, clock: LocalClock, firing: i64) -> Result<Option<NewRun>> {
        Ok(self.db.prepare_cached(&format!(
            "SELECT x.id,h.subject,coalesce(nullif(e.author,''),e.endpoint) {OFFERS}
                AND x.a=?1 AND x.id=(SELECT conversation FROM entries WHERE a=?1 AND id=?2) AND e.id=?2
                AND EXISTS(SELECT 1 FROM offer_schedule q WHERE (q.a,q.entry)=(e.a,e.id)
                    AND q.last_day=inbox_offer_day(h.subject,e.date_ms,s.bits) AND q.last_day<=?3)"))?
            .query_row(params![a, entry, clock.today() - 2], |r| Ok(NewRun {
                key: Key::new(a, r.get::<_, String>(0)?), entry: entry.to_owned(),
                rule: rules::EXPIRED_OFFERS_ID.to_owned(), subject: r.get(1)?, from: r.get(2)?,
                at_ms: clock.now_ms, did: vec![rules::Action::TrashExpired], ops: vec![], firing,
            })).optional()?)
    }

    /// Consume the deadline, enqueue the account's normal reversible Trash
    /// move and record its Undo together. Undo never re-arms the deadline.
    pub fn trash_expired_offer(&mut self, mut run: NewRun, now: i64) -> Result<Option<i64>> {
        let mut seq = None;
        let key = run.key.clone();
        let entry = run.entry.clone();
        self.queue_one(&key.account, &key.id, std::slice::from_ref(&entry), &MailAction::Trash, now, |tx, op| {
            if tx.execute("DELETE FROM offer_schedule WHERE a=?1 AND entry=?2", params![key.account, entry])? != 1 {
                return Err(crate::Error::Invalid("offer no longer scheduled"));
            }
            run.ops.push(RunOp::Mail(op));
            seq = Some(Self::note_rule_run_in(tx, &run)?);
            Ok(())
        })?;
        Ok(seq)
    }
}
