//! Mail discovery uses the system's DNS configuration; it never substitutes a public resolver.
use super::Fail;

#[cfg(windows)]
pub(super) use inbox_platform::MailDnsRecord as Record;
#[cfg(not(windows))]
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Record {
    Mx(u16, String),
    Srv(u16, u16, u16, String),
}

#[derive(Default)]
pub(super) struct Resolver {
    #[cfg(not(windows))]
    servers: tokio::sync::OnceCell<Vec<std::net::SocketAddr>>,
}

impl Resolver {
    #[cfg(windows)]
    pub(super) async fn query(&self, domain: &str, ty: u16) -> Result<Vec<Record>, Fail> {
        let domain = inbox_domain::ascii_host(domain).ok_or(Fail::Missing)?;
        tokio::task::spawn_blocking(move || inbox_platform::mail_dns(&domain, ty))
            .await.map_err(|_| Fail::Network)?.map_err(|_| Fail::Network)
    }

    #[cfg(not(windows))]
    pub(super) async fn query(&self, domain: &str, ty: u16) -> Result<Vec<Record>, Fail> {
        let ascii = inbox_domain::ascii_host(domain).ok_or(Fail::Missing)?;
        let domain = ascii.as_str();
        let servers = self.servers.get_or_init(|| async {
            let domain = domain.split_once("._tcp.").map_or(domain, |(_, domain)| domain).to_owned();
            tokio::task::spawn_blocking(move || wire::resolvers(&domain)).await.unwrap_or_default()
        }).await;
        wire::query(servers, domain, ty).await
    }
}

