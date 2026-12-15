//! The listener the other servers and devices with a key reach: the tailnet's addresses, and the
//! local network's when it is switched on. Never every address.
//!
//! It is there while it is wanted (Core::wants_listener) and follows the addresses as they change. A
//! connection has a place before its handshake begins and little time to finish it; what it may ask
//! is decided at each request, by the key it proved.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use inbox_mesh::PublicKey;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;

use super::{Core, closed, tls};
use crate::connections::{self, Places};
use crate::guard::Via;
use crate::http::Served;

/// How long a handshake may take.
const HANDSHAKE: Duration = Duration::from_secs(10);
/// How often the computer's addresses are looked at while it listens, or wants to.
const LOOK: Duration = Duration::from_secs(10);
/// How long to wait after a connection could not be taken.
const PAUSE: Duration = Duration::from_millis(100);

/// What a connection proved, beside every request on it.
#[derive(Clone, Copy, Debug)]
pub struct Proved {
    /// The key of the certificate it gave, when it gave one.
    pub key: Option<PublicKey>,
    pub from: IpAddr,
}

/// Listens while it is wanted, where it may, until the service closes; and cuts off whoever is no
/// longer one of them as soon as that is so, whatever else goes on.
pub async fn run(served: Arc<Served>, core: Arc<Core>, places: Arc<Places>, closing: watch::Receiver<bool>) {
    let mut changed = core.changed.subscribe();
    let cut = async {
        while changed.changed().await.is_ok() {
            places.end_fallen(Via::Mesh);
        }
    };
    tokio::select! {
        () = listen(served, core.clone(), places.clone(), closing) => {}
        () = cut => {}
    }
}

async fn listen(served: Arc<Served>, core: Arc<Core>, places: Arc<Places>, mut closing: watch::Receiver<bool>) {
    let app = super::routes::listener(served);
    let mut open: BTreeMap<Ipv4Addr, Open> = BTreeMap::new();
    let mut changed = core.changed.subscribe();
    loop {
        let wanted = core.wants_listener();
        let addresses = match (wanted, core.reach()) {
            (true, Some(reach)) => core.place.addresses(reach).await,
            _ => vec![],
        };
        // Its key may be another by now (joined again): the old one listens no more.
        let key = core.with(|own| own.identity.public());
        open.retain(|ip, o| addresses.contains(ip) && Some(o.key) == key && !o.task.is_finished());
        for ip in addresses {
            if open.contains_key(&ip) {
                continue;
            }
            let Some(Ok(config)) = core.with(|own| tls::listener(&own.tls)) else { continue };
            let Some(key) = key else { continue };
            if let Some(listener) = bind(&core, ip).await
                && let Ok(at) = listener.local_addr()
            {
                let task = tokio::spawn(accept(listener, TlsAcceptor::from(Arc::new(config)), core.clone(), app.clone(), places.clone(), closing.clone()));
                open.insert(ip, Open { at, key, task: Ends(task) });
            }
        }
        core.set_bound(open.values().map(|o| o.at).collect());
        tokio::select! {
            () = closed(&mut closing) => break,
            () = core.nudge.notified() => {}
            _ = changed.changed() => {}
            () = tokio::time::sleep(LOOK), if wanted => {}
        }
    }
    core.set_bound(vec![]);
}

/// One address's listener.
struct Open {
    at: SocketAddr,
    key: PublicKey,
    task: Ends,
}

/// A task that ends when it is dropped, and what it runs with it.
struct Ends(tokio::task::JoinHandle<()>);

impl Ends {
    fn is_finished(&self) -> bool {
        self.0.is_finished()
    }
}

impl Drop for Ends {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The first port that is free there. An address alone: never 0.0.0.0.
async fn bind(core: &Core, ip: Ipv4Addr) -> Option<TcpListener> {
    if ip.is_unspecified() {
        return None;
    }
    for port in core.place.ports() {
        if let Ok(listener) = TcpListener::bind(SocketAddr::from((ip, port))).await {
            return Some(listener);
        }
    }
    None
}

async fn accept(listener: TcpListener, tls: TlsAcceptor, core: Arc<Core>, app: Router, places: Arc<Places>, mut closing: watch::Receiver<bool>) {
    let mut open = JoinSet::new();
    loop {
        tokio::select! {
            () = closed(&mut closing) => break,
            taken = listener.accept() => match taken {
                Ok((stream, from)) => {
                    let here = stream.local_addr().map(|a| a.ip());
                    if !here.is_ok_and(|here| core.place.may_come(here, from.ip())) {
                        continue;
                    }
                    if let Some(place) = places.admit_from(Via::Mesh, from.ip()) {
                        open.spawn(connection(stream, from.ip(), tls.clone(), place, app.clone(), closing.clone()));
                    }
                }
                Err(_) => {
                    places.give_up_one(Via::Mesh);
                    tokio::time::sleep(PAUSE).await;
                }
            },
            Some(_ended) = open.join_next(), if !open.is_empty() => {}
        }
    }
    drop(listener);
    while open.join_next().await.is_some() {}
}

async fn connection(stream: TcpStream, from: IpAddr, tls: TlsAcceptor, place: Arc<connections::Place>, app: Router, closing: watch::Receiver<bool>) {
    let _slower = stream.set_nodelay(true);
    let shaken = tokio::select! {
        shaken = tokio::time::timeout(HANDSHAKE, tls.accept(stream)) => shaken,
        () = place.ended() => return,
    };
    let Ok(Ok(stream)) = shaken else { return };
    let key = tls::proved(stream.get_ref().1.peer_certificates());
    let proved = Proved { key, from };
    connections::connection(stream, place, app, closing, move |request| {
        request.extensions_mut().insert(proved);
    })
    .await;
}
