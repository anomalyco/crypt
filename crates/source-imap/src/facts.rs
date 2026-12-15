//! Round 13 (inboxctl provider-facts): how an account's servers actually behave, read without
//! changing anything: capabilities before and after signing in, the folders and their attributes,
//! APPENDLIMIT, whether MOVE and UIDPLUS answer as documented (on a UID that doesn't exist), and
//! the exact words of a refused sign-in (IMAP and SMTP). Raw IMAP lines, so a server's text is
//! kept as it said it; every text is redacted: no address but the account's own domain's, and
//! that one as *@domain. Never CLOSE (it expunges): UNSELECT, or LOGOUT, which doesn't.
use crate::{Config, Tls};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rustls::{
    ClientConfig, RootCertStore,
    pki_types::{CertificateDer, ServerName, pem::PemObject},
};
use rustls_platform_verifier::BuilderVerifierExt;
use std::{sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::timeout,
};
use zeroize::Zeroizing;

/// (key, value) lines, in order.
pub type Facts = Vec<(String, String)>;
/// The account's SMTP settings, for the refused sign-in there. `secret`: the password (a wrong
/// one is made from it), or why there is none; unused for an OAuth account (a bad token is sent).
pub struct SmtpTarget<'a> {
    pub host: &'a str,
    pub port: u16,
    pub starttls: bool,
    pub at: Option<std::net::IpAddr>,
    pub user: &'a str,
    pub secret: std::result::Result<&'a str, &'a str>,
}
/// An access token that is none, for the refused XOAUTH2 sign-in.
const BAD_TOKEN: &str = "invalid-token-for-facts";
/// A UID no mailbox reaches: a conforming server answers OK and does nothing.
const ABSENT_UID: &str = "4294967295";
const LINE: u64 = 64 * 1024;
const RESPONSE: usize = 1024 * 1024;
type Res<T> = std::result::Result<T, &'static str>;

