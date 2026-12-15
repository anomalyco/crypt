//! A scoped change signal for agents. Each stream has only a cursor, never a
//! queue of mail. Reconnects catch up with events_list using the saved cursor.
use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use futures_util::stream;
use inbox_api::{Answer, Command};
use serde_json::{Value, json};
use tokio::sync::watch;

use super::{Agents, CALL, MCP_SESSION, answer, failure, tools};
use crate::agents::{ask, clients::Client};
use crate::guard::Standing;
use crate::http::{Served, Slot, empty};

pub(super) const URI: &str = "inbox://events";
const SUBSCRIPTION: &str = "io.modelcontextprotocol/subscriptionId";
const PAGE: i64 = 100;
const PING: Duration = Duration::from_secs(15);

pub(super) fn list() -> Value {
    json!({"resources":[{
        "uri":URI,
        "name":"events",
        "title":"Mail events",
        "description":"Recent incoming mail, sends, failures and sync trouble. Subscribe for updates. Keep cursor and call events_list with after to catch up without gaps.",
        "mimeType":"application/json"
    }]})
}

/// Establish the high water mark without loading or counting the mailbox.
async fn head(served: &Served) -> Option<i64> {
    let cmd = Command::WatchEvents { after: 0, limit: 0, account: None, types: vec![] };
    match tokio::time::timeout(CALL, ask(served, cmd)).await {
        Ok(Ok(Answer::WatchEvents { cursor, .. })) => Some(cursor),
        _ => None,
    }
}

/// The same data and the same restrictions as events_list. Re-check after
/// filtering: the person may have narrowed the scope while the engine was busy.
async fn page(served: &Served, agents: &Agents, client: &Client, after: i64) -> Option<Value> {
    let caller = tools::Caller {
        client: if client.id == "unbound" { String::new() } else { client.id.clone() },
        row: client.id.clone(),
        name: client.name.clone(),
        scope: client.scope.clone(),
    };
    let args = json!({"after":after,"limit":PAGE});
    let mut result = tokio::time::timeout(CALL, tools::call(served, agents, &caller, "events_list", args)).await.ok()?.ok()?;
    let current = agents.clients.get(&client.id)?;
    if current.first_ms != client.first_ms || current.scope != client.scope {
        return None;
    }
    result.as_object_mut()?.remove("structuredContent")
}

pub(super) async fn read(served: &Served, agents: &Agents, client: &Client, current: bool, id: Value, params: &Value) -> Response {
    if params["uri"] != URI {
        return failure(StatusCode::OK, &id, if current { -32602 } else { -32002 }, "Resource not found");
    }
    if let Some(cursor) = head(served).await
        && let Some(data) = page(served, agents, client, (cursor - PAGE).max(0)).await
    {
        return answer(current, served, id, json!({"contents":[{"uri":URI, "mimeType":"application/json", "text":data.to_string()}]}));
    }
    failure(StatusCode::OK, &id, -32603, "Crypt couldn’t read mail events.")
}

/// Earlier clients subscribe with a session and receive changes on a separate
/// GET. Keep the cursor from the subscribe request so the two can arrive in
/// either order. Only one GET may deliver each session's updates at a time.
/// The active GET advances this cursor in place, so reconnecting without
/// another subscribe doesn't replay every change since the session began.
type Cursor = Arc<AtomicI64>;
pub(super) type Subscription = watch::Sender<Option<Cursor>>;

