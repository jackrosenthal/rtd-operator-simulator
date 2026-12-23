<img src="assets/icon.svg" width="64" height="64" alt="">

# RTD Bus Driver Simulator

Drive the buses and trains of Denver's Regional Transportation District on
the routes, schedules, and streets RTD operates.  Written in Rust with wgpu.

This is an unofficial fan project, unaffiliated with RTD, INIT, or Masabi.

## Getting started

```sh
cargo run --release -p rtd-data -- all   # download sources and build the world
cargo run --release
```

The world data lands in `$RTD_SIM_DATA`, or `~/.local/share/rtd-sim` by
default.
