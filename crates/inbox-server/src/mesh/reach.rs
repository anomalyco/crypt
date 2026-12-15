//! The addresses this server is at, and what this computer is.
//!
//! All of it is the system's own word, asked of its own commands with fixed arguments and read with a
//! cap and a limit. Nothing here runs because of a request: the listener's and the offers' own timers
//! ask, and only while they have a reason to.

#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::process::Stdio;
use std::time::Duration;

use inbox_mesh::Kind;
use tokio::io::AsyncReadExt as _;

/// How long a command may take, and the most it may say.
const WAIT: Duration = Duration::from_secs(3);
const SAID: u64 = 4 * 1024 * 1024;
/// The port asked for first; then the next twenty.
pub const PORT: u16 = 49741;
pub const PORTS: u16 = 20;
/// The longest name of a computer, as the list takes one.
const NAME: usize = 64;

/// Where the addresses come from.
#[derive(Clone, Debug, Default)]
pub enum Place {
    #[default]
    System,
    /// Tests: loopback stands in for the tailnet.
    #[cfg(feature = "lab")]
    Lab(Lab),
}

/// What a test says in the system's place.
#[cfg(feature = "lab")]
#[derive(Clone, Debug, Default)]
pub struct Lab {
    /// Listens on 127.0.0.1 as if it were the tailnet's; any port when `port` is 0.
    pub port: u16,
    pub machine: String,
    pub name: String,
    /// The same person's other computers.
    pub others: std::sync::Arc<std::sync::Mutex<Vec<SocketAddr>>>,
}

impl Place {
    /// The system's; in a test build, loopback's when INBOX_TEST_MESH_PORT asks for it.
    pub fn find() -> Place {
        #[cfg(feature = "lab")]
        if let Some(port) = inbox_engine::lab_var!("INBOX_TEST_MESH_PORT").ok().and_then(|v| v.parse().ok()) {
            let said = |name: std::result::Result<String, std::env::VarError>, or: &str| name.unwrap_or_else(|_| or.to_owned());
            let others = said(inbox_engine::lab_var!("INBOX_TEST_MESH_OTHERS"), "");
            return Place::Lab(Lab {
                port,
                machine: said(inbox_engine::lab_var!("INBOX_TEST_MESH_MACHINE"), "lab"),
                name: said(inbox_engine::lab_var!("INBOX_TEST_MESH_NAME"), "Lab Mac"),
                others: std::sync::Arc::new(std::sync::Mutex::new(others.split(',').filter_map(|a| a.parse().ok()).collect())),
            });
        }
        Place::System
    }

    /// The ports to try, in order.
    pub fn ports(&self) -> Vec<u16> {
        match self {
            Place::System => (0..=PORTS).map(|n| PORT.saturating_add(n)).collect(),
            #[cfg(feature = "lab")]
            Place::Lab(lab) if lab.port == 0 => vec![0],
            #[cfg(feature = "lab")]
            Place::Lab(lab) => (0..=PORTS).map(|n| lab.port.saturating_add(n)).collect(),
        }
    }

    /// The addresses to listen on now. Never every address, and never one that isn't this
    /// computer's on the tailnet or (when allowed) the local network.
    pub async fn addresses(&self, reach: inbox_api::mesh::Reach) -> Vec<Ipv4Addr> {
        match self {
            Place::System => system_addresses(reach).await,
            #[cfg(feature = "lab")]
            Place::Lab(_) => if reach.tailnet { vec![Ipv4Addr::LOCALHOST] } else { vec![] },
        }
    }

    /// Whether a connection taken at `here` may come from `from`. The system takes what is addressed
    /// to a tunnel's address from any interface: the answer to a tailnet address goes back through
    /// the tailnet, so one that finished its handshake came that way.
    pub fn may_come(&self, here: IpAddr, from: IpAddr) -> bool {
        #[cfg(feature = "lab")]
        if matches!(self, Place::Lab(_)) {
            return here.is_loopback() && from.is_loopback();
        }
        match (via(here), via(from)) {
            (Some(here), Some(from)) => here == from,
            _ => false,
        }
    }

