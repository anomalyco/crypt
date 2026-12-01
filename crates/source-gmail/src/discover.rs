//! How to add an address: which provider, how to sign in, and the IMAP and SMTP servers. The
//! provider table (`inbox_api::providers`) answers first: the address's domain, or the first MX
//! host that names a provider. A record answers at once where the table trusts its servers (or it
//! has none); where it doesn't, they are looked up first (the provider's autoconfig and
//! Thunderbird's database, https only; SRV per RFC 6186/8314), and its own are the fallback. A
//! domain it doesn't know: autoconfig, SRV, then guesses. All of it within two seconds; what
//! isn't known by then is left out and `complete` is false. Tests call `discover_with` with
//! recorded answers: no live lookups at all.
use std::collections::BTreeMap;
use std::time::Duration;
use inbox_api::providers::{self, Host, Kind, MxPick, Password, Provider, Trust, Username};
pub use inbox_api::provider::{AppPassword, Discovery, DiscoverySource, ProviderKind, Security, ServerSetting, SignIn, UsernameForm};

/// A host name: 253 characters at most, two labels or more of lower-case letters, digits and
/// hyphens (no label empty, over 63 characters, or leading or trailing a hyphen).
fn valid_host(host: &str) -> bool {
    let label = |l: &str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    host.len() <= 253 && host.split('.').count() >= 2 && host.split('.').all(label)
}
/// The record's host on this address's domain, in ASCII; a fixed name as it is; None for the
/// account's own (never filled in, guessed or shown), or a name that isn't one.
fn host_for(host: Host, domain: &str) -> Option<String> {
    match host {
        Host::Fixed(h) => Some(h.to_owned()),
        Host::OnDomain { before, after } => match url::Host::parse(&format!("{before}{domain}{after}")) {
            Ok(url::Host::Domain(h)) => valid_host(&h).then_some(h),
            _ => None,
        },
        Host::PerAccount => None,
    }
}
/// What the record's servers take as the user name: an empty literal one is the person's own.
fn username(form: Username) -> UsernameForm {
    match form {
        Username::Address => UsernameForm::Address,
        Username::LocalPart => UsernameForm::LocalPart,
        Username::Other => UsernameForm::Literal(String::new()),
    }
}
/// Whether the record's servers are looked up first, its own only the fallback (the table's
/// trust rule): they were never reached, or are a pattern.
fn needs_lookup(p: &Provider) -> bool {
    matches!(p.kind, Kind::Imap | Kind::Google) && p.imap.is_some() && p.trust == Trust::Unchecked
}
/// The record's answer: its kind, sign-in, servers and the one reason there are none.
fn answer(address: &str, domain: &str, p: &Provider, source: DiscoverySource, named: bool) -> Discovery {
    let setting = |s: providers::Server| -> Vec<ServerSetting> {
        let Some(host) = host_for(s.host, domain) else { return vec![] };
        vec![ServerSetting { host, port: s.port, security: s.security, username: username(p.username) }]
    };
    let (imap, smtp) = match p.kind {
        Kind::Imap | Kind::Google => (p.imap.map(setting).unwrap_or_default(), p.smtp.map(setting).unwrap_or_default()),
        Kind::Microsoft | Kind::Bridge | Kind::Unsupported => (vec![], vec![]),
    };
    let sign_in = match p.kind {
        Kind::Google => SignIn::Google,
        Kind::Microsoft => SignIn::Microsoft,
        Kind::Imap => match p.password {
            Password::AppPassword | Password::AppPasswordIf2fa => SignIn::Password {
                app_password: Some(AppPassword { provider: p.name.into(), page: p.app_password_url.unwrap_or_default().into(), needs_two_factor: p.password == Password::AppPasswordIf2fa }),
            },
            Password::Account | Password::OauthOnly => SignIn::Password { app_password: None },
        },
        Kind::Bridge | Kind::Unsupported => SignIn::Password { app_password: None },
    };
    let (reason, complete) = match p.kind {
        Kind::Bridge => (Some("bridgeRequired"), true),
        Kind::Unsupported => (Some("noImap"), true),
        Kind::Imap if matches!(p.imap.map(|s| s.host), Some(Host::PerAccount)) => (Some("accountServer"), true),
        Kind::Imap if p.imap.is_some_and(|s| matches!(s.host, Host::OnDomain { .. })) && imap.is_empty() => (Some("notFound"), false),
        Kind::Imap | Kind::Google | Kind::Microsoft => (None, true),
    };
    Discovery {
        address: address.into(),
        provider: match p.kind {
            Kind::Google => ProviderKind::Google,
            Kind::Microsoft => ProviderKind::Microsoft,
            Kind::Imap => ProviderKind::Imap,
            Kind::Bridge | Kind::Unsupported => ProviderKind::Unknown,
        },
        provider_name: named.then(|| p.name.into()),
        provider_id: named.then(|| p.id.into()),
        sign_in,
        imap,
        smtp,
        source,
        complete,
        reason,
    }
}

