<img src="assets/icon.svg" width="64" height="64" alt="">

# RTD Operator Simulator

Drive the buses and trains of Denver's Regional Transportation District on
the routes, schedules, and streets RTD operates.  Written in Rust with wgpu.

This is an unofficial fan project, unaffiliated with RTD, INIT, or Masabi.

## Prerequisites

- [Rust](https://rustup.rs), stable
- A graphics card with Vulkan, Metal, or Direct3D 12
- On Linux, the development files of ALSA and udev, e.g., `libasound2-dev` and
  `libudev-dev` on Debian
- About 4 GB of disk space for the downloaded sources and the built world

## Building the world

```sh
cargo run --release -p rtd-data -- all
```

The command downloads public sources, and compiles the packs.  The packs land
in `~/.local/share/rtd-sim`, unless `--data` names another folder.  After an
update of the game, `cargo run --release -p rtd-data -- build` rebuilds the packs
without downloading.

The first run downloads about 10 GB, of which 6 GB are models of people that the
command deletes after packing them.  `cargo run --release -p rtd-data -- people`
packs only the people.

## Playing

```sh
cargo run --release
```

[docs/PLAYING.md](docs/PLAYING.md) lists the controls, and covers graphics
settings, the benchmark, and problem reports.

### Files

[docs/PLAYING.md](docs/PLAYING.md#updating) lists the folders.  `--config`
replaces the settings folder, and `--data` the folder with the packs.

## Releasing

Push a tag, e.g., `v0.2.1`.  `.forgejo/workflows/release.yml` builds downloads
for Linux, Windows, and macOS, each with the newest `data-N.*` release inside,
where N is `FORMAT_VERSION` in `crates/core/src/pack.rs`.  The release appears
when all three are attached.  To try a build without a release, start the
workflow by hand.

## Running without a window

```sh
# A picture of route 15 at 5:30 pm, from the curb
cargo run --release -- --screenshot out.png --route 15 --time 17:30 --camera curb

# A picture of a menu
cargo run --release -- --screenshot out.png --screen work

# Drive a trip without pictures, and report the driving and the findings
cargo run --release -- --autopilot --route 15 --time 8:00

# Take pictures along the way
cargo run --release -- --strip pictures --route 15 --time 9:00
```

`--help` lists the remaining options, e.g., the date, the weather, the seed, and
`--at`, which skips ahead to a distance along the trip.  [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains the crates.