    /// Whether another server's address is one to ask (or to show): on the tailnet, or the local
    /// network while this one is on it too. Whatever a member says of itself, never this computer's
    /// loopback, and nothing outside.
    pub fn may_ask(&self, address: SocketAddr, reach: inbox_api::mesh::Reach) -> bool {
        #[cfg(feature = "lab")]
        if matches!(self, Place::Lab(_)) {
            return address.ip().is_loopback() && address.port() != 0;
        }
        address.port() >= 1024
            && match via(address.ip()) {
                Some(inbox_api::mesh::Via::Tailnet) => true,
                Some(inbox_api::mesh::Via::Lan) => reach.lan,
                _ => false,
            }
    }

    /// How an address of another server's is reached, when it is one to name at all.
    pub fn via(&self, address: IpAddr) -> Option<inbox_api::mesh::Via> {
        #[cfg(feature = "lab")]
        if matches!(self, Place::Lab(_)) {
            return address.is_loopback().then_some(inbox_api::mesh::Via::Tailnet);
        }
        via(address)
    }

    /// The same person's other computers on the tailnet, that are there now; None when it can't be
    /// told, and then nothing is offered to anyone.
    pub async fn own_computers(&self) -> Option<Vec<Ipv4Addr>> {
        match self {
            Place::System => tailnet().await.map(|t| t.others),
            #[cfg(feature = "lab")]
            Place::Lab(_) => Some(vec![Ipv4Addr::LOCALHOST]),
        }
    }

    /// Where to look for an offer on one of them.
    pub fn offered_at(&self, computer: Ipv4Addr) -> Vec<SocketAddr> {
        match self {
            Place::System => (0..4).map(|n| SocketAddr::from((computer, PORT + n))).collect(),
            #[cfg(feature = "lab")]
            Place::Lab(lab) => lab.others.lock().unwrap_or_else(|p| p.into_inner()).iter().copied().filter(|a| a.ip() == IpAddr::V4(computer)).collect(),
        }
    }

    pub async fn computer(&self) -> Computer {
        match self {
            Place::System => computer().await,
            #[cfg(feature = "lab")]
            Place::Lab(lab) => Computer { machine: Some(lab.machine.clone()), name: clean(&lab.name), kind: Kind::Desktop },
        }
    }
}

/// What this computer is.
#[derive(Clone, Debug)]
pub struct Computer {
    /// Its own id, which no other has; None when it can't be read.
    pub machine: Option<String>,
    pub name: String,
    pub kind: Kind,
}

/// How an address is reached: the tailnet's range, or a private network's.
pub fn via(address: IpAddr) -> Option<inbox_api::mesh::Via> {
    let IpAddr::V4(ip) = address else { return None };
    let [a, b, ..] = ip.octets();
    if a == 100 && (64..128).contains(&b) {
        return Some(inbox_api::mesh::Via::Tailnet);
    }
    ip.is_private().then_some(inbox_api::mesh::Via::Lan)
}

/// A name as it is kept and shown: no control characters, trimmed, not long, never empty.
pub fn clean(name: &str) -> String {
    // Nothing that turns the text around it, either: it is shown beside words of the app's own.
    let hidden = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    let kept: String = name.chars().filter(|c| !hidden(*c)).take(NAME).collect();
    let kept = kept.trim();
    if kept.is_empty() { "Mac".to_owned() } else { kept.to_owned() }
}

/// What one of the system's commands says: its own program, by its whole path or by its name, with
/// fixed arguments.
async fn say(program: &str, args: &[&str]) -> Option<String> {
    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        // The tailnet's app is its command too, when told so.
        .env("TAILSCALE_BE_CLI", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(not(target_os = "windows"))]
    command.current_dir("/");
    // CREATE_NO_WINDOW: no console window flashes over the app's own while a command is asked.
    #[cfg(target_os = "windows")]
    command.current_dir(std::env::temp_dir()).creation_flags(0x0800_0000);
    let mut asked = command.spawn().ok()?;
    let mut said = asked.stdout.take()?.take(SAID);
    let mut text = String::new();
    let heard = async {
        said.read_to_string(&mut text).await.ok()?;
        asked.wait().await.ok().filter(std::process::ExitStatus::success).map(|_| ())
    };
    tokio::time::timeout(WAIT, heard).await.ok()??;
    Some(text)
}