/// Recorded answers for tests: {"dns": {"MX d": ["host"], "SRV _imaps._tcp.d": [[prio, weight, port, "target"]]},
/// "http": {"url": "body"}, "delay_ms": N, "offline": bool}.
#[derive(Default, serde::Deserialize)]
struct Recorded {
    #[serde(default)]
    dns: BTreeMap<String, Vec<serde_json::Value>>,
    #[serde(default)]
    http: BTreeMap<String, String>,
    #[serde(default)]
    delay_ms: u64,
    #[serde(default)]
    offline: bool,
}
fn recorded() -> Option<Recorded> {
    let p = inbox_source::lab_var_os!("INBOX_TEST_DISCOVERY")?;
    Some(serde_json::from_slice(&std::fs::read(p).ok()?).unwrap_or_default())
}
#[derive(Debug, PartialEq, Eq)]
enum Fail {
    Network,
    Missing,
}
async fn lookup_mx(rec: &Option<Recorded>, domain: &str) -> Result<Vec<String>, Fail> {
    if let Some(r) = rec {
        tokio::time::sleep(Duration::from_millis(r.delay_ms)).await;
        if r.offline {
            return Err(Fail::Network);
        }
        return r.dns.get(&format!("MX {domain}")).map(|v| v.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).ok_or(Fail::Missing);
    }
    let rr = dns::query(domain, 15).await?;
    let mut v: Vec<(u16, String)> = rr.into_iter().filter_map(|r| match r {
        dns::Record::Mx(p, h) => Some((p, h)),
        _ => None,
    }).collect();
    v.sort();
    if v.is_empty() {
        return Err(Fail::Missing);
    }
    Ok(v.into_iter().map(|(_, h)| h).collect())
}
async fn lookup_srv(rec: &Option<Recorded>, name: &str) -> Result<Vec<(u16, u16, String)>, Fail> {
    if let Some(r) = rec {
        tokio::time::sleep(Duration::from_millis(r.delay_ms)).await;
        if r.offline {
            return Err(Fail::Network);
        }
        let v = r.dns.get(&format!("SRV {name}")).ok_or(Fail::Missing)?;
        return Ok(v.iter().filter_map(|x| Some((x[0].as_u64()? as u16, x[2].as_u64()? as u16, x[3].as_str()?.to_owned()))).collect());
    }
    let rr = dns::query(name, 33).await?;
    let mut v: Vec<(u16, std::cmp::Reverse<u16>, u16, String)> = rr.into_iter().filter_map(|r| match r {
        // RFC 2782: a target of "." means the service isn't offered.
        dns::Record::Srv(p, w, port, t) if t != "." && !t.is_empty() && port != 0 => Some((p, std::cmp::Reverse(w), port, t)),
        _ => None,
    }).collect();
    // Lowest priority first, then the heaviest weight.
    v.sort();
    if v.is_empty() {
        return Err(Fail::Missing);
    }
    Ok(v.into_iter().map(|(p, _, port, t)| (p, port, t)).collect())
}
async fn fetch(rec: &Option<Recorded>, url: &str, public: bool) -> Result<String, Fail> {
    if let Some(r) = rec {
        tokio::time::sleep(Duration::from_millis(r.delay_ms)).await;
        if r.offline {
            return Err(Fail::Network);
        }
        return r.http.get(url).cloned().ok_or(Fail::Missing);
    }
    if public && !inbox_domain::public_target(url) {
        return Err(Fail::Missing);
    }
    use rustls_platform_verifier::BuilderVerifierExt;
    let tls = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|_| Fail::Network)?
        .with_platform_verifier()
        .map_err(|_| Fail::Network)?
        .with_no_client_auth();
    let mut builder = reqwest::Client::builder();
    if public {
        builder = builder.dns_resolver(std::sync::Arc::new(crate::http::PublicOnly)).no_proxy();
    }
    let client = builder
        .use_preconfigured_tls(tls)
        // https only, a few redirects, all https.
        .redirect(reqwest::redirect::Policy::custom(move |a| if a.previous().len() >= 3 || a.url().scheme() != "https" || public && !inbox_domain::public_target(a.url().as_str()) { a.stop() } else { a.follow() }))
        .connect_timeout(Duration::from_millis(1500))
        .timeout(Duration::from_millis(1800))
        .build()
        .map_err(|_| Fail::Network)?;
    let r = client.get(url).send().await.map_err(|e| if e.is_connect() || e.is_timeout() { Fail::Network } else { Fail::Missing })?;
    if !r.status().is_success() {
        return Err(Fail::Missing);
    }
    let b = crate::http::bytes(r, 256 * 1024).await.map_err(|_| Fail::Missing)?;
    String::from_utf8(b).map_err(|_| Fail::Missing)
}

/// Thunderbird's autoconfig (config-v1.1.xml): the provider's name, IMAP and SMTP servers.
fn parse_autoconfig(xml: &str) -> Option<(Option<String>, Vec<ServerSetting>, Vec<ServerSetting>)> {
    fn tag<'a>(s: &'a str, name: &str) -> Option<&'a str> {
        let open = s.find(&format!("<{name}"))?;
        let start = open + s[open..].find('>')? + 1;
        let end = start + s[start..].find(&format!("</{name}>"))?;
        Some(s[start..end].trim())
    }
    fn blocks<'a>(s: &'a str, name: &str, kind: &str) -> Vec<&'a str> {
        let mut out = vec![];
        let mut rest = s;
        while let Some(i) = rest.find(&format!("<{name}")) {
            let head_end = match rest[i..].find('>') { Some(e) => i + e, None => break };
            let head = &rest[i..head_end];
            let close = format!("</{name}>");
            let Some(end) = rest[head_end..].find(&close) else { break };
            if head.contains(&format!("type=\"{kind}\"")) {
                out.push(&rest[head_end + 1..head_end + end]);
            }
            rest = &rest[head_end + end + close.len()..];
        }
        out
    }
    fn setting(b: &str) -> Option<ServerSetting> {
        let host = tag(b, "hostname")?.to_ascii_lowercase();
        if host.is_empty() || host.contains(['/', ' ', '%']) {
            return None;
        }
        let port: u16 = tag(b, "port")?.parse().ok()?;
        let security = match tag(b, "socketType")?.to_ascii_uppercase().as_str() {
            "SSL" | "TLS" => Security::Implicit,
            "STARTTLS" => Security::Starttls,
            _ => return None, // never plain
        };
        let username = match tag(b, "username").unwrap_or("%EMAILADDRESS%") {
            "%EMAILADDRESS%" => UsernameForm::Address,
            "%EMAILLOCALPART%" => UsernameForm::LocalPart,
            v => UsernameForm::Literal(v.to_owned()),
        };
        Some(ServerSetting { host, port, security, username })
    }
    if !xml.contains("<clientConfig") {
        return None;
    }
    let name = tag(xml, "displayName").map(|v| v.chars().filter(|c| !c.is_control()).take(80).collect());
    let imap: Vec<_> = blocks(xml, "incomingServer", "imap").into_iter().filter_map(setting).collect();
    let smtp: Vec<_> = blocks(xml, "outgoingServer", "smtp").into_iter().filter_map(setting).collect();
    (!imap.is_empty()).then_some((name, imap, smtp))
}

