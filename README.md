<img src="assets/icon.svg" width="64" height="64" alt="">

# RTD Bus Driver Simulator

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
in `$RTD_SIM_DATA`, or `~/.local/share/rtd-sim` by default.  After an update of
the game, `cargo run --release -p rtd-data -- build` rebuilds the packs without
downloading.

The first run downloads about 10 GB, of which 6 GB are models of people that the
command deletes after packing them.  `cargo run --release -p rtd-data -- people`
packs only the people.

## Playing

```sh
cargo run --release
```

"Learn to drive" explains a first trip step by step.  "Choose work" offers
every block of any day in the schedule.

### Default controls

Every control can change under Settings, including those of gamepads and
steering wheels.

| Control | Key |
| --- | --- |
| Steer | A, D |
| Accelerator, or more power | W |
| Brake, or less power | S: hold to stop smoothly, tap twice to stop hard |
| Coast (trains) | X |
| Reverse, Neutral, Drive | 1, 2, 3 |
| Parking brake | Space |
| Emergency brake | Backspace |
| Front door, or all doors of a train | F |
| Rear door | G |
| Kneeler, ramp | K, J |
| Tire chains | 4 |
| Turn signals, hazard lights | Q, E, Z |
| Horn, bell | H, N |
| Wipers, headlights | P, L |
| Mirrors: left, right, interior | Comma, period, slash |
| Look around | Hold the right mouse button |
| Steer with the mouse | M |
| Cameras | C, or F1 to F5 |
| Riders, terminal, duties | R, Tab, O |
| Leave the seat, or sit down | U |
| Skip a layover or a duty | Enter |
| Let time pass quickly while parked | 5 |
| Let the computer drive | F10 |
| Pause | Escape |

After the doors close, a bus stays interlocked until you press the brake.

On foot, the driving keys walk, and F does what the prompt says, e.g., opens a
luggage bay.

### Files

Settings, the shift in progress, and screenshots are in `~/.config/rtd-sim`,
or in `$RTD_SIM_CONFIG`.  The career record is with the packs.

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
