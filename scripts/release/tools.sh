#!/bin/sh
# Installs what build.sh needs into the container of the release workflow:
# rust:1.100.1-trixie.
set -eu
export DEBIAN_FRONTEND=noninteractive

cd "$(mktemp -d)"
fetch() { # URL SHA256
    curl -fsSL --retry 5 -o "$(basename "$1")" "$1"
    echo "$2  $(basename "$1")" | sha256sum -c -
}
github=https://github.com

apt-get update -qq
apt-get install -qq --no-install-recommends \
    g++-mingw-w64-x86-64-posix jq libasound2-dev libdbus-1-dev libudev-dev python3 zip zstd > /dev/null
rustup target add --toolchain "$(rustc -V | cut -d' ' -f2)" \
    x86_64-pc-windows-gnu x86_64-apple-darwin aarch64-apple-darwin

fetch https://ziglang.org/download/0.17.1/zig-x86_64-linux-0.17.1.tar.xz \
    3581863e3cbcfd0fce0efc682ce7e9e93da96668a977791d356a26d2a7e9b17a
fetch $github/rust-cross/cargo-zigbuild/releases/download/v0.25.1/cargo-zigbuild-x86_64-unknown-linux-musl.tar.xz \
    20a4b392889ff06823585df5df214db0ba10d083763efe2aa52f097f3fbb6715
fetch $github/indygreg/apple-platform-rs/releases/download/apple-codesign%2F0.29.0/apple-codesign-0.29.0-x86_64-unknown-linux-musl.tar.gz \
    dbe85cedd8ee4217b64e9a0e4c2aef92ab8bcaaa41f20bde99781ff02e600002
for f in *.tar.*; do tar xf "$f"; done
mv zig-x86_64-linux-0.17.1 /opt/zig
ln -s /opt/zig/zig /usr/local/bin/zig
mv cargo-zigbuild-*/cargo-zigbuild apple-codesign-*/rcodesign /usr/local/bin/
