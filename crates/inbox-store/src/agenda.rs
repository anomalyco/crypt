//! The local agenda. Only keep the event fields needed for the timeline, never
//! the guest list, notes or conference links. The source message owns each row.
use crate::{Error, Result, Store};
use inbox_api::{Agenda, AgendaItem, AgendaKind, Key, MailTask, TaskRow};
use inbox_mail::invite::{Invitation, Method, Series};
use rusqlite::{OptionalExtension, params};

const DAY: i64 = 86_400_000;
const LIMIT: usize = 250;
const CALENDAR: &str = "mime COLLATE NOCASE IN ('text/calendar','application/ics') OR lower(substr(filename,-4))='.ics'";

/// Keep a personal copy stable across weeks and title edits without exporting
/// the original meeting UID, addresses or mail IDs.
fn calendar_id(fields: &[&str]) -> String {
    use ring::digest::{Context, SHA256};
    let mut digest = Context::new(&SHA256);
    for field in fields {
        digest.update(&(field.len() as u64).to_be_bytes());
        digest.update(field.as_bytes());
    }
    digest.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn trim(page: &mut Agenda) {
    page.items.sort_by(|l, r| (l.start_ms, !l.all_day, &l.key, &l.title).cmp(&(r.start_ms, !r.all_day, &r.key, &r.title)));
    page.more |= page.items.len() > LIMIT;
    page.items.truncate(LIMIT);
}

impl Store {
    pub(crate) fn init_agenda(&self) -> Result<()> {
        let backfill = !self.has_table("calendar_event")?;
        let tx = self.db.unchecked_transaction()?;
        tx.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS calendar_event(
                a TEXT NOT NULL,entry TEXT NOT NULL,part TEXT NOT NULL,ordinal INTEGER NOT NULL,
                uid TEXT NOT NULL,instance TEXT NOT NULL,organizer TEXT NOT NULL,seq INTEGER NOT NULL,
                cancelled INTEGER NOT NULL,title TEXT NOT NULL,location TEXT NOT NULL,
                start_ms INTEGER,end_ms INTEGER,wall INTEGER NOT NULL,end_wall INTEGER NOT NULL,
                all_day INTEGER NOT NULL,recurring INTEGER NOT NULL,tentative INTEGER NOT NULL,
                response TEXT NOT NULL,series TEXT,
                PRIMARY KEY(a,entry,part,ordinal),
                FOREIGN KEY(a,entry) REFERENCES entries(a,id) ON DELETE CASCADE ON UPDATE CASCADE) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS calendar_version ON calendar_event(a,uid,organizer,instance,seq);
             CREATE INDEX IF NOT EXISTS calendar_parts ON parts(a,entry) WHERE {CALENDAR};
             CREATE TABLE IF NOT EXISTS mail_task(
                revision INTEGER PRIMARY KEY AUTOINCREMENT,
                a TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                conversation TEXT NOT NULL,title TEXT NOT NULL,due TEXT NOT NULL,UNIQUE(a,conversation));
             CREATE INDEX IF NOT EXISTS task_day ON mail_task(due,a,conversation);
             CREATE INDEX IF NOT EXISTS task_account ON mail_task(a,revision);"
        ))?;
        if backfill && self.has_table("file_doc")? {
            // Older profiles can already have indexed calendar files. Requeue
            // only those parts for the idle reader, without opening a file here.
            tx.execute_batch(&format!(
                "DELETE FROM file_fts WHERE rowid IN (SELECT id FROM file_doc WHERE ready=1
                    AND (a,entry,part) IN (SELECT a,entry,id FROM parts WHERE {CALENDAR}));
                 UPDATE file_doc SET ready=0 WHERE ready!=0
                    AND (a,entry,part) IN (SELECT a,entry,id FROM parts WHERE {CALENDAR});"
            ))?;
        }
        tx.commit()?;
        Ok(())
    }

    /// A whole message (empty part) or one calendar file. Replacing the
    /// observation and its versions is atomic, even for a multi-event file.
    pub fn remember_events(&self, a: &str, entry: &str, part: &str, list: &[Invitation]) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        self.write_events(a, entry, part, list)?;
        tx.commit()?;
        Ok(())
    }

    /// The caller holds the write transaction.
    pub(crate) fn write_events(&self, a: &str, entry: &str, part: &str, list: &[Invitation]) -> Result<()> {
        let tx = &self.db;
        let own = self.own_addresses(a)?;
        let sender: String = tx.query_row("SELECT lower(coalesce(endpoint,'')) FROM entries WHERE a=?1 AND id=?2", [a, entry], |r| r.get(0))?;
        if !part.is_empty() && tx.prepare_cached("SELECT 1 FROM calendar_event WHERE a=?1 AND entry=?2 AND part='' AND ordinal>=0")?.exists([a,entry])? {
            return Ok(());
        }
        tx.execute("DELETE FROM calendar_event WHERE a=?1 AND entry=?2 AND (part=?3 OR (?3='' AND ?4))", params![a, entry, part, !list.is_empty()])?;
        let mut saved = false;
        for (n, event) in list.iter().enumerate() {
            // A guest's reply or counter-proposal cannot move the meeting.
            if !matches!(event.method, None | Some(Method::Request | Method::Publish | Method::Cancel | Method::Add)) {
                continue;
            }
            let instance = event.recurrence_id.as_ref().map(|w| w.utc_ms.to_string()).unwrap_or_default();
            let organizer = event.organizer.as_ref().map(|p| p.address.trim().to_lowercase()).filter(|s| !s.is_empty()).unwrap_or_else(|| sender.clone());
            let response = event.attendees.iter().find(|p| own.iter().any(|x| x.eq_ignore_ascii_case(&p.address))).map_or("", |p| p.partstat.as_str());
            let series = event.series().as_ref().map(serde_json::to_string).transpose().map_err(|_| Error::Invalid("agendaSeries"))?;
            let cancelled = event.method == Some(Method::Cancel) || event.status.as_deref() == Some("CANCELLED");
            let start = event.start.as_ref();
            let end = event.end.as_ref();
            tx.execute(
                "INSERT INTO calendar_event VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20)",
                params![
                    a, entry, part, n, event.uid, instance, organizer, event.sequence, cancelled, event.summary, event.location,
                    start.map(|w| w.utc_ms), end.map(|w| w.utc_ms), start.is_some_and(|w| w.floating || w.date_only),
                    end.is_some_and(|w| w.floating || w.date_only), event.all_day, event.recurrence.is_some(),
                    event.status.as_deref() == Some("TENTATIVE"), response, series,
                ],
            )?;
            saved = true;
        }
        if !saved {
            // Don't keep offering to fetch a reply, or a file with no usable dates.
            tx.execute("INSERT INTO calendar_event VALUES(?1,?2,?3,-1,'','','',0,0,'','',NULL,NULL,0,0,0,0,0,'',NULL)", params![a, entry, part])?;
        }
        Ok(())
    }

    pub fn mail_task(&self, account: &str, conversation: &str) -> Result<Option<MailTask>> {
        // A read-only client may inspect a profile from before tasks. Avoid a
        // second schema query per row on a current profile.
        let mut query = match self.db.prepare_cached(
            "SELECT revision,title,due FROM mail_task WHERE a=?1 AND conversation=?2
                AND EXISTS(SELECT 1 FROM scope_slot WHERE (scope,a,id)=('@live',?1,?2))",
        ) {
            Ok(query) => query,
            Err(_) if !self.has_table("mail_task")? => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        Ok(query.query_row(params![account, conversation], |r| Ok(MailTask {
            revision: r.get(0)?, title: r.get(1)?, due: r.get(2)?,
        })).optional()?)
    }

    /// Only mail in the live scope, including archived mail. Trashing a
    /// conversation hides its task; restoring the conversation brings it back.
    pub fn tasks(&self, account: &str, after: i64, limit: usize) -> Result<Vec<TaskRow>> {
        if after < 0 || !(1..=200).contains(&limit) {
            return Err(Error::Invalid("taskPage"));
        }
        if !self.has_table("mail_task")? { return Ok(Vec::new()); }
        let mut query = self.db.prepare_cached(
            "SELECT t.conversation,t.revision,t.title,t.due FROM mail_task t
             WHERE t.a=?1 AND t.revision>?2 AND EXISTS(
                SELECT 1 FROM scope_slot s WHERE (s.scope,s.a,s.id)=('@live',t.a,t.conversation))
             ORDER BY t.revision LIMIT ?3",
        )?;
        Ok(query.query_map(params![account, after, limit], |r| Ok(TaskRow {
            key: Key { account: account.to_owned(), id: r.get(0)? },
            task: MailTask { revision: r.get(1)?, title: r.get(2)?, due: r.get(3)? },
        }))?.collect::<rusqlite::Result<_>>()?)
    }

    /// Create only when absent, otherwise compare the exact revision before
    /// editing or completing. No provider operation or read-state change.
    pub fn set_task(&mut self, key: &Key, revision: Option<i64>, task: Option<(String, String)>) -> Result<Option<MailTask>> {
        let tx = self.db.transaction()?;
        let current: Option<Option<i64>> = tx.query_row(
            "SELECT (SELECT revision FROM mail_task WHERE a=?1 AND conversation=?2)
             FROM scope_slot WHERE (scope,a,id)=('@live',?1,?2)",
            params![key.account, key.id], |r| r.get(0),
        ).optional()?;
        if current != Some(revision) || (revision.is_none() && task.is_none()) {
            return Err(Error::Invalid("taskChanged"));
        }
        let result = if let Some((title, due)) = task {
            let title = title.trim();
            if title.is_empty() || title.chars().count() > 240 || title.contains(char::is_control)
                || inbox_api::task_date(&due).is_none()
            {
                return Err(Error::Invalid("task"));
            }
            let revision = tx.query_row(
                "INSERT INTO mail_task(a,conversation,title,due) VALUES(?1,?2,?3,?4)
                 ON CONFLICT(a,conversation) DO UPDATE SET revision=excluded.revision,title=excluded.title,due=excluded.due
                 RETURNING revision",
                params![key.account, key.id, title, due], |r| r.get(0),
            )?;
            Some(MailTask { revision, title: title.to_owned(), due })
        } else {
            tx.execute("DELETE FROM mail_task WHERE a=?1 AND conversation=?2", params![key.account, key.id])?;
            None
        };
        tx.execute("UPDATE projection_rev SET value=value+1", [])?;
        tx.commit()?;
        Ok(result)
    }

    /// Calendar dates and times without a zone follow the local wall clock.
    /// Query an extra day at either end before resolving those with the client's
    /// clock. Resolve versions *before* filtering dates: a later update may have
    /// moved the meeting out of the requested week, or cancelled it without DTSTART.
    pub fn agenda(&self, accounts: &[String], from: i64, to: i64, today: i64, wall: impl Fn(i64) -> i64) -> Result<Agenda> {
        if !(1..=32 * DAY).contains(&to.saturating_sub(from)) {
            return Err(Error::Invalid("agendaRange"));
        }
        let selected = serde_json::to_string(accounts).map_err(|_| Error::Invalid("agendaAccounts"))?;
        let mut page = Agenda::default();
        let visible = "selected AS (SELECT id FROM accounts WHERE id IN (SELECT value FROM json_each(?1))
            AND (kind!='synthetic' OR NOT EXISTS(SELECT 1 FROM accounts WHERE kind!='synthetic')))";
        let sql = format!(
            "WITH {visible}
             SELECT v.a,e.conversation,v.entry,coalesce(nullif(v.title,''),c.title),v.start_ms,v.end_ms,
                    v.wall,v.end_wall,v.all_day,v.location,v.recurring,
                    v.tentative OR coalesce(r.answer,v.response)='TENTATIVE',v.series,
                    CASE WHEN v.series IS NOT NULL THEN (
                        SELECT json_group_array(CAST(x.instance AS INTEGER)) FROM calendar_event x
                        JOIN entries z ON (z.a,z.id)=(x.a,x.entry)
                        WHERE (x.a,x.uid,x.organizer)=(v.a,v.uid,v.organizer) AND x.instance!='' AND x.seq>=v.seq
                          AND EXISTS(SELECT 1 FROM scope_slot s WHERE (s.scope,s.a,s.id)=('@live',z.a,z.conversation))
                    ) END, v.uid,v.organizer,v.instance,v.part,v.ordinal
             FROM calendar_event v JOIN entries e ON (e.a,e.id)=(v.a,v.entry)
             JOIN conversations c ON (c.a,c.id)=(e.a,e.conversation)
             LEFT JOIN invite_answer r ON (r.a,r.uid,r.instance)=(v.a,v.uid,v.instance) AND v.uid!=''
                AND (r.sequence>=v.seq OR (r.start_ms IS v.start_ms AND r.end_ms IS v.end_ms AND trim(r.location)=trim(v.location)))
             WHERE v.a IN selected AND NOT v.cancelled AND coalesce(r.answer,v.response)!='DECLINED'
               AND v.start_ms<?3 AND (coalesce(v.end_ms,v.start_ms)>=?2 OR v.series IS NOT NULL)
               AND EXISTS(SELECT 1 FROM scope_slot s WHERE (s.scope,s.a,s.id)=('@live',v.a,e.conversation))
               AND NOT EXISTS(
                    SELECT 1 FROM calendar_event x JOIN entries z ON (z.a,z.id)=(x.a,x.entry)
                    WHERE (x.a,x.uid,x.organizer)=(v.a,v.uid,v.organizer) AND v.uid!=''
                      AND ((x.instance=v.instance AND (x.seq,z.date_ms,x.cancelled,x.entry,x.part,x.ordinal)>
                          (v.seq,e.date_ms,v.cancelled,v.entry,v.part,v.ordinal))
                        OR (v.instance!='' AND x.instance='' AND (x.seq>v.seq OR (x.cancelled AND x.seq=v.seq))))
                      AND EXISTS(SELECT 1 FROM scope_slot s WHERE (s.scope,s.a,s.id)=('@live',z.a,z.conversation)))
             UNION ALL
             SELECT i.a,e.conversation,e.id,coalesce(nullif(i.title,''),c.title),i.start_ms,i.end_ms,0,0,0,coalesce(i.location,''),0,0,NULL,NULL,'','','','',0
             FROM invites i JOIN entries e ON (e.a,e.id)=(i.a,i.entry)
             JOIN conversations c ON (c.a,c.id)=(e.a,e.conversation)
             WHERE i.a IN selected AND i.start_ms<?3 AND coalesce(i.end_ms,i.start_ms)>=?2
               AND EXISTS(SELECT 1 FROM scope_slot s WHERE (s.scope,s.a,s.id)=('@live',e.a,e.conversation))
               AND NOT EXISTS(SELECT 1 FROM calendar_event x WHERE (x.a,x.entry)=(i.a,i.entry))"
        );
        let mut stmt = self.db.prepare_cached(&sql)?;
        let mut rows = stmt.query(params![selected, from.saturating_sub(DAY), to.saturating_add(DAY)])?;
        while let Some(r) = rows.next()? {
            let start: i64 = r.get(4)?;
            let end: Option<i64> = r.get(5)?;
            let duration = end.map(|t| t.saturating_sub(start)).filter(|&d| d > 0);
            let series = r.get::<_, Option<String>>(12)?.and_then(|json| serde_json::from_str::<Series>(&json).ok());
            let instances: Vec<i64> = r.get::<_, Option<String>>(13)?.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default();
            let starts = match series {
                Some(s) => s.starts(from.saturating_sub(DAY + duration.unwrap_or(0).min(32 * DAY)), to.saturating_add(DAY)),
                None => vec![start],
            };
            for tick in starts {
                // A rescheduled or cancelled instance replaces its original slot.
                if instances.contains(&tick) { continue; }
                let at = if r.get(6)? { wall(tick) } else { tick };
                let mut end = duration.map(|d| tick.saturating_add(d));
                if r.get(7)? { end = end.map(&wall); }
                if at >= to || (at < from && end.is_none_or(|t| t <= from)) { continue; }
                let key = Key { account: r.get(0)?, id: r.get(1)? };
                let message: String = r.get(2)?;
                let all_day: bool = r.get(8)?;
                // A moved exception and the occurrence it replaced share the
                // original slot. A one-off may move without changing its ID.
                let uid: String = r.get(14)?;
                let slot: String = if r.get::<_, bool>(10)? { tick.to_string() } else { r.get(16)? };
                let calendar_id = if uid.is_empty() {
                    calendar_id(&["part", &key.account, &message, &r.get::<_, String>(17)?, &r.get::<_, i64>(18)?.to_string(), &slot])
                } else {
                    calendar_id(&["event", &key.account, &r.get::<_, String>(15)?, &uid, &slot])
                };
                page.items.push(AgendaItem {
                    key, message: Some(message), title: r.get(3)?, calendar_id,
                    dates: all_day.then_some((tick, duration.map(|d| tick.saturating_add(d)))),
                    start_ms: at, end_ms: end, all_day,
                    kind: AgendaKind::Event { location: r.get(9)?, recurring: r.get(10)?, tentative: r.get(11)? },
                });
                if page.items.len() > 2 * LIMIT { trim(&mut page); }
            }
        }

        // Read the actual timers, so undo, a reply, and the mail returning to
        // the inbox remove their rows without a second copy to keep in sync.
        let due = format!(
            "WITH {visible}, timers AS (
                SELECT a,conversation,until_ms,0 follow FROM snoozes WHERE state='away' AND until_ms>=?2 AND until_ms<?3
                UNION ALL
                SELECT a,conversation,until_ms,1 FROM followups WHERE state='waiting' AND until_ms>=?2 AND until_ms<?3)
             SELECT t.a,t.conversation,c.title,t.until_ms,t.follow FROM timers t
             JOIN conversations c ON (c.a,c.id)=(t.a,t.conversation)
             WHERE t.a IN selected AND EXISTS(SELECT 1 FROM scope_slot s WHERE (s.scope,s.a,s.id)=('@live',t.a,t.conversation))
             ORDER BY t.until_ms,t.a,t.conversation LIMIT ?4"
        );
        for row in self.db.prepare_cached(&due)?.query_map(params![selected, from, to, LIMIT + 1], |r| {
            let key = Key { account: r.get(0)?, id: r.get(1)? };
            let follow = r.get(4)?;
            Ok(AgendaItem {
                calendar_id: calendar_id(&[if follow { "follow" } else { "reminder" }, &key.account, &key.id]),
                key, dates: None, message: None, title: r.get(2)?, start_ms: r.get(3)?,
                end_ms: None, all_day: false, kind: if follow { AgendaKind::FollowUp } else { AgendaKind::Reminder },
            })
        })? { page.items.push(row?); }
        trim(&mut page);

        // Keep unfinished work in sight when today is in view, even when
        // the due date has passed. A past or future week only shows its dates.
        if self.has_table("mail_task")? {
            let carry = from <= today && today < to;
            let sql = format!(
                "WITH {visible}
                 SELECT t.a,t.conversation,t.revision,t.title,t.due,unixepoch(t.due)*1000
                 FROM mail_task t WHERE t.a IN selected
                   AND t.due>=coalesce(date(?2/1000,'unixepoch','-1 day'),'') AND t.due<=date(?3/1000,'unixepoch','+1 day')
                   AND EXISTS(SELECT 1 FROM scope_slot s WHERE (s.scope,s.a,s.id)=('@live',t.a,t.conversation))
                 ORDER BY t.due,t.a,t.conversation"
            );
            let mut q = self.db.prepare_cached(&sql)?;
            let mut rows = q.query(params![selected, (!carry).then_some(from), to])?;
            let mut n = 0;
            while let Some(r) = rows.next()? {
                let at = wall(r.get(5)?);
                if at >= to { break; }
                if at < from && !carry { continue; }
                let key = Key { account: r.get(0)?, id: r.get(1)? };
                page.items.push(AgendaItem {
                    calendar_id: calendar_id(&["task", &key.account, &key.id]),
                    key, dates: Some((r.get(5)?, None)), message: None, title: r.get(3)?,
                    start_ms: at, end_ms: None, all_day: true,
                    kind: AgendaKind::Task { revision: r.get(2)?, due: r.get(4)? },
                });
                n += 1;
                if n > LIMIT { break; }
            }
            trim(&mut page);
        }

        // A metadata-only calendar part is not an event until read. Bound one
        // explicit load; a visit alone never asks a provider for a message.
        let unknown = format!(
            "WITH {visible}, candidates AS (
               SELECT a,entry,id part FROM parts INDEXED BY calendar_parts WHERE ({CALENDAR}) AND a IN selected
               UNION ALL
               SELECT a,entry,NULL FROM mail_signals WHERE bits&256 AND a IN selected),
             pending AS (
             SELECT DISTINCT e.a,e.conversation,e.id,e.date_ms FROM candidates p
             JOIN entries e ON (e.a,e.id)=(p.a,p.entry)
             WHERE EXISTS(SELECT 1 FROM scope_slot s WHERE (s.scope,s.a,s.id)=('@live',e.a,e.conversation))
               AND NOT EXISTS(SELECT 1 FROM invites i WHERE (i.a,i.entry)=(p.a,p.entry))
               AND NOT EXISTS(SELECT 1 FROM calendar_event v WHERE (v.a,v.entry)=(p.a,p.entry)
                    AND (p.part IS NULL OR v.part='' OR v.part=p.part))
             ) SELECT a,conversation,id FROM (SELECT *,row_number() OVER(PARTITION BY a ORDER BY date_ms DESC,id) n FROM pending)
             WHERE n<=12 ORDER BY date_ms DESC,a,id"
        );
        page.pending = self.db.prepare_cached(&unknown)?.query_map([selected], |r| {
            Ok((Key { account: r.get(0)?, id: r.get(1)? }, r.get(2)?))
        })?.collect::<rusqlite::Result<_>>()?;
        Ok(page)
    }
}
