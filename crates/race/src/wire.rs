//! Messages between the host and the players.  Everything here comes from other
//! machines, so each message is checked before anybody uses it.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::SEATS;
use crate::body::Roster;
use crate::bus::Controls;
use crate::course;
use crate::race::{MOST_LAPS, Race};

/// Changes with every change to the messages.
const FORMAT: u16 = 1;
/// Every message fits into one packet.
pub const MOST_BYTES: usize = 1200;
/// Characters in a name which a player types.
pub const NAME: usize = 20;
const LIVERY: usize = 32;
const VERSION: usize = 24;
/// Steps of controls which each message repeats, in case others were lost.
pub const REPEATS: usize = 12;

const HELLO: u8 = 1;
const REFUSED: u8 = 2;
const OTHER: u8 = 0;

/// Shortens a name, and drops characters which could upset the display.
pub fn clean(name: &str) -> String {
    let plain = |c: &char| c.is_alphanumeric() || " !#&'()+,-./:?_".contains(*c);
    let mut kept = String::new();
    for word in name.split_whitespace() {
        let word: String = word.chars().filter(plain).collect();
        if !word.is_empty() {
            if !kept.is_empty() {
                kept.push(' ');
            }
            kept.push_str(&word);
        }
    }
    kept.chars()
        .take(NAME)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ride {
    /// Place in the [`Roster`].
    pub bus: u8,
    /// Id, or empty for the usual one.
    pub livery: String,
}

impl Ride {
    fn fits(&self, roster: &Roster) -> bool {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
        roster.get(self.bus).is_some()
            && self.livery.len() <= LIVERY
            && self.livery.chars().all(plain)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// Of the game.
    pub version: String,
    /// Fingerprint of the map and the courses.
    pub map: u64,
    pub name: String,
    pub ride: Ride,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sky {
    #[default]
    Clear,
    Rain,
    Snow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hour {
    #[default]
    Day,
    Evening,
    Night,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Place in [`course::IDS`].
    pub course: u8,
    pub laps: u8,
    pub pickups: bool,
    /// Whether computer drivers take the empty places.
    pub fill: bool,
    pub hour: Hour,
    pub sky: Sky,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            course: 0,
            laps: 3,
            pickups: true,
            fill: true,
            hour: Hour::default(),
            sky: Sky::default(),
        }
    }
}

impl Settings {
    pub fn fits(&self) -> bool {
        usize::from(self.course) < course::IDS.len() && (1..=MOST_LAPS).contains(&self.laps)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub name: String,
    pub ride: Ride,
    pub ready: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lobby {
    /// Name of the race.
    pub name: String,
    pub settings: Settings,
    /// By seat.  The host has the first one.
    pub players: Vec<Option<Player>>,
    /// Whether the others still race.
    pub racing: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub ride: Ride,
    /// Empty for a computer driver.
    pub seat: Option<u8>,
}

/// Everything which a player's machine needs to get a race ready.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Load {
    pub settings: Settings,
    pub seed: u64,
    /// By place on the grid.
    pub grid: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Input {
    /// Step for which the first of the controls is meant.  The rest belong to
    /// the steps before.
    pub step: u32,
    pub controls: Vec<Controls>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToHost {
    Ride(Ride),
    Ready(bool),
    Loaded,
    Input(Input),
    /// From the host's seat only, as all below.
    Settings(Settings),
    Start,
    /// Stops the clock, or lets the clock go on, while nobody else can join.
    Hold(bool),
    /// Returns to the lobby.
    Again,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Version,
    Map,
    Full,
    /// The message made no sense.
    Garbled,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Steps by which the newest input is ahead of the race.
    pub slack: i16,
    pub race: Race,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToSeat {
    Welcome { seat: u8 },
    Lobby(Lobby),
    Load(Load),
    Snapshot(Snapshot),
}

/// The first message of a player.  This and a refusal keep their format in
/// every version, so that two versions can tell each other apart.
pub fn hello(hello: &Hello) -> Vec<u8> {
    let mut bytes = vec![HELLO];
    bytes.extend(FORMAT.to_le_bytes());
    bytes.push(hello.version.len() as u8);
    bytes.extend(hello.version.as_bytes());
    bytes.extend(encode(hello));
    bytes
}

/// What the host makes of a first message.
pub fn read_hello(
    bytes: &[u8],
    version: &str,
    map: u64,
    roster: &Roster,
) -> Result<Hello, Refusal> {
    let [HELLO, a, b, length, rest @ ..] = bytes else {
        return Err(Refusal::Garbled);
    };
    let theirs = rest.get(..usize::from(*length)).ok_or(Refusal::Garbled)?;
    if u16::from_le_bytes([*a, *b]) != FORMAT || theirs != version.as_bytes() {
        return Err(Refusal::Version);
    }
    let rest = &rest[theirs.len()..];
    let mut hello: Hello = decode(rest).ok_or(Refusal::Garbled)?;
    if hello.map != map {
        return Err(Refusal::Map);
    }
    if !hello.ride.fits(roster) {
        return Err(Refusal::Garbled);
    }
    hello.name = clean(&hello.name);
    Ok(hello)
}

pub fn refusal(reason: Refusal, version: &str) -> Vec<u8> {
    let code = match reason {
        Refusal::Version => 0,
        Refusal::Map => 1,
        Refusal::Full => 2,
        Refusal::Garbled => 3,
    };
    let mut bytes = vec![REFUSED, code];
    bytes.extend(version.as_bytes());
    bytes
}

/// The reason, and the version of the host's game.
pub fn read_refusal(bytes: &[u8]) -> Option<(Refusal, String)> {
    let [REFUSED, code, version @ ..] = bytes else {
        return None;
    };
    let reason = match code {
        0 => Refusal::Version,
        1 => Refusal::Map,
        2 => Refusal::Full,
        _ => Refusal::Garbled,
    };
    let plain = |b: &&u8| b.is_ascii_alphanumeric() || b".-+".contains(b);
    let version = version.iter().filter(plain).take(VERSION);
    Some((reason, version.map(|&b| char::from(b)).collect()))
}

pub fn encode<T: Serialize>(message: &T) -> Vec<u8> {
    postcard::to_extend(message, vec![OTHER]).unwrap_or_else(|e| {
        tracing::error!("cannot encode a message: {e}");
        Vec::new()
    })
}

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    let [OTHER, rest @ ..] = bytes else {
        return None;
    };
    if bytes.len() > MOST_BYTES {
        return None;
    }
    let (message, left) = postcard::take_from_bytes(rest).ok()?;
    left.is_empty().then_some(message)
}

/// Reads a message from a player, if everything in there makes sense.
pub fn from_player(bytes: &[u8], roster: &Roster) -> Option<ToHost> {
    let message = decode(bytes)?;
    let fits = match &message {
        ToHost::Ride(ride) => ride.fits(roster),
        ToHost::Input(input) => (1..=REPEATS).contains(&input.controls.len()),
        ToHost::Settings(settings) => settings.fits(),
        ToHost::Ready(_) | ToHost::Loaded | ToHost::Start | ToHost::Hold(_) | ToHost::Again => true,
    };
    fits.then_some(message)
}

/// Reads a message from the host.  A snapshot still has to fit the race.
pub fn from_host(bytes: &[u8], roster: &Roster) -> Option<ToSeat> {
    let mut message = decode(bytes)?;
    let fits = match &mut message {
        ToSeat::Welcome { seat } => usize::from(*seat) < SEATS,
        ToSeat::Lobby(lobby) => {
            lobby.name = clean(&lobby.name);
            lobby.players.len() == SEATS
                && lobby.settings.fits()
                && lobby.players.iter_mut().flatten().all(|p| {
                    p.name = clean(&p.name);
                    p.ride.fits(roster)
                })
        }
        ToSeat::Load(load) => {
            let entries = load.grid.len();
            (1..=SEATS).contains(&entries)
                && load.settings.fits()
                && load.grid.iter_mut().all(|e| {
                    e.name = clean(&e.name);
                    e.ride.fits(roster) && e.seat.is_none_or(|s| usize::from(s) < SEATS)
                })
        }
        ToSeat::Snapshot(_) => true,
    };
    fits.then_some(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::Bus;
    use crate::race::{Cone, Pickup, Racer};

    fn sample() -> Hello {
        Hello {
            version: "0.5.0".into(),
            map: 7,
            name: "  Late\u{202e} \tBus\n".into(),
            ride: Ride {
                bus: 0,
                livery: "rtd".into(),
            },
        }
    }

    #[test]
    fn the_host_refuses_those_who_do_not_match() {
        let roster = Roster::load().unwrap();
        let read = |h: &Hello| read_hello(&hello(h), "0.5.0", 7, &roster);
        assert_eq!(read(&sample()).unwrap().name, "Late Bus");
        let old = Hello {
            version: "0.4.9".into(),
            ..sample()
        };
        assert_eq!(read(&old), Err(Refusal::Version));
        let elsewhere = Hello { map: 8, ..sample() };
        assert_eq!(read(&elsewhere), Err(Refusal::Map));
        let mut odd = sample();
        odd.ride.livery = "../../etc".into();
        assert_eq!(read(&odd), Err(Refusal::Garbled));
        assert_eq!(
            read_refusal(&refusal(Refusal::Version, "0.5.0")),
            Some((Refusal::Version, "0.5.0".into()))
        );
    }

    #[test]
    fn a_message_cut_short_or_with_more_behind_is_dropped() {
        let roster = Roster::load().unwrap();
        let input = ToHost::Input(Input {
            step: 900,
            controls: vec![Controls::new(1.0, -1.0, 3); REPEATS],
        });
        let bytes = encode(&input);
        assert_eq!(from_player(&bytes, &roster), Some(input));
        for n in 0..bytes.len() {
            assert_eq!(from_player(&bytes[..n], &roster), None);
        }
        let more = [&bytes[..], &[0]].concat();
        assert_eq!(from_player(&more, &roster), None);
    }

    #[test]
    fn the_largest_messages_fit_into_a_packet() {
        let bus = Bus {
            slide: -1,
            ..Bus::default()
        };
        let racer = Racer {
            bus,
            laps: vec![100.0; usize::from(MOST_LAPS)],
            pickup: Some(Pickup::Transfer),
            ..Racer::default()
        };
        let cone = Cone {
            position: glam::Vec2::ONE,
            since: 60 * 60 * 30,
        };
        let race = Race {
            step: 60 * 60 * 30,
            racers: vec![racer; SEATS],
            cones: vec![cone; crate::race::MOST_CONES],
            taken: vec![60 * 60 * 30; 15],
            ended: Some(60 * 60 * 30),
        };
        let snapshot = ToSeat::Snapshot(Snapshot { slack: -300, race });
        assert!(encode(&snapshot).len() <= MOST_BYTES);
        let entry = Entry {
            name: "\u{10400}".repeat(NAME),
            ride: Ride {
                bus: 9,
                livery: "a".repeat(LIVERY),
            },
            seat: Some(7),
        };
        let load = ToSeat::Load(Load {
            settings: Settings::default(),
            seed: u64::MAX,
            grid: vec![entry; SEATS],
        });
        assert!(encode(&load).len() <= MOST_BYTES);
    }
}
