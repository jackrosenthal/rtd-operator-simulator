//! Packets on the local network, and only there.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use octets::Octets;
use rand::RngExt;
use renet::{ChannelConfig, ConnectionConfig, RenetClient, RenetServer, SendType};
use renetcode::{
    ClientAuthentication, DisconnectReason, NETCODE_MAX_PACKET_BYTES, NetcodeClient, NetcodeServer,
    ServerAuthentication, ServerConfig, ServerResult,
};
use socket2::{Domain, Protocol, Socket, Type};

use crate::wire::MOST_BYTES;

/// Port of a host, unless the port is taken.
pub const PORT: u16 = 39_752;
/// Marks the packets of this game.
const GAME: u64 = 0x5254_4452_4143_4531;
/// Bytes behind each packet of the library, which show that the packet is whole.
const SEAL: usize = 16;
/// Seconds without a packet after which a player is gone.
const SILENCE: Duration = Duration::from_secs(12);
/// Most time to count between two looks at the network.  While this machine
/// stands still, e.g., as a course loads, the others may well have spoken.
const PAUSE: Duration = Duration::from_millis(500);
/// Packets per second from one machine, and how many may come at once.
const PACE: f32 = 2400.0;
const BURST: f32 = 1200.0;
/// Machines of which the limit keeps track.
const MACHINES: usize = 256;

/// Messages which arrive for sure, and in order.
pub const SURE: u8 = 0;
/// Messages of which only the newest matters.
pub const FAST: u8 = 1;

/// Whether an address belongs to a local network.
pub fn local(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.is_private() || ip.is_link_local() || ip.is_loopback(),
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_unicast_link_local() || ip.is_loopback(),
    }
}

/// Reads an address which a player typed, with or without a port.
pub fn parse(text: &str) -> Result<SocketAddr> {
    let text = text.trim();
    let bare = text.trim_start_matches('[').trim_end_matches(']');
    let to = match bare.parse::<IpAddr>() {
        Ok(ip) => SocketAddr::new(ip, PORT),
        Err(_) => text
            .parse::<SocketAddr>()
            .ok()
            .context("Type an address such as 192.168.1.20")?,
    };
    ensure!(
        local(to.ip()) && to.port() != 0,
        "That address is outside of the local network"
    );
    Ok(to)
}

/// A poor network, for tests.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rough {
    /// Milliseconds each way.
    pub delay: f32,
    pub jitter: f32,
    /// Percent.
    pub loss: f32,
}

struct Late {
    due: Instant,
    to: SocketAddr,
    bytes: Vec<u8>,
}

impl PartialEq for Late {
    fn eq(&self, other: &Self) -> bool {
        self.due == other.due
    }
}

impl Eq for Late {}

impl PartialOrd for Late {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Late {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.due.cmp(&other.due)
    }
}

/// Sockets which only talk to the local network.
struct Pipe {
    sockets: Vec<UdpSocket>,
    rough: Rough,
    late: BinaryHeap<Reverse<Late>>,
    /// Packets which each machine may still send.
    budgets: HashMap<IpAddr, (f32, Instant)>,
}

fn socket(domain: Domain, port: u16) -> Result<UdpSocket> {
    let socket = Socket::new(domain, Type::DGRAM, Some(Protocol::UDP))?;
    let any: IpAddr = if domain == Domain::IPV6 {
        socket.set_only_v6(true)?;
        Ipv6Addr::UNSPECIFIED.into()
    } else {
        Ipv4Addr::UNSPECIFIED.into()
    };
    socket.set_nonblocking(true)?;
    socket.bind(&SocketAddr::new(any, port).into())?;
    Ok(socket.into())
}

impl Pipe {
    fn new(sockets: Vec<UdpSocket>, rough: Rough) -> Self {
        Self {
            sockets,
            rough,
            late: BinaryHeap::new(),
            budgets: HashMap::new(),
        }
    }