/// What the lookups found, in today's order: the first autoconfig that reads (its display name
/// and servers), else SRV's servers (implicit TLS first).
#[allow(clippy::type_complexity, reason = "a lookup's answer under its timeout, as tokio::join! hands it over")]
fn found(
    http: [&Result<Result<String, Fail>, tokio::time::error::Elapsed>; 3],
    srv: [&Result<Result<Vec<(u16, u16, String)>, Fail>, tokio::time::error::Elapsed>; 4],
) -> Option<(Option<String>, Vec<ServerSetting>, Vec<ServerSetting>, DiscoverySource)> {
    for answer in http {
        if let Ok(Ok(xml)) = answer
            && let Some((name, imap, smtp)) = parse_autoconfig(xml)
        {
            return Some((name, imap, smtp, DiscoverySource::Autoconfig));
        }
    }
    let settings = |answer: &Result<Result<Vec<(u16, u16, String)>, Fail>, tokio::time::error::Elapsed>, security: Security| -> Vec<ServerSetting> {
        match answer {
            Ok(Ok(v)) => v.iter().map(|(_, port, host)| ServerSetting { host: host.trim_end_matches('.').to_ascii_lowercase(), port: *port, security, username: UsernameForm::Address }).collect(),
            _ => vec![],
        }
    };
    let mut imap = settings(srv[0], Security::Implicit);
    imap.extend(settings(srv[1], Security::Starttls));
    let mut smtp = settings(srv[2], Security::Implicit);
    smtp.extend(settings(srv[3], Security::Starttls));
    (!imap.is_empty()).then_some((None, imap, smtp, DiscoverySource::Srv))
}

