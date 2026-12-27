//! Finding races on the local network.

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};

use anyhow::{Result, ensure};
use mdns_sd::{IfKind, Receiver, ServiceDaemon, ServiceEvent, ServiceInfo};
use rand::RngExt;

use crate::SEATS;
use crate::net::local;
use crate::wire::clean;

const KIND: &str = "_rtd-race._udp.local.";
/// Races which the list can hold.
const MOST: usize = 32;

/// A daemon which speaks only on interfaces of a local network.
fn daemon() -> Result<(ServiceDaemon, Vec<IpAddr>)> {
    let here: Vec<IpAddr> = if_addrs::get_if_addrs()?
        .into_iter()
        .map(|i| i.ip())
        .filter(|&ip| local(ip))
        .collect();
    let daemon = ServiceDaemon::new()?;
    daemon.disable_interface(IfKind::All)?;
    let kinds: Vec<IfKind> = here.iter().map(|&ip| IfKind::Addr(ip)).collect();
    daemon.enable_interface(kinds)?;
    Ok((daemon, here))
}

/// The addresses at which others on the local network reach this machine.
pub fn addresses() -> Vec<IpAddr> {
    let all = if_addrs::get_if_addrs().unwrap_or_default();
    let here = all.into_iter().map(|i| i.ip());
    here.filter(|ip| ip.is_ipv4() && local(*ip) && !ip.is_loopback())
        .collect()
}

/// Tells the local network about a race until dropped.
pub struct Notice {
    daemon: ServiceDaemon,
    here: Vec<IpAddr>,
    /// Random, since the name of the machine is nobody's business.
    label: String,
    name: String,
    version: String,
    map: u64,
    port: u16,
}

impl Notice {
    pub fn new(name: &str, version: &str, map: u64, port: u16) -> Result<Self> {
        let (daemon, here) = daemon()?;
        ensure!(!here.is_empty(), "this machine is on no local network");
        Ok(Self {
            daemon,
            here,
            label: format!("rtd-race-{:08x}", rand::rng().random::<u32>()),
            name: name.to_owned(),
            version: version.to_owned(),
            map,
            port,
        })
    }

    pub fn update(&mut self, players: usize, seats: usize, racing: bool) {
        let facts = [
            ("name", self.name.clone()),
            ("players", players.to_string()),
            ("seats", seats.to_string()),
            ("racing", u8::from(racing).to_string()),
            ("version", self.version.clone()),
            ("map", format!("{:016x}", self.map)),
        ];
        let host = format!("{}.local.", self.label);
        let info = ServiceInfo::new(
            KIND,
            &self.label,
            &host,
            &self.here[..],
            self.port,
            &facts[..],
        );
        if let Err(e) = info.and_then(|i| self.daemon.register(i)) {
            tracing::warn!("cannot tell others about the race: {e}");
        }
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        let full = format!("{}.{KIND}", self.label);
        if let Ok(done) = self.daemon.unregister(&full) {
            let _ = done.recv_timeout(std::time::Duration::from_millis(300));
        }
        let _ = self.daemon.shutdown();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub players: usize,
    pub seats: usize,
    pub racing: bool,
    pub version: String,
    pub map: u64,
    pub address: SocketAddr,
}

/// Looks for races until dropped.
pub struct Finder {
    daemon: ServiceDaemon,
    events: Receiver<ServiceEvent>,
    found: BTreeMap<String, Found>,
}

impl Finder {
    pub fn new() -> Result<Self> {
        let (daemon, _) = daemon()?;
        let events = daemon.browse(KIND)?;
        Ok(Self {
            daemon,
            events,
            found: BTreeMap::new(),
        })
    }

    pub fn races(&mut self) -> impl Iterator<Item = &Found> {
        for event in self.events.try_iter() {
            match event {
                ServiceEvent::ServiceResolved(s) => {
                    let fact = |key| s.get_property_val_str(key).unwrap_or_default();
                    let count = |key| fact(key).parse::<usize>().unwrap_or(0).min(SEATS);
                    let ips = s.addresses.iter().map(|a| a.to_ip_addr());
                    let ips = ips.filter(|&ip| local(ip));
                    // Link-local addresses of IPv6 need the interface too.
                    let ip = ips.min_by_key(|ip| (ip.is_ipv6(), *ip));
                    let Some(ip) = ip.filter(|_| s.port != 0) else {
                        continue;
                    };
                    let race = Found {
                        name: clean(fact("name")),
                        players: count("players"),
                        seats: count("seats"),
                        racing: fact("racing") == "1",
                        version: clean(fact("version")),
                        map: u64::from_str_radix(fact("map"), 16).unwrap_or(0),
                        address: SocketAddr::new(ip, s.port),
                    };
                    if self.found.len() < MOST || self.found.contains_key(&s.fullname) {
                        self.found.insert(s.fullname.clone(), race);
                    }
                }
                ServiceEvent::ServiceRemoved(_, full) => {
                    self.found.remove(&full);
                }
                _ => {}
            }
        }
        self.found.values()
    }
}

impl Drop for Finder {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}
