//! Hosts a race and joins over the loopback address.

use std::net::{Ipv4Addr, SocketAddr};
use std::thread::sleep;
use std::time::{Duration, Instant};

use rtd_race::body::Roster;
use rtd_race::bus::Controls;
use rtd_race::client::{Client, End, join};
use rtd_race::host::{Plan, host};
use rtd_race::net::{Lost, Rough};
use rtd_race::wire::{Hello, Refusal, Ride, Settings};

fn hello(name: &str, version: &str) -> Hello {
    let livery = String::new();
    Hello {
        version: version.into(),
        map: 1,
        name: name.into(),
        ride: Ride { bus: 2, livery },
    }
}

fn open(seats: usize) -> (Client, SocketAddr) {
    let roster = Roster::load().unwrap();
    let plan = Plan {
        name: "Test".into(),
        me: hello("Host", "1"),
        settings: Settings::default(),
        open: Some(0),
        seats,
        rough: Rough::default(),
        roster: roster.clone(),
    };
    let (line, port) = host(plan).unwrap();
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port.unwrap()));
    (Client::new(line, roster), at)
}

fn guest(at: SocketAddr, name: &str, version: &str) -> Client {
    let roster = Roster::load().unwrap();
    let line = join(at, &hello(name, version), Rough::default(), roster.clone());
    Client::new(line.unwrap(), roster)
}

/// Runs everybody until `done`.
fn until(all: &mut [&mut Client], done: impl Fn(&[&mut Client]) -> bool) {
    let start = Instant::now();
    while !done(all) {
        assert!(start.elapsed() < Duration::from_secs(10), "took too long");
        for c in all.iter_mut() {
            c.update(0.01, Controls::new(0.0, 1.0, 0));
        }
        sleep(Duration::from_millis(10));
    }
}

fn players(c: &Client) -> usize {
    let lobby = c.lobby.iter();
    lobby.flat_map(|l| l.players.iter().flatten()).count()
}

#[test]
fn a_guest_races_and_the_computer_takes_over() {
    let (mut host, at) = open(8);
    let mut guest = guest(at, "Guest", "1");
    until(&mut [&mut host, &mut guest], |c| players(c[0]) == 2);
    host.start();
    until(&mut [&mut host, &mut guest], |c| {
        c.iter().all(|c| c.run.is_some())
    });
    host.loaded();
    guest.loaded();
    let place = guest.run.as_ref().unwrap().me.unwrap();
    until(&mut [&mut host, &mut guest], |c| {
        c.iter()
            .all(|c| c.run.as_ref().is_some_and(|r| r.now.time() > 0.5))
    });
    let robot = |c: &Client| c.run.as_ref().unwrap().now.racers[place].robot;
    assert!(!robot(&host));
    drop(guest);
    until(&mut [&mut host], |c| robot(c[0]));
}

#[test]
fn a_guest_hears_why_there_is_no_place() {
    let (mut host, at) = open(2);
    let mut old = guest(at, "Old", "0");
    until(&mut [&mut host, &mut old], |c| c[1].end.is_some());
    assert_eq!(old.end, Some(End::Refused(Refusal::Version, "1".into())));
    drop(old);
    sleep(Duration::from_millis(100));

    let mut first = guest(at, "First", "1");
    until(&mut [&mut host, &mut first], |c| players(c[0]) == 2);
    let mut second = guest(at, "Second", "1");
    until(&mut [&mut host, &mut second], |c| c[1].end.is_some());
    assert_eq!(second.end, Some(End::Lost(Lost::Full)));
    drop(host);
    until(&mut [&mut first], |c| c[0].end.is_some());
    assert_eq!(first.end, Some(End::Lost(Lost::Closed)));
}