/// What can be said with no network: the provider table's answer by domain, else Unknown.
pub fn offline(address: &str) -> Discovery {
    let address = address.trim().to_owned();
    let domain = address.rsplit_once('@').map(|(_, d)| d.trim_end_matches('.').to_ascii_lowercase()).unwrap_or_default();
    match providers::by_domain(&domain) {
        Some(p) => answer(&address, &domain, p, if needs_lookup(p) { DiscoverySource::Autoconfig } else { DiscoverySource::KnownProvider }, true),
        None => Discovery { address, provider: ProviderKind::Unknown, provider_name: None, provider_id: None, sign_in: SignIn::Password { app_password: None }, imap: vec![], smtp: vec![], source: DiscoverySource::Guess, complete: false, reason: Some("offline") },
    }
}
/// Discover an address's provider and settings, within two seconds: the provider table's answer
/// (by domain, then by MX; an unchecked record has its servers looked up first), else the
/// lookups' own answer, else a guess. `public`: another device asks, and only public addresses
/// are asked for its autoconfig.
pub async fn discover(address: &str, public: bool) -> Discovery {
    discover_with(address, public, recorded()).await
}
/// discover, with the answers its lookups get: `rec` (the tests'), or None for live lookups.
#[allow(clippy::type_complexity, reason = "a DNS lookup's result under a timeout, read in one closure")]
async fn discover_with(address: &str, public: bool, rec: Option<Recorded>) -> Discovery {
    let address = address.trim().to_owned();
    let domain = match address.rsplit_once('@') {
        Some((l, d)) if !l.is_empty() && d.contains('.') && !d.contains(['/', ' ', ':']) => d.trim_end_matches('.').to_ascii_lowercase(),
        _ => {
            return Discovery { address, provider: ProviderKind::Unknown, provider_name: None, provider_id: None, sign_in: SignIn::Password { app_password: None }, imap: vec![], smtp: vec![], source: DiscoverySource::Guess, complete: true, reason: Some("invalidAddress") };
        }
    };
    let named = providers::by_domain(&domain);
    // Its servers need no lookup (the table trusts them, or there are none): answer at once.
    if let Some(p) = named
        && !needs_lookup(p)
    {
        return answer(&address, &domain, p, DiscoverySource::KnownProvider, true);
    }
    let budget = Duration::from_millis(1900);
    let enc = url::form_urlencoded::byte_serialize(domain.as_bytes()).collect::<String>();
    let urls = [
        format!("https://autoconfig.{domain}/mail/config-v1.1.xml?emailaddress={}", url::form_urlencoded::byte_serialize(address.as_bytes()).collect::<String>()),
        format!("https://{domain}/.well-known/autoconfig/mail/config-v1.1.xml"),
        format!("https://autoconfig.thunderbird.net/v1.1/{enc}"),
    ];
    let names = [format!("_imaps._tcp.{domain}"), format!("_imap._tcp.{domain}"), format!("_submissions._tcp.{domain}"), format!("_submission._tcp.{domain}")];
    let (own, wellknown, ispdb, mx, imaps, imap, subs, sub) = tokio::join!(
        tokio::time::timeout(budget, fetch(&rec, &urls[0], public)),
        tokio::time::timeout(budget, fetch(&rec, &urls[1], public)),
        tokio::time::timeout(budget, fetch(&rec, &urls[2], public)),
        tokio::time::timeout(budget, lookup_mx(&rec, &domain)),
        tokio::time::timeout(budget, lookup_srv(&rec, &names[0])),
        tokio::time::timeout(budget, lookup_srv(&rec, &names[1])),
        tokio::time::timeout(budget, lookup_srv(&rec, &names[2])),
        tokio::time::timeout(budget, lookup_srv(&rec, &names[3])),
    );
    // How the lookups ended: any answer, network trouble, or out of time.
    fn ended<T>(r: &Result<Result<T, Fail>, tokio::time::error::Elapsed>) -> u8 {
        match r {
            Err(_) => 2,
            Ok(Err(Fail::Network)) => 1,
            _ => 0,
        }
    }
    let states = [ended(&own), ended(&wellknown), ended(&ispdb), ended(&mx), ended(&imaps), ended(&imap), ended(&subs), ended(&sub)];
    let timed_out = states.contains(&2);
    let network = states.iter().filter(|s| **s == 1).count();
    let tried = states.len();
    let offline = network == tried;
    let live = found([&own, &wellknown, &ispdb], [&imaps, &imap, &subs, &sub]);
    // The record's answer with the lookups' servers where they found any (its account-issued
    // server, or a pattern that made no host name, is then not needed; nothing is guessed).
    let with_live = |p: &Provider, named: bool, (_, imap, smtp, source): (Option<String>, Vec<ServerSetting>, Vec<ServerSetting>, DiscoverySource)| {
        let mut out = answer(&address, &domain, p, source, named);
        out.imap = imap;
        out.smtp = smtp;
        if matches!(out.reason, Some("accountServer" | "notFound")) {
            out.reason = None;
            out.complete = true;
        }
        out
    };
    // A domain the table knows but doesn't trust: the lookups answer, else its own servers.
    if let Some(p) = named {
        if let Some(live) = live {
            return with_live(p, true, live);
        }
        return answer(&address, &domain, p, DiscoverySource::Autoconfig, true);
    }
    // MX at a known provider decides who it is (Google Workspace, Microsoft 365, iCloud custom domains, ...).
    if let Ok(Ok(hosts)) = &mx
        && let Some((p, named)) = hosts.iter().find_map(|h| providers::by_mx(h).map(|pick| match pick {
            MxPick::Provider(p) => (p, true),
            MxPick::Servers(p) => (p, false),
        }))
    {
        if !needs_lookup(p) {
            return answer(&address, &domain, p, DiscoverySource::Mx, named);
        }
        if let Some(live) = live {
            return with_live(p, named, live);
        }
        return answer(&address, &domain, p, DiscoverySource::Mx, named);
    }
    let mut d = Discovery { address: address.clone(), provider: ProviderKind::Imap, provider_name: None, provider_id: None, sign_in: SignIn::Password { app_password: None }, imap: vec![], smtp: vec![], source: DiscoverySource::Guess, complete: !timed_out && !offline, reason: if offline { Some("offline") } else if timed_out { Some("timeout") } else { None } };
    if let Some((name, imap, smtp, source)) = live {
        d.provider_name = name;
        d.imap = imap;
        d.smtp = smtp;
        d.source = source;
        return d;
    }
    if offline {
        d.provider = ProviderKind::Unknown;
        return d;
    }
    // Guesses (marked so): the app tests them before using them.
    for h in [format!("imap.{domain}"), format!("mail.{domain}")] {
        d.imap.push(ServerSetting { host: h, port: 993, security: Security::Implicit, username: UsernameForm::Address });
    }
    for (h, p, s) in [(format!("smtp.{domain}"), 465, Security::Implicit), (format!("smtp.{domain}"), 587, Security::Starttls), (format!("mail.{domain}"), 465, Security::Implicit)] {
        d.smtp.push(ServerSetting { host: h, port: p, security: s, username: UsernameForm::Address });
    }
    if d.reason.is_none() {
        d.reason = Some("notFound");
    }
    d
}

