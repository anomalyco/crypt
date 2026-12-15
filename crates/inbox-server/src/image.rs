//! Remote images for the web UI, from public addresses only.
//!
//! The rules are the reader's, not written twice: `apps/desktop/src/html.rs`'s `fetch` and
//! `client`, that is https on the standard port, no user name or password, a named public host,
//! no known tracker, every resolved address checked against the app's refusal list, every redirect
//! checked again (at most the reader's 3), no cookies, no referrer, no proxy, the reader's `Mozilla/5.0`,
//! 8 s to connect and 15 s a picture, 5 MB a picture. The fetcher and its resolver live here now;
//! the reader will call them. What the web UI serves on to a browser must also be a picture: the
//! bytes' own first bytes say which type, never the server's claim, and an SVG, which can carry
//! script, is refused.

use std::sync::Arc;
use std::time::Duration;

/// A picture the web UI asked for: what it is and its bytes.
#[derive(Debug)]
pub struct Fetched {
    /// The picture's type from its own first bytes (`image/png`, `image/jpeg`, …), never the
    /// server's `Content-Type`.
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Why the web UI has no picture.
#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    /// The address is not one a message may make the service reach: not https on 443, a user
    /// name or password in it, a local or private host, or a redirect to one of those.
    #[error("refused")]
    Refused,
    /// No answer came: the name didn't resolve, the connection or TLS failed, it took too long,
    /// or the server's status wasn't a success.
    #[error("failed")]
    Failed,
    /// The answer is past the size a picture may be (`MAX_IMAGE`).
    #[error("too large")]
    TooLarge,
    /// The answer is an SVG: an XML document that can carry script, so never served as a picture.
    #[error("scriptable")]
    Scriptable,
    /// The answer is not one of the picture types the web UI shows.
    #[error("not an image")]
    NotImage,
    /// The HTTP client itself couldn't be made (the platform's certificate verifier wouldn't
    /// start), so no picture can be fetched at all.
    #[error("no image client")]
    NoClient,
}

/// Fetches `url` for the web UI, refusing anything a message must not make the service reach and
/// serving only bytes that are a picture.
pub async fn fetch(client: &reqwest::Client, url: &str) -> Result<Fetched, ImageError> {
    if !allowed(url) {
        return Err(ImageError::Refused);
    }
    let mut res = client.get(url).send().await.map_err(|_| ImageError::Failed)?;
    if !res.status().is_success() {
        return Err(ImageError::Failed);
    }
    if res.content_length().is_some_and(|n| n > MAX_IMAGE as u64) {
        return Err(ImageError::TooLarge);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| ImageError::Failed)? {
        if bytes.len() + chunk.len() > MAX_IMAGE {
            return Err(ImageError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    let content_type = match picture_type(&bytes) {
        Some(t) => t,
        None if svg(&bytes) => return Err(ImageError::Scriptable),
        None => return Err(ImageError::NotImage),
    };
    Ok(Fetched { content_type: content_type.to_owned(), bytes })
}

/// The HTTP client `/api/image` fetches with: the reader's client (`apps/desktop/src/html.rs`,
/// `client`) without its fixture mode, its public-only resolver always on.
pub fn client() -> Result<reqwest::Client, ImageError> {
    use rustls_platform_verifier::BuilderVerifierExt;
    let builder = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider())).with_safe_default_protocol_versions().map_err(|_| ImageError::NoClient)?;
    let mut tls = builder.with_platform_verifier().map_err(|_| ImageError::NoClient)?.with_no_client_auth();
    tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    // A redirect goes on only to where the first request could have gone.
    let https_only = reqwest::redirect::Policy::custom(|a| if a.previous().len() >= 3 || a.url().scheme() != "https" || !allowed(a.url().as_str()) { a.stop() } else { a.follow() });
    reqwest::Client::builder()
        .use_preconfigured_tls(tls)
        .redirect(https_only)
        .referer(false)
        .no_proxy()
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0")
        // A name that resolves to the person's own network is refused.
        .dns_resolver(Arc::new(PublicOnly))
        .build()
        .map_err(|_| ImageError::NoClient)
}

/// The most one picture may be: the reader's cap (`MAX_IMAGE`, `apps/desktop/src/html.rs`).
const MAX_IMAGE: usize = 5 * 1024 * 1024;

/// Whether a message may make the service fetch `url`: the app's one web rule
/// (`inbox_domain::web_target`), shared with the reader's Show: https on the standard port, no
/// user name or password, a named public host, never an address or a local name. Each redirect
/// is put to it again, including the same normalized tracker check as native Show.
fn allowed(url: &str) -> bool {
    inbox_domain::web_target(url).is_some() && inbox_domain::url_key(url).is_some_and(|key| !inbox_api::trackers::is_tracker(&key))
}

/// The picture's type from its own first bytes: PNG, JPEG, GIF, WebP, AVIF, BMP and ICO, what the
/// web UI shows. None for anything else, an SVG included.
fn picture_type(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if b.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("image/jpeg");
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        return Some("image/webp");
    }
    if b.get(4..8) == Some(b"ftyp") && b.get(8..12).is_some_and(|t| matches!(t, b"avif" | b"avis")) {
        return Some("image/avif");
    }
    if b.starts_with(b"BM") {
        return Some("image/bmp");
    }
    if b.starts_with(&[0, 0, 1, 0]) {
        return Some("image/x-icon");
    }
    None
}

/// Whether `b` is an SVG document: past a byte-order mark, white space, an XML declaration,
/// comments and a doctype, its first element is `svg` (the test `inbox_html::is_picture` makes).
fn svg(b: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&b[..b.len().min(4096)]).to_ascii_lowercase();
    let mut t = head.trim_start_matches('\u{feff}').trim_start();
    loop {
        if let Some(rest) = t.strip_prefix("<?") {
            t = rest.find("?>").map_or("", |e| &rest[e + 2..]).trim_start();
        } else if let Some(rest) = t.strip_prefix("<!--") {
            t = rest.find("-->").map_or("", |e| &rest[e + 3..]).trim_start();
        } else if let Some(rest) = t.strip_prefix("<!doctype") {
            t = rest.find('>').map_or("", |e| &rest[e + 1..]).trim_start();
        } else {
            break;
        }
    }
    t.starts_with("<svg")
}

/// Resolves names for picture requests, refusing any that resolve to the person's own network
/// (`inbox_domain::refused_address`): a message mustn't make the service probe it, however its
/// addresses are written. The reader's resolver (`apps/desktop/src/html.rs`), here so both use it.
pub struct PublicOnly;

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let found = tokio::task::spawn_blocking(move || {
                use std::net::ToSocketAddrs;
                (host.as_str(), 443).to_socket_addrs().map(|a| a.collect::<Vec<_>>())
            })
            .await
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)??;
            if found.is_empty() || found.iter().any(|a| inbox_domain::refused_address(a.ip())) {
                return Err("refused: the name resolves to a private or local address".into());
            }
            let addrs: reqwest::dns::Addrs = Box::new(found.into_iter());
            Ok(addrs)
        })
    }
}
