//! The intent is durable before dispatch. A crash between completion and recording the reply
//! leaves it begun: the client must read again, never repeat the effect.
use super::*;
use crate::RequestKey;
use inbox_store::request::{self, Seen};
use std::sync::Mutex;

#[derive(Default)]
pub(super) struct Requests(Mutex<BTreeMap<u64, RequestKey>>);

impl Worker {
    pub(super) fn request_seen(&mut self, id: u64, key: RequestKey) -> bool {
        let answer = match self
            .store
            .request_begin(&key.who, &key.key, submission::now())
        {
            Ok(Seen::New) => {
                self.requests
                    .0
                    .get_mut()
                    .unwrap_or_else(|p| p.into_inner())
                    .insert(id, key);
                return false;
            }
            Ok(Seen::Begun) => Err(Fault::Stale),
            Ok(Seen::Done(answer)) => request::decode(&answer).unwrap_or(Err(Fault::Stale)),
            Err(e) => Err(e.into()),
        };
        self.event(Event::Reply { id, result: answer });
        true
    }
    pub(super) fn request_answered(&self, id: u64, result: &Result<Answer>) {
        let Some(key) = self
            .requests
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&id)
        else {
            return;
        };
        crate::log::ok_or_note(
            "storing request reply failed",
            request::encode(result)
                .and_then(|answer| self.store.request_end(&key.who, &key.key, &answer)),
        );
    }
}
