//! An invitation to join, as text to copy or a link to open.
use serde::{Deserialize, Serialize};

use crate::list::{MAX_ADDRESSES, address_ok, mesh_ok, server_ok};
use crate::{Server, b64, unb64};

/// The most text an invitation may be. (One is a few hundred bytes: a name, addresses, a code.)
const MAX_BYTES: usize = 16 * 1024;

/// (No Debug: it holds its code.)
#[derive(Clone, PartialEq, Eq)]
pub struct Invite {
    pub mesh: String,
    /// The server that invites: the key to hold it to.
    pub server: Server,
    pub addresses: Vec<String>,
    /// Single use.
    pub code: String,
    /// Unix seconds.
    pub expires_s: u64,
}
impl Invite {
    /// inbox://join/…; empty when it can't be written.
    pub fn encode(&self) -> String {
        if !invitation_ok(self) {
            return String::new();
        }
        let wire = Wire {
            v: 1,
            mesh: self.mesh.clone(),
            server: self.server.clone(),
            addresses: self.addresses.clone(),
            code: self.code.clone(),
            expires_s: self.expires_s,
        };
        let text = match serde_json::to_vec(&wire) {
            Ok(bytes) => format!("inbox://join/{}", b64(&bytes)),
            Err(_) => return String::new(),
        };
        if text.len() > MAX_BYTES {
            return String::new();
        }
        text
    }
    /// None for anything else, however long.
    pub fn decode(text: &str) -> Option<Invite> {
        if text.len() > MAX_BYTES {
            return None;
        }
        let body = text.trim().strip_prefix("inbox://join/")?;
        let bytes = unb64(body)?;
        if bytes.len() > MAX_BYTES {
            return None;
        }
        let wire: Wire = serde_json::from_slice(&bytes).ok()?;
        let invite = Invite {
            mesh: wire.mesh,
            server: wire.server,
            addresses: wire.addresses,
            code: wire.code,
            expires_s: wire.expires_s,
        };
        (wire.v == 1 && invitation_ok(&invite)).then_some(invite)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    v: u8,
    mesh: String,
    server: Server,
    addresses: Vec<String>,
    code: String,
    expires_s: u64,
}

fn invitation_ok(invite: &Invite) -> bool {
    if !mesh_ok(&invite.mesh)
        || !server_ok(&invite.server)
        || invite.addresses.len() > MAX_ADDRESSES
        || !invite.addresses.iter().all(|address| address_ok(address))
        || !code_ok(&invite.code)
        || invite.expires_s == 0
    {
        return false;
    }
    // A founder's name is the mesh's, so an invitation from one can be checked whole.
    if invite.server.added_by == invite.server.id {
        return invite.mesh.get(2..) == invite.server.id.0.get(2..);
    }
    true
}

/// A code as the service's pairing makes them: base64url, and never empty.
fn code_ok(code: &str) -> bool {
    !code.is_empty() && code.len() <= 64 && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Identity, Kind, List};

    fn key() -> Identity {
        match Identity::generate() {
            Ok((key, _)) => key,
            Err(error) => panic!("no key: {error:?}"),
        }
    }
    fn invitation() -> Invite {
        let me = key();
        let list = List::found(&me, "Mac Studio", Kind::Desktop, 1);
        Invite {
            mesh: list.mesh().to_owned(),
            server: list.servers()[0].clone(),
            addresses: vec!["wss://127.0.0.1:49741".to_owned(), "https://k3j9x.tunnel.example".to_owned()],
            code: "0123456789abcdefghijkl".to_owned(),
            expires_s: 1_800_000_000,
        }
    }
    fn value(bytes: &[u8]) -> serde_json::Value {
        match serde_json::from_slice(bytes) {
            Ok(value) => value,
            Err(error) => panic!("not JSON: {error:?}"),
        }
    }
    fn bytes(value: &serde_json::Value) -> Vec<u8> {
        match serde_json::to_vec(value) {
            Ok(bytes) => bytes,
            Err(error) => panic!("not bytes: {error:?}"),
        }
    }

    #[test]
    fn an_invitation_round_trips() {
        let invite = invitation();
        let text = invite.encode();
        assert!(text.starts_with("inbox://join/"));
        let decoded = match Invite::decode(&text) {
            Some(decoded) => decoded,
            None => panic!("not decoded"),
        };
        assert_eq!(decoded.mesh, invite.mesh);
        assert_eq!(decoded.server, invite.server);
        assert_eq!(decoded.addresses, invite.addresses);
        assert_eq!(decoded.code, invite.code);
        assert_eq!(decoded.expires_s, invite.expires_s);
        assert!(Invite::decode(&format!(" {text}\n")).is_some());
    }

    #[test]
    fn what_cannot_be_written_is_empty() {
        let mut invite = invitation();
        invite.mesh = "m_short".to_owned();
        assert_eq!(invite.encode(), "");
        let mut invite = invitation();
        invite.addresses = (0..MAX_ADDRESSES + 1).map(|at| format!("wss://127.0.0.1:{}", 40000 + at)).collect();
        assert_eq!(invite.encode(), "");
        let mut invite = invitation();
        invite.addresses = vec!["http://127.0.0.1:49741".to_owned()];
        assert_eq!(invite.encode(), "");
        let mut invite = invitation();
        invite.code = "not a code!".to_owned();
        assert_eq!(invite.encode(), "");
        let mut invite = invitation();
        invite.expires_s = 0;
        assert_eq!(invite.encode(), "");
        let mut invite = invitation();
        invite.server.key = key().public();
        assert_eq!(invite.encode(), "");
        let mut invite = invitation();
        invite.mesh = format!("m_{}", "0".repeat(16));
        assert_eq!(invite.encode(), "");
    }

    #[test]
    fn anything_else_is_none() {
        let invite = invitation();
        let text = invite.encode();
        assert!(Invite::decode("https://example.test").is_none());
        assert!(Invite::decode("inbox://join/").is_none());
        assert!(Invite::decode(&"x".repeat(MAX_BYTES + 1)).is_none());
        let body = text.strip_prefix("inbox://join/").unwrap_or_default();
        let wire = value(&unb64(body).unwrap_or_default());
        let mut forged = wire.clone();
        if let Some(slot) = forged.pointer_mut("/server/key") {
            *slot = serde_json::Value::String(key().public().text());
        }
        assert!(Invite::decode(&format!("inbox://join/{}", b64(&bytes(&forged)))).is_none());
        let mut forged = wire;
        if let Some(expires) = forged.get_mut("expires_s") {
            *expires = serde_json::Value::from(0);
        }
        assert!(Invite::decode(&format!("inbox://join/{}", b64(&bytes(&forged)))).is_none());
        for at in 0..text.len() {
            assert!(Invite::decode(&text[..at]).is_none());
        }
        for at in 0..text.len() {
            let mut changed = text.clone().into_bytes();
            changed[at] ^= 0x01;
            if let Ok(changed) = String::from_utf8(changed) {
                let _ignored = Invite::decode(&changed);
            }
        }
    }
}