#[cfg(not(windows))]
mod wire {
    use super::{Fail, Record};
    use std::net::{IpAddr, Ipv6Addr, SocketAddr, ToSocketAddrs};
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpStream, UdpSocket};

    fn server(text: &str) -> Option<SocketAddr> {
        if let Ok(ip) = text.parse::<IpAddr>() {
            return Some(SocketAddr::new(ip, 53));
        }
        // Link-local IPv6 servers in resolv.conf may use a named interface (%en0, %eth0).
        let (ip, _) = text.split_once('%')?;
        ip.parse::<Ipv6Addr>().ok()?;
        (text, 53).to_socket_addrs().ok()?.next()
    }

    pub(super) fn resolvers(_domain: &str) -> Vec<SocketAddr> {
        #[cfg(target_os = "macos")]
        if let Ok(config) = std::process::Command::new("/usr/sbin/scutil").arg("--dns").output()
            && config.status.success()
            && let Some(servers) = mac_servers(&String::from_utf8_lossy(&config.stdout), _domain)
        {
            return servers;
        }
        let config = std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
        config.lines().filter_map(|line| {
            let mut words = line.split_whitespace();
            (words.next()? == "nameserver").then(|| server(words.next()?)).flatten()
        }).collect()
    }

    /// Respect the most specific split-DNS domain. Scoped interface-only resolvers and search
    /// suffixes do not apply to an absolute question. Never leak a private suffix to a fallback.
    #[cfg(target_os = "macos")]
    fn mac_servers(config: &str, domain: &str) -> Option<Vec<SocketAddr>> {
        let mut best = None;
        let mut result = Vec::new();
        for block in config.split("DNS configuration (for").next()?.split("resolver #").skip(1) {
            let fields = || block.lines().filter_map(|line| line.split_once(" : ")).map(|(k,v)| (k.trim(), v.trim()));
            let suffix = fields().find(|(k, _)| *k == "domain").map_or("", |(_, v)| v.trim_end_matches('.')).to_ascii_lowercase();
            if !suffix.is_empty() && domain != suffix && !domain.strip_suffix(&suffix).is_some_and(|prefix| prefix.ends_with('.')) {
                continue;
            }
            if best.is_some_and(|len| suffix.len() < len) {
                continue;
            }
            if best != Some(suffix.len()) {
                result.clear();
                best = Some(suffix.len());
            }
            for mut addr in fields().filter(|(key, _)| key.starts_with("nameserver[")).filter_map(|(_, v)| server(v)) {
                if let SocketAddr::V6(v6) = &mut addr
                    && v6.ip().is_unicast_link_local() && v6.scope_id() == 0
                    && let Some(scope) = fields().find(|(key, _)| *key == "if_index").and_then(|(_, v)| v.split_whitespace().next()?.parse().ok())
                {
                    v6.set_scope_id(scope);
                }
                if !result.contains(&addr) {
                    result.push(addr);
                }
            }
        }
        best.map(|_| result)
    }

    fn question(domain: &str, ty: u16) -> Result<Vec<u8>, Fail> {
        let id = uuid::Uuid::new_v4();
        let mut q = vec![id.as_bytes()[0], id.as_bytes()[1], 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for label in domain.split('.') {
            if label.is_empty() || label.len() > 63 || !label.is_ascii() {
                return Err(Fail::Missing);
            }
            q.push(label.len() as u8);
            q.extend_from_slice(label.as_bytes());
        }
        if q.len() - 12 > 254 {
            return Err(Fail::Missing);
        }
        q.push(0);
        q.extend_from_slice(&ty.to_be_bytes());
        q.extend_from_slice(&1u16.to_be_bytes());
        Ok(q)
    }

    // A compression pointer refers backwards. Bound both expanded length and pointer hops.
    fn name(buf: &[u8], mut at: usize) -> Option<(String, usize)> {
        let mut out = String::new();
        let mut end = None;
        for _ in 0..256 {
            let len = usize::from(*buf.get(at)?);
            if len == 0 {
                return Some((out, end.unwrap_or(at + 1)));
            }
            if len & 0xc0 == 0xc0 {
                let ptr = ((len & 0x3f) << 8) | usize::from(*buf.get(at + 1)?);
                if ptr >= at { return None; }
                end.get_or_insert(at + 2);
                at = ptr;
                continue;
            }
            if len > 63 { return None; }
            let label = buf.get(at + 1..at + 1 + len)?;
            if !label.is_ascii() || label.contains(&b'.') { return None; }
            if !out.is_empty() { out.push('.'); }
            out.push_str(std::str::from_utf8(label).ok()?);
            if out.len() > 253 { return None; }
            at += 1 + len;
        }
        None
    }

    fn header(buf: &[u8], q: &[u8]) -> Result<(), Fail> {
        if buf.len() < 12 || buf[..2] != q[..2] || buf[2] & 0xf8 != 0x80 {
            return Err(Fail::Network);
        }
        Ok(())
    }

    fn records(buf: &[u8], q: &[u8], domain: &str, ty: u16) -> Result<Vec<Record>, Fail> {
        header(buf, q)?;
        let (owner, next) = name(buf, 12).ok_or(Fail::Network)?;
        if buf[2] & 2 != 0 || buf[4..6] != [0, 1] || !owner.eq_ignore_ascii_case(domain)
            || buf.get(next..next + 4) != q.get(q.len()-4..)
        {
            return Err(Fail::Network);
        }
        match buf[3] & 15 {
            0 => {}
            3 => return Err(Fail::Missing),
            _ => return Err(Fail::Network),
        }
        let mut owner = owner.to_ascii_lowercase();
        let mut at = next + 4;
        let mut out = Vec::new();
        for _ in 0..u16::from_be_bytes([buf[6], buf[7]]) {
            let (rr_owner, next) = name(buf, at).ok_or(Fail::Network)?;
            let h = buf.get(next..next + 10).ok_or(Fail::Network)?;
            let rr_ty = u16::from_be_bytes([h[0], h[1]]);
            let len = usize::from(u16::from_be_bytes([h[8], h[9]]));
            let start = next + 10;
            at = start + len;
            let data = buf.get(start..at).ok_or(Fail::Network)?;
            if !rr_owner.eq_ignore_ascii_case(&owner) || h[2..4] != [0, 1] { continue; }
            let target = |offset| name(buf, start + offset).filter(|(_, end)| *end == at).map(|(s, _)| s.to_ascii_lowercase()).ok_or(Fail::Network);
            match rr_ty {
                5 => owner = target(0)?,
                15 if ty == 15 && len >= 3 => out.push(Record::Mx(u16::from_be_bytes([data[0], data[1]]), target(2)?)),
                33 if ty == 33 && len >= 7 => out.push(Record::Srv(
                    u16::from_be_bytes([data[0], data[1]]), u16::from_be_bytes([data[2], data[3]]),
                    u16::from_be_bytes([data[4], data[5]]), target(6)?,
                )),
                _ => {}
            }
        }
        Ok(out)
    }

    async fn exchange(server: SocketAddr, q: &[u8], domain: &str, ty: u16) -> Result<Vec<Record>, Fail> {
        let socket = UdpSocket::bind(if server.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" }).await.map_err(|_| Fail::Network)?;
        socket.connect(server).await.map_err(|_| Fail::Network)?;
        socket.send(q).await.map_err(|_| Fail::Network)?;
        let mut buf = vec![0; 4096];
        let n = socket.recv(&mut buf).await.map_err(|_| Fail::Network)?;
        buf.truncate(n);
        header(&buf, q)?;
        if buf[2] & 2 != 0 {
            let mut tcp = TcpStream::connect(server).await.map_err(|_| Fail::Network)?;
            tcp.write_u16(q.len() as u16).await.map_err(|_| Fail::Network)?;
            tcp.write_all(q).await.map_err(|_| Fail::Network)?;
            let n = tcp.read_u16().await.map_err(|_| Fail::Network)?;
            buf.resize(usize::from(n), 0);
            tcp.read_exact(&mut buf).await.map_err(|_| Fail::Network)?;
        }
        records(&buf, q, domain, ty)
    }

    pub(super) async fn query(servers: &[SocketAddr], domain: &str, ty: u16) -> Result<Vec<Record>, Fail> {
        let q = question(domain, ty)?;
        let deadline = tokio::time::Instant::now() + Duration::from_millis(1650);
        for (i, server) in servers.iter().enumerate() {
            let budget = deadline.saturating_duration_since(tokio::time::Instant::now()) / (servers.len() - i) as u32;
            match tokio::time::timeout(budget, exchange(*server, &q, domain, ty)).await {
                Ok(Err(Fail::Network)) | Err(_) => continue,
                Ok(result) => return result,
            }
        }
        Err(Fail::Network)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[cfg(target_os = "macos")]
        #[test]
        fn split_dns_uses_only_the_most_specific_resolvers() {
            let config = "resolver #1\n  nameserver[0] : 192.0.2.1\nresolver #2\n  domain : Example.ORG.\n  nameserver[0] : 192.0.2.2\n  nameserver[1] : 192.0.2.3\nDNS configuration (for scoped queries)\nresolver #1\n  nameserver[0] : 192.0.2.4";
            let hosts = |domain| mac_servers(config, domain).unwrap_or_default().into_iter().map(|s| s.ip().to_string()).collect::<Vec<_>>();
            assert_eq!(hosts("work.example.org"), ["192.0.2.2", "192.0.2.3"]);
            assert_eq!(hosts("otherexample.org"), ["192.0.2.1"]);
        }

        #[tokio::test]
        async fn truncated_udp_retries_over_tcp_on_the_available_resolver() -> std::io::Result<()> {
            let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            let addr = tcp.local_addr()?;
            let udp = UdpSocket::bind(addr).await?;
            let silent = UdpSocket::bind("127.0.0.1:0").await?;
            let servers = [silent.local_addr()?, addr];
            let domain = "_imaps._tcp.mail.example";
            let serve = async {
                let mut q = [0; 512];
                let (n, peer) = udp.recv_from(&mut q).await?;
                let mut reply = q[..n].to_vec();
                reply[2] = 0x83;
                udp.send_to(&reply, peer).await?;
                let (mut stream, _) = tcp.accept().await?;
                assert_eq!(usize::from(stream.read_u16().await?), n);
                let mut second = vec![0; n];
                stream.read_exact(&mut second).await?;
                assert_eq!(&q[..n], second);
                reply[2] = 0x81;
                reply[7] = 1;
                reply.extend_from_slice(&[0xc0,12, 0,33, 0,1, 0,0,0,60, 0,8, 0,1, 0,9, 3,225, 0xc0,24]);
                stream.write_u16(reply.len() as u16).await?;
                stream.write_all(&reply).await
            };
            let (served, got) = tokio::join!(serve, query(&servers, domain, 33));
            served?;
            assert_eq!(got, Ok(vec![Record::Srv(1,9,993,"mail.example".into())]));
            Ok(())
        }

        #[test]
        fn malformed_names_and_mismatched_questions_are_rejected() -> Result<(), Fail> {
            let mut q = question("mail.example", 15)?;
            let mut r = q.clone();
            r[2] = 0x81;
            r[7] = 1;
            r.extend_from_slice(&[0xc0,12, 0,15, 0,1, 0,0,0,1, 0,3, 0,1, 0xc0,12]);
            assert_eq!(records(&r,&q,"mail.example",15), Err(Fail::Network)); // target overran RDLENGTH
            q[0] ^= 1;
            assert!(header(&r,&q).is_err());
            assert!(name(&[0xc0,0],0).is_none());
            Ok(())
        }
    }
}