    fn send(&mut self, to: SocketAddr, bytes: &[u8]) {
        let r = self.rough;
        if r.delay <= 0.0 && r.jitter <= 0.0 && r.loss <= 0.0 {
            Self::put(&self.sockets, to, bytes);
            return;
        }
        let mut rng = rand::rng();
        if rng.random_range(0.0..100.0) < r.loss {
            return;
        }
        let wait = r.delay + rng.random_range(-1.0..=1.0) * r.jitter;
        self.late.push(Reverse(Late {
            due: Instant::now() + Duration::from_secs_f32(wait.max(0.0) / 1000.0),
            to,
            bytes: bytes.to_vec(),
        }));
    }

    fn put(sockets: &[UdpSocket], to: SocketAddr, bytes: &[u8]) {
        if !local(to.ip()) {
            return;
        }
        let suits = |s: &&UdpSocket| s.local_addr().is_ok_and(|a| a.is_ipv4() == to.is_ipv4());
        if let Some(socket) = sockets.iter().find(suits)
            && let Err(e) = socket.send_to(bytes, to)
        {
            tracing::debug!("cannot send a packet: {e}");
        }
    }

    /// Sends the packets which had to wait.
    fn flush(&mut self) {
        let now = Instant::now();
        while self.late.peek().is_some_and(|l| l.0.due <= now) {
            if let Some(Reverse(l)) = self.late.pop() {
                Self::put(&self.sockets, l.to, &l.bytes);
            }
        }
    }