pub(super) async fn subscribe(served: &Served, agents: &Agents, client: &str, session: Option<&str>, id: Value, params: &Value, on: bool) -> Response {
    if params["uri"] != URI {
        return failure(StatusCode::OK, &id, -32002, "Resource not found");
    }
    let Some(session) = session else {
        return failure(StatusCode::BAD_REQUEST, &id, -32602, "Initialize before subscribing.");
    };
    let cursor = if on {
        let Some(cursor) = head(served).await else {
            return failure(StatusCode::OK, &id, -32603, "Crypt couldn’t read mail events.");
        };
        Some(Arc::new(AtomicI64::new(cursor)))
    } else {
        None
    };
    let sessions = agents.sessions.inner.lock().unwrap_or_else(|e| e.into_inner());
    let Some(saved) = sessions.get(session).filter(|saved| saved.client == client) else {
        return failure(StatusCode::NOT_FOUND, &id, -32001, "Session not found; initialize again.");
    };
    saved.events.send_if_modified(|last| {
        if last.is_some() == on {
            return false;
        }
        *last = cursor;
        true
    });
    answer(false, served, id, json!({}))
}

pub(super) fn legacy(served: Arc<Served>, agents: Arc<Agents>, standing: Standing, headers: &HeaderMap) -> Response {
    let Some(session) = headers.get(MCP_SESSION).and_then(|v| v.to_str().ok()) else {
        return empty(StatusCode::METHOD_NOT_ALLOWED);
    };
    let client = super::identity(headers).unwrap_or("unbound");
    if agents.sessions.lookup(session).is_none_or(|(name, _)| name != client) {
        return empty(StatusCode::NOT_FOUND);
    }
    let Some(row) = agents.clients.get(client) else {
        return empty(StatusCode::NOT_FOUND);
    };
    let subscription = {
        let sessions = agents.sessions.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(saved) = sessions.get(session).filter(|saved| saved.client == client) else {
            return empty(StatusCode::NOT_FOUND);
        };
        if saved.events.receiver_count() != 0 {
            return empty(StatusCode::CONFLICT);
        }
        saved.events.subscribe()
    };
    let Some(slot) = served.streams.take(&served.guard, &standing) else { return empty(StatusCode::SERVICE_UNAVAILABLE) };
    let mut live = Live::new(served, agents, row, standing, slot);
    live.cursor = subscription.borrow().clone();
    live.subscription = Some(subscription);
    live.check = live.cursor.is_some();
    live.stream()
}

/// The stateless revision starts the stream on this POST. It only acknowledges
/// the subset requested and supported, even when that subset is empty.
pub(super) async fn listen(served: Arc<Served>, agents: Arc<Agents>, row: Client, standing: Standing, id: Value, params: &Value) -> Response {
    let Some(filter) = params["notifications"].as_object() else {
        return failure(StatusCode::OK, &id, -32602, "A notifications filter is required.");
    };
    if ["toolsListChanged", "promptsListChanged", "resourcesListChanged"].iter().any(|field| filter.get(*field).is_some_and(|value| !value.is_boolean())) {
        return failure(StatusCode::OK, &id, -32602, "List notification flags must be booleans.");
    }
    let subscribed = match filter.get("resourceSubscriptions") {
        None => false,
        Some(Value::Array(uris)) if uris.iter().all(Value::is_string) => uris.iter().any(|uri| uri == URI),
        _ => return failure(StatusCode::OK, &id, -32602, "resourceSubscriptions must be a list of URIs."),
    };
    let Some(slot) = served.streams.take(&served.guard, &standing) else { return empty(StatusCode::SERVICE_UNAVAILABLE) };
    let mut live = Live::new(served, agents, row, standing, slot);
    if subscribed {
        let Some(cursor) = head(&live.served).await else {
            return failure(StatusCode::OK, &id, -32603, "Crypt couldn’t read mail events.");
        };
        live.cursor = Some(Arc::new(AtomicI64::new(cursor)));
    }
    live.id = Some(id);
    live.ack = true;
    live.stream()
}

struct Live {
    served: Arc<Served>,
    agents: Arc<Agents>,
    client: Client,
    standing: Standing,
    _slot: Slot,
    permissions: watch::Receiver<()>,
    changes: watch::Receiver<()>,
    subscription: Option<watch::Receiver<Option<Cursor>>>,
    id: Option<Value>,
    ack: bool,
    check: bool,
    cursor: Option<Cursor>,
    done: bool,
}