/// A small DNS client: one question over UDP to the system's resolver, MX and SRV answers.
mod dns {
    use super::Fail;
    use std::time::Duration;
    pub enum Record {
        Mx(u16, String),
        Srv(u16, u16, u16, String),
        Other,
    }
    fn resolver() -> Option<std::net::SocketAddr> {
        let conf = std::fs::read_to_string("/etc/resolv.conf").ok()?;
        conf.lines().filter_map(|l| l.trim().strip_prefix("nameserver")).filter_map(|v| v.trim().parse::<std::net::IpAddr>().ok()).map(|ip| std::net::SocketAddr::new(ip, 53)).next()
    }
    fn name(buf: &[u8], mut at: usize) -> Option<(String, usize)> {
        let mut out = String::new();
        let mut end = None;
        for _ in 0..64 {
            let len = *buf.get(at)? as usize;
            if len == 0 {
                return Some((if out.is_empty() { ".".into() } else { out }, end.unwrap_or(at + 1)));
            }
            if len & 0xC0 == 0xC0 {
                let ptr = ((len & 0x3F) << 8) | *buf.get(at + 1)? as usize;
                end.get_or_insert(at + 2);
                at = ptr;
                continue;
            }
            let label = buf.get(at + 1..at + 1 + len)?;
            if !out.is_empty() {
                out.push('.');
            }
            out.push_str(&String::from_utf8_lossy(label).to_ascii_lowercase());
            at += 1 + len;
        }
        None
    }
    pub async fn query(domain: &str, qtype: u16) -> Result<Vec<Record>, Fail> {
        let server = resolver().ok_or(Fail::Network)?;
        let id: u16 = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos()) & 0xFFFF) as u16;
        let mut q = vec![(id >> 8) as u8, id as u8, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for label in domain.trim_end_matches('.').split('.') {
            if label.is_empty() || label.len() > 63 {
                return Err(Fail::Missing);
            }
            q.push(label.len() as u8);
            q.extend_from_slice(label.as_bytes());
        }
        q.extend_from_slice(&[0, (qtype >> 8) as u8, qtype as u8, 0, 1]);
        let bind: std::net::SocketAddr = if server.is_ipv6() { "[::]:0".parse().map_err(|_| Fail::Network)? } else { "0.0.0.0:0".parse().map_err(|_| Fail::Network)? };
        let sock = tokio::net::UdpSocket::bind(bind).await.map_err(|_| Fail::Network)?;
        sock.connect(server).await.map_err(|_| Fail::Network)?;
        sock.send(&q).await.map_err(|_| Fail::Network)?;
        let mut buf = vec![0u8; 4096];
        let n = tokio::time::timeout(Duration::from_millis(1500), sock.recv(&mut buf)).await.map_err(|_| Fail::Network)?.map_err(|_| Fail::Network)?;
        let buf = &buf[..n];
        if buf.len() < 12 || buf[0..2] != q[0..2] {
            return Err(Fail::Network);
        }
        let rcode = buf[3] & 0x0F;
        if rcode == 3 {
            return Err(Fail::Missing); // NXDOMAIN
        }
        if rcode != 0 {
            return Err(Fail::Network);
        }
        let qd = u16::from_be_bytes([buf[4], buf[5]]) as usize;
        let an = u16::from_be_bytes([buf[6], buf[7]]) as usize;
        let mut at = 12;
        for _ in 0..qd {
            at = name(buf, at).ok_or(Fail::Network)?.1 + 4;
        }
        let mut out = vec![];
        for _ in 0..an.min(64) {
            let (_, next) = name(buf, at).ok_or(Fail::Network)?;
            let h = buf.get(next..next + 10).ok_or(Fail::Network)?;
            let ty = u16::from_be_bytes([h[0], h[1]]);
            let len = u16::from_be_bytes([h[8], h[9]]) as usize;
            let rdata = next + 10;
            buf.get(rdata..rdata + len).ok_or(Fail::Network)?;
            out.push(match ty {
                15 if len >= 3 => Record::Mx(u16::from_be_bytes([buf[rdata], buf[rdata + 1]]), name(buf, rdata + 2).ok_or(Fail::Network)?.0),
                33 if len >= 7 => Record::Srv(
                    u16::from_be_bytes([buf[rdata], buf[rdata + 1]]),
                    u16::from_be_bytes([buf[rdata + 2], buf[rdata + 3]]),
                    u16::from_be_bytes([buf[rdata + 4], buf[rdata + 5]]),
                    name(buf, rdata + 6).ok_or(Fail::Network)?.0,
                ),
                _ => Record::Other,
            });
            at = rdata + len;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inbox_api::providers::{Kind, Mx, Password, Trust, MX, PROVIDERS};

    fn runtime() -> tokio::runtime::Runtime {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { panic!("no runtime") };
        rt
    }
    /// Recorded answers: one MX host for this domain, and nothing else.
    fn mx_recorded(domain: &str, host: &str) -> Option<Recorded> {
        Some(Recorded { dns: BTreeMap::from([(format!("MX {domain}"), vec![serde_json::Value::String(host.to_owned())])]), ..Default::default() })
    }
    /// What the table says an MX suffix names.
    fn mx_pick(suffix: &str) -> Option<Mx> {
        MX.binary_search_by(|(s, _)| (*s).cmp(suffix)).ok().and_then(|at| MX.get(at)).map(|(_, pick)| *pick)
    }

    /// Every address domain the table gives out answers with that record: its id, kind, sign-in,
    /// servers and reason, by the table's trust.
    #[test]
    fn every_domain_names_its_provider() {
        let rt = runtime();
        let mut domains = 0;
        let mut kinds = [0usize; 5];
        for p in PROVIDERS {
            match p.kind {
                Kind::Imap => kinds[0] += 1,
                Kind::Google => kinds[1] += 1,
                Kind::Microsoft => kinds[2] += 1,
                Kind::Bridge => kinds[3] += 1,
                Kind::Unsupported => kinds[4] += 1,
            }
            for d in p.domains {
                domains += 1;
                let found = rt.block_on(discover_with(&format!("someone@{d}"), false, Some(Recorded::default())));
                assert_eq!(found.provider_id.as_deref(), Some(p.id), "{d}");
                let kind = match p.kind {
                    Kind::Google => ProviderKind::Google,
                    Kind::Microsoft => ProviderKind::Microsoft,
                    Kind::Imap => ProviderKind::Imap,
                    Kind::Bridge | Kind::Unsupported => ProviderKind::Unknown,
                };
                assert_eq!(found.provider, kind, "{d}");
                match p.kind {
                    Kind::Google => assert!(matches!(&found.sign_in, SignIn::Google), "{d}"),
                    Kind::Microsoft => assert!(matches!(&found.sign_in, SignIn::Microsoft), "{d}"),
                    Kind::Imap if matches!(p.password, Password::AppPassword | Password::AppPasswordIf2fa) => {
                        let SignIn::Password { app_password: Some(app) } = &found.sign_in else { panic!("{d}: no app password") };
                        assert_eq!(app.provider, p.name, "{d}");
                        assert_eq!(app.page, p.app_password_url.unwrap_or_default(), "{d}");
                        assert_eq!(app.needs_two_factor, p.password == Password::AppPasswordIf2fa, "{d}");
                    }
                    Kind::Imap | Kind::Bridge | Kind::Unsupported => assert!(matches!(&found.sign_in, SignIn::Password { app_password: None }), "{d}"),
                }
                let reason = match p.kind {
                    Kind::Bridge => Some("bridgeRequired"),
                    Kind::Unsupported => Some("noImap"),
                    Kind::Imap => match p.imap.map(|s| s.host) {
                        Some(Host::PerAccount) => Some("accountServer"),
                        Some(h @ Host::OnDomain { .. }) if host_for(h, d).is_none() => Some("notFound"),
                        _ => None,
                    },
                    Kind::Google | Kind::Microsoft => None,
                };
                assert_eq!(found.reason, reason, "{d}");
                if p.kind == Kind::Imap && matches!(p.imap.map(|s| s.host), Some(Host::Fixed(_))) {
                    assert_eq!(found.imap.len(), 1, "{d}");
                    assert_eq!(found.smtp.len(), 1, "{d}");
                    for s in found.imap.iter().chain(&found.smtp) {
                        assert!(valid_host(&s.host), "{d}: {}", s.host);
                        assert!(!s.host.contains(['<', '>', '*', '%']), "{d}: {}", s.host);
                    }
                }
                if matches!(p.kind, Kind::Bridge | Kind::Unsupported | Kind::Microsoft) {
                    assert!(found.imap.is_empty() && found.smtp.is_empty(), "{d}: a server guess");
                }
                // Nothing is recorded here: a record whose servers are looked up first answers
                // with its own (as Autoconfig), every other at once.
                let source = if needs_lookup(p) { DiscoverySource::Autoconfig } else { DiscoverySource::KnownProvider };
                assert_eq!(found.source, source, "{d}");
            }
        }
        let unchecked = PROVIDERS.iter().filter(|p| p.trust == Trust::Unchecked).count();
        println!("records: {}, domains: {domains}; imap {}, google {}, microsoft {}, bridge {}, unsupported {}; unchecked {unchecked}", PROVIDERS.len(), kinds[0], kinds[1], kinds[2], kinds[3], kinds[4]);
        assert!(domains > 0 && unchecked > 0);
    }

    /// Every MX suffix answers with the record (or servers, or nothing) the table's rule picked
    /// for it; every suffix a loaded record claims is in the table.
    #[test]
    fn every_mx_suffix_names_the_rule_s_record() {
        let rt = runtime();
        let domain = "mx-check.example";
        let (mut claimed, mut business, mut servers, mut unclear) = (0usize, 0usize, 0usize, 0usize);
        for (suffix, pick) in MX {
            let found = rt.block_on(discover_with(&format!("someone@{domain}"), false, mx_recorded(domain, &format!("mx1.{suffix}"))));
            match pick {
                Mx::Provider(i) => {
                    let p = &PROVIDERS[usize::from(*i)];
                    assert_eq!(found.provider_id.as_deref(), Some(p.id), "{suffix}");
                    assert_eq!(found.source, DiscoverySource::Mx, "{suffix}");
                    assert!(p.mx_suffixes.contains(suffix), "{suffix}: {}", p.id);
                    if PROVIDERS.iter().filter(|q| q.mx_suffixes.contains(suffix)).count() == 1 {
                        claimed += 1;
                    } else {
                        business += 1;
                    }
                    if let Some(s) = p.imap
                        && let Host::OnDomain { before, after } = s.host
                    {
                        let want = format!("{before}{domain}{after}");
                        assert_eq!(found.imap.first().map(|s| s.host.as_str()), Some(want.as_str()), "{suffix}: imap");
                    }
                    if let Some(s) = p.smtp
                        && let Host::OnDomain { before, after } = s.host
                    {
                        let want = format!("{before}{domain}{after}");
                        assert_eq!(found.smtp.first().map(|s| s.host.as_str()), Some(want.as_str()), "{suffix}: smtp");
                    }
                    if matches!(p.imap.map(|s| s.host), Some(Host::PerAccount)) {
                        assert!(found.imap.is_empty() && found.smtp.is_empty(), "{suffix}");
                        assert_eq!(found.reason, Some("accountServer"), "{suffix}");
                    }
                }
                Mx::Servers(i) => {
                    servers += 1;
                    let p = &PROVIDERS[usize::from(*i)];
                    assert!(found.provider_id.is_none() && found.provider_name.is_none(), "{suffix}");
                    assert_eq!(found.source, DiscoverySource::Mx, "{suffix}");
                    let host = p.imap.and_then(|s| host_for(s.host, domain));
                    assert_eq!(found.imap.first().map(|s| s.host.clone()), host, "{suffix}");
                }
                Mx::Unclear => {
                    unclear += 1;
                    assert!(found.provider_id.is_none(), "{suffix}");
                    assert_eq!(found.source, DiscoverySource::Guess, "{suffix}");
                }
            }
        }
        // Every claimed suffix is in the table, unless the record is a no-IMAP gateway with no
        // domains of its own (it claims nothing).
        for p in PROVIDERS {
            for suffix in p.mx_suffixes {
                if p.kind == Kind::Unsupported && p.domains.is_empty() {
                    continue;
                }
                assert!(mx_pick(suffix).is_some(), "{}: {suffix}", p.id);
            }
        }
        println!("MX: Provider naming the claimant {claimed}, naming another record {business}; Servers {servers}; Unclear {unclear}");
        assert!(claimed > 0 && business > 0 && servers > 0 && unclear > 0);
    }

    /// A server name on the address's own domain takes that domain, in ASCII; a domain that can't
    /// be a host name gives no server rather than a bad one.
    #[test]
    fn pattern_hosts_take_the_address_domain() {
        let rt = runtime();
        let domain = "bücher.example";
        let ascii = "xn--bcher-kva.example";
        let (mut records, mut checked) = (0usize, 0usize);
        let mut pattern = None;
        for (i, p) in PROVIDERS.iter().enumerate() {
            let Some(server) = p.imap else { continue };
            let Host::OnDomain { before, after } = server.host else { continue };
            records += 1;
            for suffix in p.mx_suffixes {
                if !matches!(mx_pick(suffix), Some(Mx::Provider(n)) if usize::from(n) == i) {
                    continue;
                }
                pattern.get_or_insert(*suffix);
                checked += 1;
                let found = rt.block_on(discover_with(&format!("someone@{domain}"), false, mx_recorded(domain, &format!("mx1.{suffix}"))));
                let want = format!("{before}{ascii}{after}");
                assert_eq!(found.imap.first().map(|s| s.host.as_str()), Some(want.as_str()), "{suffix}");
                assert_eq!(found.reason, None, "{suffix}");
            }
        }
        // A label of 64 characters is no host name.
        let Some(suffix) = pattern else { panic!("no host on the address's domain") };
        let bad = format!("{}.example", "a".repeat(64));
        let found = rt.block_on(discover_with(&format!("someone@{bad}"), false, mx_recorded(&bad, &format!("mx1.{suffix}"))));
        assert!(found.imap.is_empty(), "imap");
        assert_eq!(found.reason, Some("notFound"));
        assert!(!found.complete, "complete");
        println!("records with a host on the domain: {records}, MX suffixes checked: {checked}");
        assert!(records > 0 && checked > 0);
    }

    /// A checked record answers with no lookup at all; a domain the table doesn't know is a guess.
    #[test]
    fn known_domains_answer_at_once() {
        let rt = runtime();
        let mut checked = 0;
        for p in PROVIDERS.iter().filter(|p| p.trust == Trust::Checked) {
            let Some(d) = p.domains.first() else { continue };
            checked += 1;
            let start = std::time::Instant::now();
            let found = rt.block_on(discover_with(&format!("someone@{d}"), false, Some(Recorded { delay_ms: 5000, ..Default::default() })));
            assert_eq!(found.source, DiscoverySource::KnownProvider, "{d}");
            assert!(start.elapsed() < std::time::Duration::from_millis(50), "{d}: {:?}", start.elapsed());
        }
        let found = rt.block_on(discover_with("someone@nobody-knows.example", false, Some(Recorded::default())));
        assert!(found.provider_id.is_none());
        assert_eq!(found.source, DiscoverySource::Guess);
        println!("checked records that answered at once: {checked}");
        assert!(checked > 0);
    }

    /// The answers today's providers gave before the table, field by field: Gmail, Outlook, iCloud,
    /// Yahoo, AOL, Fastmail, Zoho, GMX (both), Yandex, Mail.ru and Proton by domain, and what their
    /// MX hosts named. Two deliberate changes among them: mail.protonmail.ch is Proton Mail for
    /// Business, and mx.zoho.eu answers the European record.
    #[test]
    fn today_s_providers_answer_as_before() {
        struct Want {
            id: &'static str,
            name: &'static str,
            kind: ProviderKind,
            imap: Option<(&'static str, u16, Security)>,
            smtp: Option<(&'static str, u16, Security)>,
            app: Option<(&'static str, bool)>,
            reason: Option<&'static str>,
        }
        let rt = runtime();
        let cases: [(&str, Option<&str>, Want); 20] = [
            ("someone@gmail.com", None, Want { id: "gmail", name: "Gmail", kind: ProviderKind::Google, imap: Some(("imap.gmail.com", 993, Security::Implicit)), smtp: Some(("smtp.gmail.com", 465, Security::Implicit)), app: None, reason: None }),
            ("someone@outlook.com", None, Want { id: "microsoft-outlook", name: "Outlook.com", kind: ProviderKind::Microsoft, imap: None, smtp: None, app: None, reason: None }),
            ("someone@icloud.com", None, Want { id: "icloud", name: "iCloud Mail", kind: ProviderKind::Imap, imap: Some(("imap.mail.me.com", 993, Security::Implicit)), smtp: Some(("smtp.mail.me.com", 587, Security::Starttls)), app: Some(("https://account.apple.com/account/manage/section/security", false)), reason: None }),
            ("someone@yahoo.com", None, Want { id: "yahoo", name: "Yahoo Mail", kind: ProviderKind::Imap, imap: Some(("imap.mail.yahoo.com", 993, Security::Implicit)), smtp: Some(("smtp.mail.yahoo.com", 465, Security::Implicit)), app: Some(("https://login.yahoo.com/account/security", false)), reason: None }),
            ("someone@aol.com", None, Want { id: "aol", name: "AOL Mail", kind: ProviderKind::Imap, imap: Some(("imap.aol.com", 993, Security::Implicit)), smtp: Some(("smtp.aol.com", 465, Security::Implicit)), app: Some(("https://login.aol.com/account/security", false)), reason: None }),
            ("someone@fastmail.com", None, Want { id: "fastmail", name: "Fastmail", kind: ProviderKind::Imap, imap: Some(("imap.fastmail.com", 993, Security::Implicit)), smtp: Some(("smtp.fastmail.com", 465, Security::Implicit)), app: Some(("https://app.fastmail.com/settings/security/apps", false)), reason: None }),
            ("someone@zoho.com", None, Want { id: "zoho-com", name: "Zoho Mail", kind: ProviderKind::Imap, imap: Some(("imap.zoho.com", 993, Security::Implicit)), smtp: Some(("smtp.zoho.com", 465, Security::Implicit)), app: Some(("https://accounts.zoho.com/home#security/app_password", true)), reason: None }),
            ("someone@gmx.com", None, Want { id: "gmx-com", name: "GMX", kind: ProviderKind::Imap, imap: Some(("imap.gmx.com", 993, Security::Implicit)), smtp: Some(("mail.gmx.com", 587, Security::Starttls)), app: Some(("https://www.gmx.com/mail/settings/", true)), reason: None }),
            ("someone@gmx.net", None, Want { id: "gmx-net", name: "GMX", kind: ProviderKind::Imap, imap: Some(("imap.gmx.net", 993, Security::Implicit)), smtp: Some(("mail.gmx.net", 587, Security::Starttls)), app: Some(("https://www.gmx.net/mail/settings/", true)), reason: None }),
            ("someone@yandex.com", None, Want { id: "yandex", name: "Yandex Mail", kind: ProviderKind::Imap, imap: Some(("imap.yandex.com", 993, Security::Implicit)), smtp: Some(("smtp.yandex.com", 465, Security::Implicit)), app: Some(("https://id.yandex.com/security/app-passwords", false)), reason: None }),
            ("someone@mail.ru", None, Want { id: "mail-ru", name: "Mail.ru", kind: ProviderKind::Imap, imap: Some(("imap.mail.ru", 993, Security::Implicit)), smtp: Some(("smtp.mail.ru", 465, Security::Implicit)), app: Some(("https://id.mail.ru/security", false)), reason: None }),
            ("someone@proton.me", None, Want { id: "proton", name: "Proton Mail", kind: ProviderKind::Unknown, imap: None, smtp: None, app: None, reason: Some("bridgeRequired") }),
            ("someone@mx-check.example", Some("aspmx.l.google.com"), Want { id: "google-workspace", name: "Google Workspace", kind: ProviderKind::Google, imap: Some(("imap.gmail.com", 993, Security::Implicit)), smtp: Some(("smtp.gmail.com", 465, Security::Implicit)), app: None, reason: None }),
            ("someone@mx-check.example", Some("x.mail.protection.outlook.com"), Want { id: "microsoft-365", name: "Microsoft 365", kind: ProviderKind::Microsoft, imap: None, smtp: None, app: None, reason: None }),
            ("someone@mx-check.example", Some("mx01.mail.icloud.com"), Want { id: "icloud", name: "iCloud Mail", kind: ProviderKind::Imap, imap: Some(("imap.mail.me.com", 993, Security::Implicit)), smtp: Some(("smtp.mail.me.com", 587, Security::Starttls)), app: Some(("https://account.apple.com/account/manage/section/security", false)), reason: None }),
            ("someone@mx-check.example", Some("in1-smtp.messagingengine.com"), Want { id: "fastmail", name: "Fastmail", kind: ProviderKind::Imap, imap: Some(("imap.fastmail.com", 993, Security::Implicit)), smtp: Some(("smtp.fastmail.com", 465, Security::Implicit)), app: Some(("https://app.fastmail.com/settings/security/apps", false)), reason: None }),
            ("someone@mx-check.example", Some("mx.zoho.com"), Want { id: "zoho-com", name: "Zoho Mail", kind: ProviderKind::Imap, imap: Some(("imap.zoho.com", 993, Security::Implicit)), smtp: Some(("smtp.zoho.com", 465, Security::Implicit)), app: Some(("https://accounts.zoho.com/home#security/app_password", true)), reason: None }),
            ("someone@mx-check.example", Some("mta5.am0.yahoodns.net"), Want { id: "yahoo", name: "Yahoo Mail", kind: ProviderKind::Imap, imap: Some(("imap.mail.yahoo.com", 993, Security::Implicit)), smtp: Some(("smtp.mail.yahoo.com", 465, Security::Implicit)), app: Some(("https://login.yahoo.com/account/security", false)), reason: None }),
            ("someone@mx-check.example", Some("mail.protonmail.ch"), Want { id: "proton-business", name: "Proton Mail for Business", kind: ProviderKind::Unknown, imap: None, smtp: None, app: None, reason: Some("bridgeRequired") }),
            ("someone@mx-check.example", Some("mx.zoho.eu"), Want { id: "zoho-eu", name: "Zoho Mail (Europe)", kind: ProviderKind::Imap, imap: Some(("imap.zoho.eu", 993, Security::Implicit)), smtp: Some(("smtp.zoho.eu", 465, Security::Implicit)), app: Some(("", true)), reason: None }),
        ];
        let count = cases.len();
        for (address, mx, want) in cases {
            let rec = match mx {
                Some(host) => Recorded { dns: BTreeMap::from([("MX mx-check.example".to_owned(), vec![serde_json::Value::String(host.to_owned())])]), ..Default::default() },
                None => Recorded::default(),
            };
            let found = rt.block_on(discover_with(address, false, Some(rec)));
            assert_eq!(found.provider_id.as_deref(), Some(want.id), "{address}");
            assert_eq!(found.provider_name.as_deref(), Some(want.name), "{address}");
            assert_eq!(found.provider, want.kind, "{address}");
            assert_eq!(found.imap.len(), usize::from(want.imap.is_some()), "{address}");
            assert_eq!(found.smtp.len(), usize::from(want.smtp.is_some()), "{address}");
            for (got, want) in [(found.imap.first(), want.imap), (found.smtp.first(), want.smtp)] {
                match (got, want) {
                    (Some(s), Some((host, port, security))) => {
                        assert_eq!((s.host.as_str(), s.port, s.security), (host, port, security), "{address}");
                        assert_eq!(s.username, UsernameForm::Address, "{address}");
                    }
                    (None, None) => {}
                    _ => panic!("{address}: a server"),
                }
            }
            match (&found.sign_in, want.app) {
                (SignIn::Google, None) => assert_eq!(want.kind, ProviderKind::Google, "{address}"),
                (SignIn::Microsoft, None) => assert_eq!(want.kind, ProviderKind::Microsoft, "{address}"),
                (SignIn::Password { app_password: Some(app) }, Some((page, two))) => {
                    assert_eq!(app.page, page, "{address}");
                    assert_eq!(app.needs_two_factor, two, "{address}");
                }
                (SignIn::Password { app_password: None }, None) => {}
                _ => panic!("{address}: sign-in"),
            }
            assert_eq!(found.reason, want.reason, "{address}");
        }
        println!("today's providers: {count} answers");
    }
}
