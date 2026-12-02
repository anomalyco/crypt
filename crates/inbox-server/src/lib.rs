//! The background service: one engine per profile, served to every client (the desktop app, the
//! web UI, a phone) over loopback HTTP and WebSocket. Remote access goes through OpenTunnel.
pub mod auth;
pub mod connections;
pub mod feedback;
pub mod guard;
pub mod http;
pub mod hub;
pub mod image;
pub mod local;
pub mod mesh;
pub mod pairing;
pub mod registration;
pub mod service;
pub mod tunnel;
pub mod web;
pub mod agents;

pub use inbox_api::wire::PROTOCOL;
/// The fixed username.
pub const USERNAME: &str = "inbox";
/// The port asked for first.
pub const PORT: u16 = 49731;