impl Live {
    fn new(served: Arc<Served>, agents: Arc<Agents>, client: Client, standing: Standing, slot: Slot) -> Self {
        let changes = served.hub.mail_changes();
        let permissions = agents.clients.changes();
        Self {
            served, agents, client, standing, _slot: slot, changes, permissions, subscription: None,
            id: None, ack: false, check: false, cursor: None, done: false,
        }
    }

    fn stream(self) -> Response {
        let stream = stream::unfold(self, |mut live| async move {
            let value = live.next().await?;
            let event = Event::default().data(value.to_string());
            Some((Ok::<_, Infallible>(event), live))
        });
        let mut response = Sse::new(stream).keep_alive(KeepAlive::new().interval(PING)).into_response();
        response.headers_mut().insert("x-accel-buffering", HeaderValue::from_static("no"));
        response
    }

    fn notification(&self, method: &str, mut params: Value) -> Value {
        if let Some(id) = &self.id {
            params["_meta"] = json!({(SUBSCRIPTION):id});
        }
        json!({"jsonrpc":"2.0","method":method,"params":params})
    }

    fn finish(&mut self) -> Option<Value> {
        self.done = true;
        let id = self.id.as_ref()?;
        Some(json!({"jsonrpc":"2.0","id":id,"result":{"resultType":"complete","_meta":{(SUBSCRIPTION):id}}}))
    }

    async fn next(&mut self) -> Option<Value> {
        if self.done {
            return None;
        }
        if std::mem::take(&mut self.ack) {
            let filter = if self.cursor.is_some() { json!({"resourceSubscriptions":[URI]}) } else { json!({}) };
            return Some(self.notification("notifications/subscriptions/acknowledged", json!({"notifications":filter})));
        }
        loop {
            // Close on a forgotten client or changed authentication. No contact
            // with the engine for an idle stream except a periodic catch-up.
            let Some(client) = self.agents.clients.get(&self.client.id).filter(|c| c.first_ms == self.client.first_ms) else {
                return self.finish();
            };
            if !self.served.guard.stands(&self.standing) {
                return self.finish();
            }
            if let Some(sub) = &mut self.subscription {
                match sub.has_changed() {
                    Err(_) => return None,
                    Ok(true) => {
                        self.cursor = sub.borrow_and_update().clone();
                        self.check = true;
                    }
                    Ok(false) => (),
                }
            }
            if std::mem::take(&mut self.check) && let Some(cursor) = self.cursor.as_ref() {
                let Some(data) = page(&self.served, &self.agents, &client, cursor.load(Ordering::Relaxed)).await else {
                    // Never skip an unverified range, including a concurrent
                    // scope edit. The next wake retries from the same cursor.
                    continue;
                };
                if self.subscription.as_ref().is_some_and(|s| !matches!(s.has_changed(), Ok(false))) {
                    continue;
                }
                if !self.served.guard.stands(&self.standing) {
                    return self.finish();
                }
                cursor.store(data["cursor"].as_i64()?, Ordering::Relaxed);
                self.check = data["has_more"] == true;
                if data["events"].as_array().is_some_and(|events| !events.is_empty()) {
                    return Some(self.notification("notifications/resources/updated", json!({"uri":URI})));
                }
                if self.check {
                    continue;
                }
            }
            tokio::select! {
                _ = self.served.hub.stopped() => return self.finish(),
                changed = async {
                    match &mut self.subscription {
                        Some(sub) => sub.changed().await.ok(),
                        None => std::future::pending().await,
                    }
                } => {
                    changed?;
                    let sub = self.subscription.as_mut()?;
                    self.cursor = sub.borrow_and_update().clone();
                    self.check = true;
                }
                result = self.permissions.changed() => { result.ok()?; }
                result = self.changes.changed(), if self.cursor.is_some() => {
                    result.ok()?;
                    self.check = true;
                }
                _ = tokio::time::sleep(PING) => self.check = true,
            }
        }
    }
}
