//! Durable answers to a client's most recent intents. A recorded intent without an answer may
//! have run before a crash; treating it as new would repeat the side effect.
use crate::{Error, Result, Store};
use rusqlite::{OptionalExtension, params};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    New,
    Done(String),
    Begun,
}

pub fn encode(answer: &std::result::Result<inbox_api::Answer, inbox_api::Fault>) -> Result<String> {
    serde_json::to_string(answer).map_err(|_| Error::Invalid("request answer"))
}
pub fn decode(answer: &str) -> Result<std::result::Result<inbox_api::Answer, inbox_api::Fault>> {
    serde_json::from_str(answer).map_err(|_| Error::Invalid("stored request answer"))
}
impl Store {
    pub fn request_begin(&self, who: &str, key: &str, now: i64) -> Result<Seen> {
        if who.is_empty() || key.is_empty() || key.len() > 256 {
            return Err(Error::Invalid("request key"));
        }
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM request_done WHERE at_ms<=?1",
            [now.saturating_sub(86_400_000)],
        )?;
        let previous = tx
            .query_row(
                "SELECT answer FROM request_done WHERE who=?1 AND key=?2",
                [who, key],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?;
        let seen = match previous {
            Some(Some(answer)) => Seen::Done(answer),
            Some(None) => Seen::Begun,
            None => {
                tx.execute(
                    "INSERT INTO request_done(who,key,at_ms) VALUES(?1,?2,?3)",
                    params![who, key, now],
                )?;
                Seen::New
            }
        };
        tx.commit()?;
        Ok(seen)
    }
    pub fn request_end(&self, who: &str, key: &str, answer: &str) -> Result<()> {
        if self.db.execute(
            "UPDATE request_done SET answer=?3 WHERE who=?1 AND key=?2 AND answer IS NULL",
            [who, key, answer],
        )? != 1
        {
            return Err(Error::Invalid("request already ended or expired"));
        }
        Ok(())
    }
}

impl Store {
    /// Load by portable id without treating a damaged row or failed read as an absent draft.
    pub fn carried_draft(&self, id: &str) -> Result<Option<inbox_mail::Draft>> {
        match self.draft(id) {
            Ok(d) => Ok(Some(d)),
            Err(Error::Sql(rusqlite::Error::QueryReturnedNoRows)) => Ok(None),
            Err(e) => Err(e),
        }
    }
    /// Whether this draft has gone out: a submission holds it and is waiting to go, on its way,
    /// sent, relayed, or refused as sent elsewhere or maybe sent (its draft not put back); or the
    /// account no longer has it a draft (draft_remote says it was sent elsewhere). A send taken
    /// back, or refused with its draft put back, is not: its draft is in Drafts again.
    pub fn draft_gone_out(&self, id: &str) -> Result<bool> {
        // A damaged sent record must not disable composing unrelated messages. If it
        // contains this draft's ID, keep failing closed rather than risk a second send.
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM submission
                WHERE (state IN ('held','scheduled','submitting','uncertain','unconfirmed','accepted','relayed')
                    OR (state='rejected' AND instr(coalesce(failure,''),'SentElsewhere')>0))
                  AND CASE WHEN state='accepted' AND NOT json_valid(draft) AND instr(CAST(draft AS BLOB),CAST(?1 AS BLOB))=0
                      THEN 0 ELSE json_extract(draft,'$.id')=?1 END)
             OR EXISTS(SELECT 1 FROM draft_remote WHERE id=?1 AND state='sent')",
            [id],
            |r| r.get(0),
        )?)
    }
    /// The revision in the JSON and the SQL compare-and-set are always the same. A newer
    /// local version wins, including attachments added on this server.
    pub fn put_carried_draft(&self, d: &inbox_mail::Draft) -> Result<inbox_mail::Draft> {
        let data = serde_json::to_string(d).map_err(|_| Error::Invalid("draft data"))?;
        let tx = self.db.unchecked_transaction()?;
        // An UPSERT's DO UPDATE overrides the draft_saved trigger's OR REPLACE.
        // An ordinary update lets that trigger advance the saved timestamp.
        tx.execute(
            "UPDATE compose_draft SET revision=?3,data=?4 WHERE id=?1 AND a=?2 AND revision<=?3",
            params![d.id, d.account, d.revision, data],
        )?;
        tx.execute(
            "INSERT INTO compose_draft(id,a,revision,data) SELECT ?1,?2,?3,?4
             WHERE NOT EXISTS(SELECT 1 FROM compose_draft WHERE id=?1)",
            params![d.id, d.account, d.revision, data],
        )?;
        let stored = self.draft(&d.id)?;
        if stored.account != d.account {
            return Err(Error::Invalid("draft account"));
        }
        tx.commit()?;
        Ok(stored)
    }
}