    /// The next packet from the local network.
    fn receive(&mut self, buffer: &mut [u8; 2048]) -> Option<(SocketAddr, usize)> {
        for i in 0..self.sockets.len() {
            // Errors here tell of packets which did not arrive elsewhere.
            for _ in 0..512 {
                match self.sockets[i].recv_from(buffer) {
                    Ok((n, from)) => {
                        let fits = n <= NETCODE_MAX_PACKET_BYTES && whole(&buffer[..n]);
                        if local(from.ip()) && fits && self.allows(from.ip()) {
                            return Some((from, n));
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => {}
                }
            }
        }
        None
    }

    fn allows(&mut self, from: IpAddr) -> bool {
        let now = Instant::now();
        if !self.budgets.contains_key(&from) && self.budgets.len() >= MACHINES {
            self.budgets
                .retain(|_, (_, at)| now - *at < Duration::from_secs(2));
            if self.budgets.len() >= MACHINES {
                return false;
            }
        }
        let (left, at) = self.budgets.entry(from).or_insert((BURST, now));
        *left = (*left + (now - *at).as_secs_f32() * PACE).min(BURST);
        *at = now;
        let allowed = *left >= 1.0;
        if allowed {
            *left -= 1.0;
        }
        allowed
    }
}

/// Whether the connection library can read a packet.  Some packets which fail
/// here would end the program there.
fn whole(packet: &[u8]) -> bool {
    let Some(&first) = packet.first() else {
        return false;
    };
    let (kind, count) = (first & 15, usize::from(first >> 4));
    let long = packet.len() >= 1 + count + SEAL;
    // A count of 8 would mean more packets than anybody can send.
    long && packet.len() >= 2 + SEAL && kind <= 6 && count < 8
}

/// Checks the packets of one connection before the message library reads them.
#[derive(Default)]
struct Guard {
    /// Messages on the sure channel which the game has read.
    read: u64,
}

impl Guard {
    /// Messages in pieces are not in use, and a wrong piece would end the
    /// program.
    fn allows(&self, packet: &[u8]) -> bool {
        const SURE_KIND: u8 = 0;
        const FAST_KIND: u8 = 1;
        const RECEIPTS: u8 = 4;
        match packet.first() {
            Some(&SURE_KIND) => self.sensible(packet).unwrap_or(false),
            Some(&(FAST_KIND | RECEIPTS)) => true,
            _ => false,
        }
    }

    /// Keeps the messages which wait for an earlier one few.
    fn sensible(&self, packet: &[u8]) -> Result<bool, octets::BufferTooShortError> {
        let mut b = Octets::with_slice(packet);
        b.get_u8()?;
        b.get_varint()?;
        b.get_u8()?;
        for _ in 0..b.get_u16()? {
            let id = b.get_varint()?;
            let length = b.get_bytes_with_varint_length()?.len();
            if id > self.read + 64 || length == 0 {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn channels() -> ConnectionConfig {
    let both = vec![
        ChannelConfig {
            channel_id: SURE,
            max_memory_usage_bytes: 128 * 1024,
            send_type: SendType::ReliableOrdered {
                resend_time: Duration::from_millis(80),
            },
        },
        ChannelConfig {
            channel_id: FAST,
            max_memory_usage_bytes: 64 * 1024,
            send_type: SendType::Unreliable,
        },
    ];
    ConnectionConfig {
        available_bytes_per_tick: 32 * 1024,
        server_channels_config: both.clone(),
        client_channels_config: both,
    }
}

/// The host's end of the connections.
pub struct Server {
    pipe: Pipe,
    codes: NetcodeServer,
    messages: RenetServer,
    guards: HashMap<u64, Guard>,
    last: Instant,
    pub port: u16,
}

pub enum Event {
    Joined(u64),
    Left(u64),
    Message(u64, Vec<u8>),
}

impl Server {
    /// Opens `port`, or any other port when somebody else has that one.
    pub fn open(port: u16, most: usize, rough: Rough) -> Result<Self> {
        let v4 = socket(Domain::IPV4, port).or_else(|_| socket(Domain::IPV4, 0))?;
        let port = v4.local_addr()?.port();
        let mut sockets = vec![v4];
        match socket(Domain::IPV6, port) {
            Ok(v6) => sockets.push(v6),
            Err(e) => tracing::info!("no races over IPv6: {e:#}"),
        }
        let codes = NetcodeServer::new(ServerConfig {
            current_time: Duration::ZERO,
            max_clients: most,
            protocol_id: GAME,
            public_addresses: vec![SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), port)],
            authentication: ServerAuthentication::Unsecure,
        });
        Ok(Self {
            pipe: Pipe::new(sockets, rough),
            codes,
            messages: RenetServer::new(channels()),
            guards: HashMap::new(),
            last: Instant::now(),
            port,
        })
    }

    /// Reads everything which arrived.
    pub fn poll(&mut self) -> Vec<Event> {
        let passed = self.last.elapsed().min(PAUSE);
        self.last = Instant::now();
        self.codes.update(passed);
        self.messages.update(passed);
        let mut events = Vec::new();
        let mut buffer = [0; 2048];
        while let Some((from, n)) = self.pipe.receive(&mut buffer) {
            let mut left = None;
            match self.codes.process_packet(from, &mut buffer[..n]) {
                ServerResult::None => {}
                ServerResult::PacketToSend { addr, payload } => self.pipe.send(addr, payload),
                ServerResult::Payload { client_id, payload } => {
                    let guard = self.guards.entry(client_id).or_default();
                    if !guard.allows(payload)
                        || self
                            .messages
                            .process_packet_from(payload, client_id)
                            .is_err()
                    {
                        left = Some(client_id);
                    }
                    self.read(client_id, &mut events);
                }
                ServerResult::ClientConnected {
                    client_id,
                    addr,
                    payload,
                    ..
                } => {
                    self.pipe.send(addr, payload);
                    self.guards.insert(client_id, Guard::default());
                    self.messages.add_connection(client_id);
                    events.push(Event::Joined(client_id));
                }
                ServerResult::ClientDisconnected { client_id, .. } => {
                    self.forget(client_id, &mut events);
                }
            }
            if let Some(id) = left {
                self.cut(id);
                self.forget(id, &mut events);
            }
        }
        for id in self.codes.clients_id() {
            let silent = self.codes.time_since_last_received_packet(id);
            let gone = silent.is_none_or(|t| t > SILENCE);
            if gone || !self.messages.is_connected(id) {
                self.cut(id);
                self.forget(id, &mut events);
            }
        }
        events
    }

    fn read(&mut self, id: u64, events: &mut Vec<Event>) {
        for channel in [SURE, FAST] {
            while let Some(m) = self.messages.receive_message(id, channel) {
                if channel == SURE
                    && let Some(guard) = self.guards.get_mut(&id)
                {
                    guard.read += 1;
                }
                events.push(Event::Message(id, m.to_vec()));
            }
        }
    }

    fn forget(&mut self, id: u64, events: &mut Vec<Event>) {
        if self.guards.remove(&id).is_some() {
            self.messages.remove_connection(id);
            events.push(Event::Left(id));
        }
    }

    pub fn send(&mut self, id: u64, channel: u8, bytes: Vec<u8>) {
        if bytes.len() > MOST_BYTES {
            tracing::error!("a message of {} bytes is too long", bytes.len());
        } else if self.messages.is_connected(id) {
            self.messages.send_message(id, channel, bytes);
        }
    }

    /// Ends a connection.
    pub fn cut(&mut self, id: u64) {
        if let ServerResult::ClientDisconnected {
            addr,
            payload: Some(payload),
            ..
        } = self.codes.disconnect(id)
        {
            for _ in 0..3 {
                self.pipe.send(addr, payload);
            }
        }
    }

    /// Hands everything to the sockets.
    pub fn flush(&mut self) {
        for id in self.codes.clients_id() {
            for packet in self.messages.get_packets_to_send(id).unwrap_or_default() {
                if let Ok((to, bytes)) = self.codes.generate_payload_packet(id, &packet) {
                    self.pipe.send(to, bytes);
                }
            }
            match self.codes.update_client(id) {
                ServerResult::PacketToSend { addr, payload }
                | ServerResult::ClientDisconnected {
                    addr,
                    payload: Some(payload),
                    ..
                } => self.pipe.send(addr, payload),
                _ => {}
            }
        }
        self.pipe.flush();
    }

    pub fn close(&mut self) {
        self.flush();
        for id in self.codes.clients_id() {
            self.cut(id);
        }
        while !self.pipe.late.is_empty() {
            std::thread::sleep(Duration::from_millis(5));
            self.pipe.flush();
        }
    }
}

/// How a connection ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// Nobody answered.
    NoAnswer,
    Full,
    /// The host stopped, or closed the connection.
    Closed,
    /// The host fell silent.
    Silent,
}

/// A player's end of the connection.
pub struct Link {
    pipe: Pipe,
    to: SocketAddr,
    codes: NetcodeClient,
    messages: RenetClient,
    guard: Guard,
    last: Instant,
}

impl Link {
    pub fn open(to: SocketAddr, rough: Rough) -> Result<Self> {
        ensure!(local(to.ip()), "the host is outside of the local network");
        let domain = Domain::for_address(to);
        // The host compares this time with its clock, which starts at zero.
        let now = Duration::from_secs(u64::from(u32::MAX));
        let codes = NetcodeClient::new(
            now,
            ClientAuthentication::Unsecure {
                protocol_id: GAME,
                client_id: rand::rng().random(),
                server_addr: to,
                user_data: None,
            },
        )?;
        Ok(Self {
            pipe: Pipe::new(vec![socket(domain, 0)?], rough),
            to,
            codes,
            messages: RenetClient::new(channels()),
            guard: Guard::default(),
            last: Instant::now(),
        })
    }

    pub fn connected(&self) -> bool {
        self.codes.is_connected()
    }

    /// Reads everything which arrived, and sends what waits.
    pub fn poll(&mut self, inbox: &mut Vec<Vec<u8>>) -> Result<(), Lost> {
        let passed = self.last.elapsed().min(PAUSE);
        self.last = Instant::now();
        self.messages.update(passed);
        let mut buffer = [0; 2048];
        while let Some((from, n)) = self.pipe.receive(&mut buffer) {
            if from.port() != self.to.port() || from.ip() != self.to.ip() {
                continue;
            }
            if let Some(payload) = self.codes.process_packet(&mut buffer[..n]) {
                if !self.guard.allows(payload) {
                    return Err(Lost::Closed);
                }
                self.messages.process_packet(payload);
                for channel in [SURE, FAST] {
                    while let Some(m) = self.messages.receive_message(channel) {
                        self.guard.read += u64::from(channel == SURE);
                        inbox.push(m.to_vec());
                    }
                }
            }
        }
        if let Some((bytes, to)) = self.codes.update(passed) {
            self.pipe.send(to, bytes);
        }
        if let Some(reason) = self.codes.disconnect_reason() {
            return Err(match reason {
                DisconnectReason::ConnectionDenied => Lost::Full,
                DisconnectReason::ConnectionTimedOut => Lost::Silent,
                DisconnectReason::DisconnectedByServer | DisconnectReason::DisconnectedByClient => {
                    Lost::Closed
                }
                _ => Lost::NoAnswer,
            });
        }
        let silent = self.codes.time_since_last_received_packet() > SILENCE;
        if self.codes.is_connected() {
            if silent {
                return Err(Lost::Silent);
            }
            self.messages.set_connected();
            for packet in self.messages.get_packets_to_send() {
                if let Ok((to, bytes)) = self.codes.generate_payload_packet(&packet) {
                    self.pipe.send(to, bytes);
                }
            }
        } else if silent {
            return Err(Lost::NoAnswer);
        }
        if self.messages.is_disconnected() {
            return Err(Lost::Closed);
        }
        self.pipe.flush();
        Ok(())
    }

    pub fn send(&mut self, channel: u8, bytes: Vec<u8>) {
        if bytes.len() <= MOST_BYTES {
            self.messages.send_message(channel, bytes);
        }
    }

    pub fn close(&mut self) {
        if let Ok((to, bytes)) = self.codes.disconnect() {
            for _ in 0..3 {
                Pipe::put(&self.pipe.sockets, to, bytes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand_pcg::Pcg32;

    use super::*;

    #[test]
    fn only_local_addresses_pass() {
        for near in [
            "192.168.1.20",
            "10.0.0.4",
            "172.20.0.1",
            "169.254.3.4",
            "127.0.0.1",
            "::1",
            "fe80::1",
            "fd12::1",
            "::ffff:192.168.1.20",
        ] {
            assert!(local(near.parse().unwrap()), "{near}");
        }
        for far in ["8.8.8.8", "172.32.0.1", "2001:4860::8888", "::ffff:8.8.8.8"] {
            assert!(!local(far.parse().unwrap()), "{far}");
        }
        assert_eq!(parse(" 10.0.0.4 ").unwrap().port(), PORT);
        assert_eq!(parse("[fe80::1]:99").unwrap().port(), 99);
        assert_eq!(parse("[fe80::1]").unwrap().port(), PORT);
        assert!(parse("8.8.8.8").is_err());
        assert!(parse("example.com").is_err());
    }

    #[test]
    fn a_machine_which_sends_too_much_is_heard_again() {
        let mut pipe = Pipe::new(Vec::new(), Rough::default());
        let from: IpAddr = "192.168.1.20".parse().unwrap();
        let burst = (0..100_000).filter(|_| pipe.allows(from)).count();
        assert!(burst < 50_000);
        std::thread::sleep(Duration::from_millis(20));
        assert!(pipe.allows(from));
    }

    /// Packets which pass the checks must not end the program, whatever they
    /// hold.
    #[test]
    fn junk_does_no_harm() {
        let mut rng = Pcg32::seed_from_u64(3);
        let mut codes = NetcodeServer::new(ServerConfig {
            current_time: Duration::ZERO,
            max_clients: 7,
            protocol_id: GAME,
            public_addresses: Vec::new(),
            authentication: ServerAuthentication::Unsecure,
        });
        let from = "127.0.0.1:5000".parse().unwrap();
        let mut allowed = 0;
        for round in 0..200_000_u64 {
            let mut packet = vec![0_u8; rng.random_range(0..80)];
            rng.fill(&mut packet[..]);
            if whole(&packet) {
                codes.process_packet(from, &mut packet.clone());
            }
            if let Some(kind) = packet.first_mut() {
                *kind %= 5;
            }
            if let Some(b) = packet.get_mut(3) {
                *b = 0;
            }
            if Guard::default().allows(&packet) {
                allowed += 1;
                let mut messages = RenetClient::new(channels());
                messages.set_connected();
                messages.update(Duration::from_millis(round));
                messages.process_packet(&packet);
                messages.receive_message(SURE);
                messages.receive_message(FAST);
                messages.get_packets_to_send();
            }
        }
        assert!(allowed > 1000);
    }
}