#[cfg(target_os = "macos")]
async fn computer() -> Computer {
    let (platform, name, power) = tokio::join!(say("/usr/sbin/ioreg", &["-rd1", "-c", "IOPlatformExpertDevice"]), say("/usr/sbin/scutil", &["--get", "ComputerName"]), say("/usr/bin/pmset", &["-g", "batt"]));
    let machine = platform.as_deref().and_then(platform_id);
    let kind = if power.is_some_and(|p| p.contains("InternalBattery")) { Kind::Portable } else { Kind::Desktop };
    Computer { machine, name: clean(&name.unwrap_or_default()), kind }
}

#[cfg(target_os = "linux")]
async fn computer() -> Computer {
    let machine = tokio::fs::read_to_string("/etc/machine-id").await.ok().map(|id| id.trim().to_owned()).filter(|id| id.len() >= 16);
    let name = tokio::fs::read_to_string("/etc/hostname").await.unwrap_or_default();
    // A laptop shows its battery as BAT0 or BAT1.
    let portable = tokio::fs::try_exists("/sys/class/power_supply/BAT0").await.unwrap_or(false)
        || tokio::fs::try_exists("/sys/class/power_supply/BAT1").await.unwrap_or(false);
    Computer { machine, name: clean(&name), kind: if portable { Kind::Portable } else { Kind::Desktop } }
}

#[cfg(target_os = "windows")]
async fn computer() -> Computer {
    let (machine, name, portable) = inbox_platform::machine_id_and_name().unwrap_or_default();
    Computer { machine, name: clean(&name), kind: if portable { Kind::Portable } else { Kind::Desktop } }
}

/// The platform's own id in ioreg's words.
#[cfg(target_os = "macos")]
fn platform_id(text: &str) -> Option<String> {
    let line = text.lines().find(|l| l.contains("\"IOPlatformUUID\""))?;
    let id = line.split_once('=')?.1.trim().trim_matches('"');
    (id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')).then(|| id.to_owned())
}

/// One interface as the system lists it.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[derive(Debug, Default, PartialEq, Eq)]
struct Interface {
    up: bool,
    point_to_point: bool,
    broadcast: bool,
    addresses: Vec<Ipv4Addr>,
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
async fn system_addresses(reach: inbox_api::mesh::Reach) -> Vec<Ipv4Addr> {
    if !reach.tailnet && !reach.lan {
        return vec![];
    }
    let Some(listed) = interfaces().await else { return vec![] };
    let mut tunnels = tunnel_addresses(&listed);
    // Other tunnels use the tailnet's range too: what the tailnet says is its own narrows it.
    if reach.tailnet
        && tunnels.len() > 1
        && let Some(t) = tailnet().await
    {
        tunnels.retain(|a| t.own.contains(a));
    }
    let mut all = if reach.tailnet { tunnels } else { vec![] };
    if reach.lan {
        all.extend(lan_addresses(&listed));
    }
    all
}

#[cfg(target_os = "windows")]
async fn system_addresses(reach: inbox_api::mesh::Reach) -> Vec<Ipv4Addr> {
    if !reach.tailnet && !reach.lan {
        return vec![];
    }
    let mut all = vec![];
    // The tailnet's own addresses, which its command already keeps to the tailnet's range.
    if reach.tailnet
        && let Some(t) = tailnet().await
    {
        all.extend(t.own);
    }
    if reach.lan
        && let Some(text) = say("ipconfig.exe", &[]).await
    {
        all.extend(ipconfig(&text));
    }
    all
}

/// The interfaces as the system lists them.
#[cfg(target_os = "macos")]
async fn interfaces() -> Option<BTreeMap<String, Interface>> {
    say("/sbin/ifconfig", &["-a"]).await.map(|t| ifconfig(&t))
}

/// ip's words, from where it is: /sbin/ip is not on every system, and the one on the path answers.
#[cfg(target_os = "linux")]
async fn interfaces() -> Option<BTreeMap<String, Interface>> {
    let program = if tokio::fs::try_exists("/sbin/ip").await.unwrap_or(false) { "/sbin/ip" } else { "ip" };
    say(program, &["-4", "-o", "addr", "show"]).await.map(|t| ip_addr(&t))
}

/// The tailnet's range, on a tunnel.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn tunnel_addresses(listed: &BTreeMap<String, Interface>) -> Vec<Ipv4Addr> {
    let tunnel = |name: &str, i: &Interface| i.up && (name.starts_with("utun") && i.point_to_point || name.starts_with("tailscale"));
    let all = listed.iter().filter(|(name, i)| tunnel(name, i)).flat_map(|(_, i)| i.addresses.iter().copied());
    all.filter(|a| via(IpAddr::V4(*a)) == Some(inbox_api::mesh::Via::Tailnet)).collect()
}

/// A private network's, on an interface of the computer's own: not a virtual machine's bridge.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn lan_addresses(listed: &BTreeMap<String, Interface>) -> Vec<Ipv4Addr> {
    let own = |name: &str, i: &Interface| i.up && i.broadcast && !i.point_to_point && ["en", "eth", "wl"].iter().any(|p| name.starts_with(p));
    let all = listed.iter().filter(|(name, i)| own(name, i)).flat_map(|(_, i)| i.addresses.iter().copied());
    all.filter(|a| via(IpAddr::V4(*a)) == Some(inbox_api::mesh::Via::Lan)).collect()
}

