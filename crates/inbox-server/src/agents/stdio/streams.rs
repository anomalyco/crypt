//! The stdio side of MCP subscriptions. An open stream never occupies an
//! ordinary tool slot: even with every stream open, stdin can still cancel one.
use super::{ANSWER, AT_ONCE, CONNECT, Carried, Headers, WAIT, failed, message_headers, registration, revision, write};
use serde_json::Value;
use std::sync::Arc;
use tokio::runtime::{Builder, Runtime};
use tokio::task::JoinHandle;

#[derive(Default)]
pub(super) struct Streams {
    runtime: Option<Runtime>,
    /// A current request ID per listen, plus at most one GET for a legacy session.
    tasks: Vec<(Option<Value>, JoinHandle<()>)>,
}

impl Streams {
    pub(super) fn cancel(&mut self, id: Option<&Value>) {
        if let Some(index) = self.tasks.iter().position(|(key, _)| key.as_ref() == id) {
            let (_, task) = self.tasks.swap_remove(index);
            task.abort();
            if let Some(runtime) = &self.runtime {
                let _cancelled = runtime.block_on(task);
            }
        }
    }

    pub(super) fn listen(&mut self, carried: &Arc<Carried>, message: &Value, line: &str, id: &Value) {
        let current = revision(message).is_some();
        self.tasks.retain(|(_, task)| !task.is_finished());
        let key = current.then_some(id.clone());
        if self.tasks.iter().any(|(k, _)| k == &key) {
            if current {
                refuse(carried, id, -32600, "That subscription ID is in use.");
            }
            return;
        }
        if self.tasks.len() >= AT_ONCE {
            return refuse(carried, id, -32603, "Too many subscriptions.");
        }
        if self.runtime.is_none() {
            self.runtime = Builder::new_multi_thread().worker_threads(1).enable_all().build().ok();
        }
        let Some(runtime) = &self.runtime else {
            return refuse(carried, id, -32603, "Crypt couldn’t start a subscription.");
        };
        let headers = {
            let session = carried.session.lock().unwrap_or_else(|e| e.into_inner());
            message_headers(message, &session)
        };
        let carried = carried.clone();
        let request = current.then(|| line.to_owned());
        let number = id.clone();
        let task = runtime.spawn(async move {
            let response = tokio::time::timeout(WAIT, open(&carried, headers, request)).await;
            if let Ok(Some(response)) = response {
                if !current {
                    // The legacy subscribe POST has succeeded. Acknowledge it
                    // only once a delivery connection is actually established.
                    if !sse(&response) {
                        return refuse(&carried, &number, -32603, "Crypt couldn’t open the event stream.");
                    }
                    subscribed(&carried, &number);
                }
                if relay(&carried, response).await || !current {
                    return;
                }
            }
            refuse(&carried, &number, -31000, "Crypt’s event stream disconnected. Subscribe again.");
        });
        self.tasks.push((key, task));
    }

    pub(super) fn legacy(&mut self, carried: &Arc<Carried>, message: &Value, line: &str, id: &Value) {
        let reply = match super::carry(carried, line, message) {
            Ok(Some(reply)) => reply,
            _ => return refuse(carried, id, -31000, "Crypt couldn’t change the subscription."),
        };
        if reply.get("result").is_none() {
            write(carried, &reply);
        } else if message["method"] == "resources/unsubscribe" {
            self.cancel(None);
            write(carried, &reply);
        } else if self.tasks.iter().any(|(key, task)| key.is_none() && !task.is_finished()) {
            write(carried, &reply);
        } else {
            self.listen(carried, message, line, id);
        }
    }
}

impl Drop for Streams {
    fn drop(&mut self) {
        for (_, task) in self.tasks.drain(..) {
            task.abort();
        }
    }
}

fn subscribed(carried: &Carried, id: &Value) {
    write(carried, &serde_json::json!({"jsonrpc":"2.0","id":id,"result":{}}));
}

fn refuse(carried: &Carried, id: &Value, code: i64, reason: &str) {
    if let Some(error) = failed(Some(id), code, reason) {
        write(carried, &error);
    }
}

async fn open(carried: &Carried, headers: Headers, request: Option<String>) -> Option<reqwest::Response> {
    let reg = registration::read(&carried.profile)?;
    let address = registration::address(&reg.url)?;
    let url = format!("http://{address}/mcp");
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT)
        .read_timeout(WAIT)
        .build()
        .ok()?;
    let mut req = match request {
        Some(body) => client.post(url).header("content-type", "application/json").body(body),
        None => client.get(url),
    };
    req = req.bearer_auth(reg.secret).header("accept", "application/json, text/event-stream");
    if let Some(client) = &carried.client {
        req = req.header("x-crypt-bridge-client", client);
    }
    for (name, value) in headers.lines {
        req = req.header(name, value);
    }
    req.send().await.ok()
}

fn sse(response: &reqwest::Response) -> bool {
    response.status().is_success() && response.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|s| s.starts_with("text/event-stream"))
}

/// Crypt's SSE encoder emits a single compact JSON data line per frame.
/// Transport chunks may split a line anywhere, including inside a UTF-8 scalar.
async fn relay(carried: &Carried, mut response: reqwest::Response) -> bool {
    let streaming = sse(&response);
    let mut pending = Vec::new();
    while let Ok(chunk) = response.chunk().await {
        let Some(bytes) = chunk else {
            // Parameter and version errors are ordinary JSON, not a stream.
            if !streaming && let Ok(reply) = serde_json::from_slice::<Value>(&pending) && reply.get("error").is_some() {
                write(carried, &reply);
                return true;
            }
            break;
        };
        if pending.len() + bytes.len() > ANSWER as usize {
            break;
        }
        pending.extend_from_slice(&bytes);
        if !streaming {
            continue;
        }
        let mut used = 0;
        for line in pending.split_inclusive(|b| *b == b'\n') {
            if !line.ends_with(b"\n") {
                break;
            }
            used += line.len();
            if let Some(data) = line.strip_prefix(b"data:") {
                let Ok(frame) = serde_json::from_slice::<Value>(data) else { return false };
                write(carried, &frame);
                if frame.get("id").is_some() {
                    return true;
                }
            }
        }
        pending.drain(..used);
    }
    false
}