/// Every address in `text` replaced: `*@domain` when its domain is the account's own, else
/// `<address>`.
pub fn redact(text: &str, domain: &str) -> String {
    let local = |c: char| c.is_alphanumeric() || "._%+-'".contains(c);
    let dom = |c: char| c.is_alphanumeric() || c == '.' || c == '-';
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let (mut i, mut floor) = (0, 0);
    while i < chars.len() {
        if chars[i] == '@' {
            let mut s = i;
            while s > floor && local(chars[s - 1]) {
                s -= 1;
            }
            let mut e = i + 1;
            while e < chars.len() && dom(chars[e]) {
                e += 1;
            }
            while e > i + 1 && matches!(chars[e - 1], '.' | '-') {
                e -= 1;
            }
            if s < i && e > i + 1 {
                let d: String = chars[i + 1..e].iter().collect();
                out.truncate(out.len() - (i - s));
                if !domain.is_empty() && d.eq_ignore_ascii_case(domain) {
                    out.extend(format!("*@{domain}").chars());
                } else {
                    out.extend("<address>".chars());
                }
                i = e;
                floor = e;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out.into_iter().collect()
}
struct Out {
    lines: Facts,
    domain: String,
}
impl Out {
    fn put(&mut self, k: impl Into<String>, v: impl AsRef<str>) {
        self.lines.push((k.into(), redact(v.as_ref(), &self.domain)));
    }
}
/// A server's bytes as one line of text: control characters as spaces, at most 2000 characters.
fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).chars().map(|c| if c.is_control() { ' ' } else { c }).take(2000).collect()
}
fn has(caps: &[String], name: &str) -> bool {
    caps.iter().any(|c| c.eq_ignore_ascii_case(name))
}
fn ok(r: &Resp) -> bool {
    r.tagged.get(..2).is_some_and(|v| v.eq_ignore_ascii_case("OK"))
}
/// `{n}` or `{n+}` at the end of a line: a literal of n bytes follows.
fn literal_len(line: &[u8]) -> Option<usize> {
    let body = line.strip_suffix(b"}")?;
    let open = body.iter().rposition(|&b| b == b'{')?;
    let num = &body[open + 1..];
    let num = num.strip_suffix(b"+").unwrap_or(num);
    if num.is_empty() || num.len() > 9 || !num.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(num).ok()?.parse().ok()
}
trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}
enum Arg<'a> {
    /// Written as it is.
    Text(&'a str),
    /// An IMAP string: quoted when it is printable ASCII, else a literal.
    Str(&'a [u8]),
}
#[derive(Default)]
struct Resp {
    untagged: Vec<Vec<u8>>,
    /// The tagged reply after the tag: "OK ...", "NO ...", "BAD ...".
    tagged: String,
    /// The server's continuation requests (an XOAUTH2 error challenge), as sent.
    continuations: Vec<String>,
}
struct Conn<S> {
    r: BufReader<S>,
    n: u32,
}
impl<S: AsyncRead + AsyncWrite + Unpin> Conn<S> {
    fn new(s: S) -> Self {
        Self { r: BufReader::new(s), n: 0 }
    }
    /// One response: a line and the literals it announces.
    async fn read(&mut self) -> Res<Vec<u8>> {
        let mut out = Vec::new();
        loop {
            let mut line = Vec::new();
            let n = (&mut self.r).take(LINE).read_until(b'\n', &mut line).await.map_err(|_| "read failed")?;
            if n == 0 {
                return Err("connection closed");
            }
            if line.pop() != Some(b'\n') {
                return Err("line too long");
            }
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            let lit = literal_len(&line);
            out.extend_from_slice(&line);
            match lit {
                None if out.len() <= RESPONSE => return Ok(out),
                Some(n) if out.len() + n <= RESPONSE => {
                    out.extend_from_slice(b"\r\n");
                    let at = out.len();
                    out.resize(at + n, 0);
                    self.r.read_exact(&mut out[at..]).await.map_err(|_| "read failed")?;
                }
                _ => return Err("response too long"),
            }
        }
    }
    async fn greeting(&mut self) -> Res<String> {
        timeout(Duration::from_secs(30), self.read()).await.map_err(|_| "no greeting in 30 s")?.map(|g| text(&g))
    }
    async fn write(&mut self, b: &[u8]) -> Res<()> {
        let s = self.r.get_mut();
        s.write_all(b).await.map_err(|_| "write failed")?;
        s.flush().await.map_err(|_| "write failed")
    }
    /// One command: its untagged responses and its tagged reply. A continuation request is
    /// answered with the next of `answers`, else an empty line (which ends a SASL exchange).
    async fn cmd(&mut self, args: &[Arg<'_>], answers: &[&[u8]]) -> Res<Resp> {
        timeout(Duration::from_secs(30), self.run(args, answers)).await.map_err(|_| "no answer in 30 s")?
    }
    async fn run(&mut self, args: &[Arg<'_>], answers: &[&[u8]]) -> Res<Resp> {
        self.n += 1;
        let tag = format!("F{}", self.n);
        let tagged = |line: &[u8]| line.strip_prefix(tag.as_bytes()).and_then(|r| r.strip_prefix(b" ")).map(text);
        let mut resp = Resp::default();
        let mut buf = Zeroizing::new(format!("{tag} ").into_bytes());
        for a in args {
            match a {
                Arg::Text(t) => buf.extend_from_slice(t.as_bytes()),
                Arg::Str(v) if v.iter().all(|b| (0x20..0x7f).contains(b)) => {
                    buf.push(b'"');
                    for &b in v.iter() {
                        if matches!(b, b'"' | b'\\') {
                            buf.push(b'\\');
                        }
                        buf.push(b);
                    }
                    buf.push(b'"');
                }
                Arg::Str(v) => {
                    buf.extend_from_slice(format!("{{{}}}\r\n", v.len()).as_bytes());
                    self.write(&buf).await?;
                    buf.clear();
                    loop {
                        let line = self.read().await?;
                        if line.starts_with(b"+") {
                            break;
                        }
                        if let Some(t) = tagged(&line) {
                            resp.tagged = t;
                            return Ok(resp);
                        }
                        resp.untagged.push(line);
                    }
                    buf.extend_from_slice(v);
                }
            }
        }
        buf.extend_from_slice(b"\r\n");
        self.write(&buf).await?;
        let mut answers = answers.iter();
        loop {
            let line = self.read().await?;
            if line.starts_with(b"+") {
                if resp.continuations.len() >= 4 {
                    return Err("too many continuation requests");
                }
                resp.continuations.push(text(line[1..].strip_prefix(b" ").unwrap_or(&line[1..])));
                let mut a = Zeroizing::new(answers.next().map(|a| a.to_vec()).unwrap_or_default());
                a.extend_from_slice(b"\r\n");
                self.write(&a).await?;
                continue;
            }
            if let Some(t) = tagged(&line) {
                resp.tagged = t;
                return Ok(resp);
            }
            if resp.untagged.len() >= 20_000 {
                return Err("too many responses");
            }
            resp.untagged.push(line);
        }
    }
    /// CAPABILITY, as the server writes it.
    async fn capability(&mut self) -> Res<Vec<String>> {
        let r = self.cmd(&[Arg::Text("CAPABILITY")], &[]).await?;
        r.untagged
            .iter()
            .find_map(|l| {
                let head = l.get(..13)?;
                head.eq_ignore_ascii_case(b"* CAPABILITY ").then(|| text(&l[13..]).split_whitespace().map(str::to_owned).collect())
            })
            .ok_or("no CAPABILITY answer")
    }
}
async fn tls(c: &Config, tcp: TcpStream) -> Res<tokio_rustls::client::TlsStream<TcpStream>> {
    let builder = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|_| "TLS setup failed")?;
    let cfg = if let Some(ca) = &c.test_ca {
        if !c.fixture || !crate::loopback(&c.host) {
            return Err("a test CA is for a test profile's loopback server only");
        }
        let mut roots = RootCertStore::empty();
        roots.add(CertificateDer::from_pem_file(ca).map_err(|_| "test CA unreadable")?).map_err(|_| "test CA unreadable")?;
        builder.with_root_certificates(roots).with_no_client_auth()
    } else {
        builder.with_platform_verifier().map_err(|_| "TLS setup failed")?.with_no_client_auth()
    };
    let name = ServerName::try_from(c.host.clone()).map_err(|_| "host name unusable for TLS")?;
    timeout(Duration::from_secs(15), tokio_rustls::TlsConnector::from(Arc::new(cfg)).connect(name, tcp))
        .await
        .map_err(|_| "TLS timed out")?
        .map_err(|_| "TLS failed")
}
/// A connection, signed out: TLS (implicit, or after STARTTLS), its greeting and, for STARTTLS,
/// the capabilities said in the clear.
async fn open(c: &Config) -> Res<(Conn<Box<dyn Io>>, String, Option<String>)> {
    let address = if c.host.eq_ignore_ascii_case("localhost") { "127.0.0.1" } else { &c.host };
    let connecting = async {
        match c.at.as_slice() {
            [] => TcpStream::connect((address, c.port)).await,
            at => TcpStream::connect(at).await,
        }
    };
    let mut tcp = timeout(Duration::from_secs(15), connecting)
        .await
        .map_err(|_| "connect timed out")?
        .map_err(|_| "connect failed")?;
    let mut clear = None;
    let mut greeting = String::new();
    let starttls = matches!(c.tls, Tls::Starttls);
    if starttls {
        let mut p = Conn::new(tcp);
        greeting = p.greeting().await?;
        let caps = p.capability().await?;
        clear = Some(caps.join(" "));
        if !has(&caps, "STARTTLS") {
            return Err("STARTTLS not advertised");
        }
        if !ok(&p.cmd(&[Arg::Text("STARTTLS")], &[]).await?) {
            return Err("STARTTLS refused");
        }
        // Nothing said before TLS may be read after it.
        if !p.r.buffer().is_empty() {
            return Err("data after STARTTLS");
        }
        tcp = p.r.into_inner();
    }
    let mut conn = Conn::new(Box::new(tls(c, tcp).await?) as Box<dyn Io>);
    if !starttls {
        greeting = conn.greeting().await?;
    }
    Ok((conn, greeting, clear))
}
/// Sign in: LOGIN with the password, or AUTHENTICATE XOAUTH2 with the token (SASL-IR when
/// advertised). None: not tried (LOGINDISABLED).
async fn sign_in(conn: &mut Conn<Box<dyn Io>>, c: &Config, secret: &str, caps: &[String]) -> Res<Option<Resp>> {
    if c.xoauth2 {
        let ir = Zeroizing::new(STANDARD.encode(format!("user={}\x01auth=Bearer {secret}\x01\x01", c.user)));
        let r = if has(caps, "SASL-IR") {
            conn.cmd(&[Arg::Text("AUTHENTICATE XOAUTH2 "), Arg::Text(&ir)], &[]).await?
        } else {
            conn.cmd(&[Arg::Text("AUTHENTICATE XOAUTH2")], &[ir.as_bytes()]).await?
        };
        return Ok(Some(r));
    }
    if has(caps, "LOGINDISABLED") {
        return Ok(None);
    }
    let r = conn.cmd(&[Arg::Text("LOGIN "), Arg::Str(c.user.as_bytes()), Arg::Text(" "), Arg::Str(secret.as_bytes())], &[]).await?;
    Ok(Some(r))
}
/// An XOAUTH2 error challenge, decoded (it is base64 JSON).
fn challenge(r: &Resp) -> Option<String> {
    let c = r.continuations.iter().find(|c| !c.trim().is_empty())?;
    Some(STANDARD.decode(c.trim()).ok().map_or_else(|| c.clone(), |b| text(&b)))
}
/// A LIST line's attributes, delimiter and name, as the server wrote them.
fn list_line(l: &[u8]) -> Option<(String, String, String)> {
    let head = l.get(..7)?;
    if !head.eq_ignore_ascii_case(b"* LIST ") {
        return None;
    }
    let rest = &l[7..];
    let rest = rest.strip_prefix(b"(")?;
    let close = rest.iter().position(|&b| b == b')')?;
    let attrs = text(&rest[..close]);
    let rest = rest[close + 1..].strip_prefix(b" ")?;
    let (delim, rest) = if rest.len() >= 3 && rest[..3].eq_ignore_ascii_case(b"NIL") {
        ("NIL".to_owned(), &rest[3..])
    } else {
        let (v, n) = quoted(rest)?;
        (text(&v), &rest[n..])
    };
    let rest = rest.strip_prefix(b" ")?;
    let name = if rest.starts_with(b"\"") {
        quoted(rest)?.0
    } else if let Some(nl) = rest.windows(2).position(|w| w == b"\r\n")
        && let Some(n) = literal_len(&rest[..nl])
    {
        rest.get(nl + 2..nl + 2 + n)?.to_vec()
    } else {
        rest.iter().take_while(|&&b| b != b' ').copied().collect()
    };
    Some((attrs, delim, text(&name)))
}
/// A quoted string at the start: its content and how many bytes it took.
fn quoted(v: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut i = 1;
    let mut out = vec![];
    if v.first() != Some(&b'"') {
        return None;
    }
    loop {
        match *v.get(i)? {
            b'\\' => {
                out.push(*v.get(i + 1)?);
                i += 2;
            }
            b'"' => return Some((out, i + 1)),
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
}
/// What the server says about the account: `secret` is the password or access token (or why
/// there is none), `domain` the account's own domain. Each part says how it went; none stops the
/// others.
pub async fn provider_facts(c: &Config, secret: std::result::Result<&str, &str>, smtp: Option<SmtpTarget<'_>>, domain: &str) -> Facts {
    let mut out = Out { lines: vec![], domain: domain.to_ascii_lowercase() };
    out.put("imap.host", &c.host);
    out.put("imap.port", c.port.to_string());
    out.put("imap.tls", if matches!(c.tls, Tls::Starttls) { "starttls" } else { "implicit" });
    out.put("imap.auth", if c.xoauth2 { "xoauth2" } else { "login" });
    let disabled = match secret {
        Ok(s) => match session(c, s, &mut out).await {
            Ok(d) => d,
            Err(e) => {
                out.put("imap.failed", e);
                format!("unknown (sign-in not reached: {e})")
            }
        },
        Err(why) => {
            out.put("imap.login", format!("not tried ({why})"));
            format!("unknown ({why})")
        }
    };
    // (a) One wrong sign-in, never retried.
    let wrong = if c.xoauth2 {
        Ok(Zeroizing::new(BAD_TOKEN.to_owned()))
    } else {
        secret.map(|s| Zeroizing::new(format!("{s}x")))
    };
    match wrong {
        Ok(w) => match refused(c, &w).await {
            Ok((r, ch)) => {
                out.put("refusal.imap.wrong_password", r);
                if let Some(ch) = ch {
                    out.put("refusal.imap.wrong_password.challenge", ch);
                }
            }
            Err(e) => out.put("refusal.imap.wrong_password", format!("not seen ({e})")),
        },
        Err(why) => out.put("refusal.imap.wrong_password", format!("not tried ({why})")),
    }
    // (b) SMTP, one wrong sign-in.
    match smtp {
        None => out.put("refusal.smtp.wrong_password", "not tried (no SMTP settings)"),
        Some(t) => {
            out.put("smtp.host", t.host);
            out.put("smtp.port", t.port.to_string());
            out.put("smtp.tls", if t.starttls { "starttls" } else { "implicit" });
            let wrong = if c.xoauth2 { Ok(Zeroizing::new(BAD_TOKEN.to_owned())) } else { t.secret.map(|s| Zeroizing::new(format!("{s}x"))) };
            let v = match wrong {
                Err(why) => format!("not tried ({why})"),
                Ok(w) => match crate::smtp::Smtp::new(t.host, t.port, t.starttls, t.user, &w, c.test_ca.as_deref(), c.fixture, c.xoauth2, t.at) {
                    Err(e) => format!("not tried ({e:?})"),
                    Ok(s) => match s.auth_reply(t.user, &w, c.xoauth2).await {
                        Ok(r) => r,
                        Err(e) => format!("not seen ({e:?})"),
                    },
                },
            };
            out.put("refusal.smtp.wrong_password", v);
        }
    }
    // (c) A protocol turned off is said when the real sign-in itself is refused.
    out.put("refusal.disabled_protocol", disabled);
    out.lines
}
/// The signed-in session. Returns what refusal.disabled_protocol says.
async fn session(c: &Config, secret: &str, out: &mut Out) -> Res<String> {
    let (mut conn, greeting, clear) = open(c).await?;
    out.put("imap.greeting", greeting);
    if let Some(v) = clear {
        out.put("imap.capability.before_starttls", v);
    }
    let pre = conn.capability().await?;
    out.put("imap.capability.before_login", pre.join(" "));
    let Some(login) = sign_in(&mut conn, c, secret, &pre).await? else {
        out.put("imap.login", "not tried (LOGINDISABLED advertised)");
        return Ok("LOGINDISABLED advertised".into());
    };
    out.put("imap.login", &login.tagged);
    if !ok(&login) {
        if let Some(ch) = challenge(&login) {
            out.put("imap.login.challenge", ch);
        }
        return Ok(login.tagged);
    }
    let caps = conn.capability().await?;
    out.put("imap.capability.after_login", caps.join(" "));
    // Folders.
    let special = has(&caps, "SPECIAL-USE");
    let plain = r#"LIST "" "*""#;
    let command = if special { r#"LIST "" "*" RETURN (SPECIAL-USE)"# } else { plain };
    let mut list = conn.cmd(&[Arg::Text(command)], &[]).await?;
    out.put("list.command", command);
    out.put("list.result", &list.tagged);
    if special && !ok(&list) {
        list = conn.cmd(&[Arg::Text(plain)], &[]).await?;
        out.put("list.plain_result", &list.tagged);
    }
    let folders: Vec<_> = list.untagged.iter().filter_map(|l| list_line(l)).collect();
    out.put("folders", folders.len().to_string());
    for (i, (attrs, delim, name)) in folders.iter().enumerate() {
        out.put(format!("folder.{}", i + 1), format!("{name:?} attributes=({attrs}) delimiter={delim}"));
    }
    // APPENDLIMIT: the capability's, else each mailbox's (INBOX and Sent).
    if let Some(n) = caps.iter().find_map(|c| c.get(..12).filter(|h| h.eq_ignore_ascii_case("APPENDLIMIT=")).map(|_| &c[12..])) {
        out.put("appendlimit", format!("{n} (capability: every mailbox)"));
    } else if has(&caps, "APPENDLIMIT") {
        let sent = folders.iter().find(|f| f.0.split_whitespace().any(|a| a.eq_ignore_ascii_case("\\Sent"))).map(|f| f.2.clone());
        for name in std::iter::once("INBOX".to_owned()).chain(sent) {
            let r = conn.cmd(&[Arg::Text("STATUS "), Arg::Str(name.as_bytes()), Arg::Text(" (APPENDLIMIT)")], &[]).await?;
            let said = r.untagged.iter().map(|l| text(l)).find(|l| l.get(..9).is_some_and(|h| h.eq_ignore_ascii_case("* STATUS ")));
            let v = match said.as_deref().and_then(|l| l.rfind('(').map(|at| &l[at..])) {
                Some(v) if ok(&r) => v.to_owned(),
                _ => r.tagged.clone(),
            };
            out.put(format!("appendlimit.{name}"), v);
        }
    } else {
        out.put("appendlimit", "not said");
    }
    // MOVE and UIDPLUS on a UID that doesn't exist: nothing changes.
    let select = conn.cmd(&[Arg::Text("SELECT INBOX")], &[]).await?;
    out.put("select.inbox", &select.tagged);
    if ok(&select) {
        let move_cmd = format!("UID MOVE {ABSENT_UID} INBOX");
        let expunge_cmd = format!("UID EXPUNGE {ABSENT_UID}");
        for (cap, key, cmd) in [("MOVE", "move.uid_move_absent", &move_cmd), ("UIDPLUS", "uidplus.uid_expunge_absent", &expunge_cmd)] {
            if has(&caps, cap) {
                let r = conn.cmd(&[Arg::Text(cmd)], &[]).await?;
                out.put(key, format!("{} (sent: {cmd})", r.tagged));
            } else {
                out.put(key, "not advertised");
            }
        }
        if has(&caps, "UNSELECT") {
            let r = conn.cmd(&[Arg::Text("UNSELECT")], &[]).await?;
            out.put("unselect", &r.tagged);
        } else {
            out.put("unselect", "not advertised (left selected: LOGOUT doesn't expunge, CLOSE would)");
        }
    } else {
        out.put("move.uid_move_absent", "not tried (SELECT refused)");
        out.put("uidplus.uid_expunge_absent", "not tried (SELECT refused)");
    }
    match conn.cmd(&[Arg::Text("LOGOUT")], &[]).await {
        Ok(r) => out.put("logout", &r.tagged),
        Err(e) => out.put("logout", e),
    }
    Ok("not seen".into())
}
/// One sign-in with a wrong password (or a bad token): the tagged reply and, for XOAUTH2, the
/// decoded error challenge.
async fn refused(c: &Config, wrong: &str) -> Res<(String, Option<String>)> {
    let (mut conn, _, _) = open(c).await?;
    let caps = conn.capability().await?;
    let Some(r) = sign_in(&mut conn, c, wrong, &caps).await? else {
        return Err("LOGINDISABLED advertised");
    };
    let said = if ok(&r) { format!("{} (the wrong password was taken)", r.tagged) } else { r.tagged.clone() };
    let _ended = conn.cmd(&[Arg::Text("LOGOUT")], &[]).await;
    Ok((said, challenge(&r)))
}