/// ifconfig's words.
#[cfg(target_os = "macos")]
fn ifconfig(text: &str) -> BTreeMap<String, Interface> {
    let mut all = BTreeMap::new();
    let mut at: Option<String> = None;
    for line in text.lines() {
        if !line.starts_with([' ', '\t']) {
            let Some((name, rest)) = line.split_once(':') else { continue };
            let flags: Vec<&str> = rest.split_once('<').and_then(|(_, f)| f.split_once('>')).map(|(f, _)| f.split(',').collect()).unwrap_or_default();
            let has = |f: &str| flags.contains(&f);
            all.insert(name.to_owned(), Interface { up: has("UP") && has("RUNNING"), point_to_point: has("POINTOPOINT"), broadcast: has("BROADCAST"), addresses: vec![] });
            at = Some(name.to_owned());
            continue;
        }
        let mut words = line.split_whitespace();
        if words.next() == Some("inet")
            && let Some(address) = words.next().and_then(|a| a.parse().ok())
            && let Some(interface) = at.as_ref().and_then(|name| all.get_mut(name))
        {
            interface.addresses.push(address);
        }
    }
    all
}

/// The words of ip -4 -o addr show: what it lists is up, and a broadcast says "brd".
#[cfg(target_os = "linux")]
fn ip_addr(text: &str) -> BTreeMap<String, Interface> {
    let mut all: BTreeMap<String, Interface> = BTreeMap::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [_, name, "inet", address, ..] = words.as_slice() else { continue };
        let Some(address) = address.split('/').next().and_then(|a| a.parse().ok()) else { continue };
        let interface = all.entry((*name).to_owned()).or_default();
        interface.up = true;
        interface.broadcast |= words.contains(&"brd");
        interface.point_to_point |= words.contains(&"peer");
        interface.addresses.push(address);
    }
    all
}

/// ipconfig's words: this computer's own adapters, never a virtual machine's or a tunnel's.
#[cfg(target_os = "windows")]
fn ipconfig(text: &str) -> Vec<Ipv4Addr> {
    // The adapters whose addresses are not this computer's own.
    const ELSEWHERE: [&str; 7] = ["WSL", "Hyper-V", "vEthernet", "Tailscale", "VMware", "VirtualBox", "Loopback"];
    let mut all = vec![];
    let mut elsewhere = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        // An adapter's heading is not indented and ends with ':'; its own lines follow it.
        if !line.starts_with([' ', '\t']) {
            if line.trim_end().ends_with(':') {
                elsewhere = ELSEWHERE.iter().any(|adapter| line.contains(adapter));
            }
            continue;
        }
        if elsewhere {
            continue;
        }
        let Some((_, labelled)) = line.split_once("IPv4") else { continue };
        let Some((_, said)) = labelled.split_once(':') else { continue };
        let Some(address) = said.trim().split([' ', '(']).next().and_then(|a| a.parse().ok()) else { continue };
        if via(IpAddr::V4(address)) == Some(inbox_api::mesh::Via::Lan) {
            all.push(address);
        }
    }
    all
}

/// What the tailnet says of this computer and the same person's others.
struct Tailnet {
    own: Vec<Ipv4Addr>,
    others: Vec<Ipv4Addr>,
}

/// The tailnet's own command, where it is installed.
#[cfg(target_os = "macos")]
const TAILSCALE: [&str; 4] = ["/Applications/Tailscale.app/Contents/MacOS/Tailscale", "/opt/homebrew/bin/tailscale", "/usr/local/bin/tailscale", "/usr/bin/tailscale"];

/// The tailnet's own command, where it is installed.
#[cfg(target_os = "linux")]
const TAILSCALE: [&str; 3] = ["/usr/bin/tailscale", "/usr/local/bin/tailscale", "/snap/bin/tailscale"];

/// The tailnet's own command, where its installer puts it.
#[cfg(target_os = "windows")]
const TAILSCALE: [&str; 2] = [r"C:\Program Files\Tailscale\tailscale.exe", r"C:\Program Files (x86)\Tailscale\tailscale.exe"];

/// The tailnet's own command as the path finds it, where no whole path is there.
#[cfg(target_os = "linux")]
const TAILSCALE_ON_PATH: &str = "tailscale";

/// The tailnet's own command as the path finds it, where no whole path is there.
#[cfg(target_os = "windows")]
const TAILSCALE_ON_PATH: &str = "tailscale.exe";

async fn tailnet() -> Option<Tailnet> {
    for program in TAILSCALE {
        if tokio::fs::try_exists(program).await.unwrap_or(false)
            && let Some(text) = say(program, &["status", "--json"]).await
            && let Some(found) = read_tailnet(&text)
        {
            return Some(found);
        }
    }
    // The one the path finds, where no whole path was there to look for.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    if let Some(text) = say(TAILSCALE_ON_PATH, &["status", "--json"]).await
        && let Some(found) = read_tailnet(&text)
    {
        return Some(found);
    }
    None
}

/// One person's computers only: a tagged one is nobody's, and one shared from another tailnet has
/// another user.
fn read_tailnet(text: &str) -> Option<Tailnet> {
    use serde_json::Value;
    let all: Value = serde_json::from_str(text).ok()?;
    if all.get("BackendState")?.as_str()? != "Running" {
        return None;
    }
    let tagged = |node: &Value| node.get("Tags").and_then(Value::as_array).is_some_and(|t| !t.is_empty());
    let addresses = |node: &Value| -> Vec<Ipv4Addr> {
        let all = node.get("TailscaleIPs").and_then(Value::as_array);
        let all = all.into_iter().flatten().filter_map(|a| a.as_str()?.parse::<Ipv4Addr>().ok());
        all.filter(|a| via(IpAddr::V4(*a)) == Some(inbox_api::mesh::Via::Tailnet)).take(4).collect()
    };
    let me = all.get("Self")?;
    let user = me.get("UserID")?.as_u64()?;
    let own = addresses(me);
    let others = if tagged(me) || user == 0 {
        vec![]
    } else {
        let peers = all.get("Peer").and_then(Value::as_object);
        let same = |p: &&Value| p.get("UserID").and_then(Value::as_u64) == Some(user) && !tagged(p) && p.get("Online").and_then(Value::as_bool) == Some(true) && p.get("ShareeNode").and_then(Value::as_bool) != Some(true);
        peers.into_iter().flat_map(|p| p.values()).filter(same).flat_map(addresses).take(64).collect()
    };
    Some(Tailnet { own, others })
}
