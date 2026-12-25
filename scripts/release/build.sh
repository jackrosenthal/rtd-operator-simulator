#!/bin/sh
# Builds a download from the program and the data.
# Runs in rust:1.100.1-trixie after tools.sh.
set -eu

usage="usage: build.sh linux|windows|macos VERSION COMMIT DATA.tar.zst FOLDER"
system=${1:?$usage} version=${2:?$usage} commit=${3:?$usage}
data=$(realpath "${4:?$usage}")
mkdir -p "${5:?$usage}"
out=$(realpath "$5")
cd "$(dirname "$0")/../.."
here=scripts/release
target=${CARGO_TARGET_DIR:-target}
name=rtd-operator-simulator-$version-$system
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

export RTD_SIM_VERSION="$version ($commit)"
# Crash reports keep the names of functions without debug information.
export CARGO_PROFILE_RELEASE_DEBUG=false
flags="--remap-path-prefix=$PWD=/src --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"

case $system in
linux)
    # Debian 12 and Ubuntu 22.04 have at least this version of the C library.
    # The libraries of the container may need a newer one.
    RUSTFLAGS="$flags -C link-arg=-Wl,--allow-shlib-undefined" \
        cargo zigbuild --locked --release -p rtd-game --target x86_64-unknown-linux-gnu.2.35
    file=$out/$name-x86_64
    $here/package.py "$target/x86_64-unknown-linux-gnu/release/rtd-sim" "$data" "$file"
    ;;
windows)
    # Windows has no C++ library of MinGW, so the program carries one.
    export CXXSTDLIB_STATIC_x86_64_pc_windows_gnu=1
    libraries=$(dirname "$(x86_64-w64-mingw32-g++ -print-file-name=libstdc++.a)")
    RUSTFLAGS="$flags -L native=$libraries -C link-arg=-static" \
        cargo build --locked --release -p rtd-game --target x86_64-pc-windows-gnu
    if x86_64-w64-mingw32-objdump -p "$target/x86_64-pc-windows-gnu/release/rtd-sim.exe" |
        grep -iE "DLL Name: lib"; then
        echo "the program needs libraries which Windows does not have" >&2
        exit 1
    fi
    file=$out/$name-x86_64.exe
    $here/package.py "$target/x86_64-pc-windows-gnu/release/rtd-sim.exe" "$data" "$file"
    ;;
macos)
    $here/macos/sdk.py "$work/sdk"
    for arch in aarch64 x86_64; do
        SDKROOT=$work/sdk MACOSX_DEPLOYMENT_TARGET=11.0 \
            RUSTFLAGS="$flags -C link-arg=-undefined -C link-arg=dynamic_lookup" \
            cargo zigbuild --locked --release -p rtd-game --target $arch-apple-darwin
    done
    app="$work/RTD Operator Simulator.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    rcodesign macho-universal-create --output "$app/Contents/MacOS/rtd-sim" \
        "$target"/*-apple-darwin/release/rtd-sim
    chmod 755 "$app/Contents/MacOS/rtd-sim"
    sed "s/@VERSION@/$version/" $here/macos/Info.plist > "$app/Contents/Info.plist"
    cp $here/macos/icon.icns "$app/Contents/Resources/"
    $here/package.py - "$data" "$app/Contents/Resources/data.zip"
    # Without a certificate, the signature is ad hoc.  Apple Silicon runs no
    # program without a signature.
    rcodesign sign "$app"
    file=$out/$name.zip
    rm -f "$file"
    (cd "$work" && zip -q -r -n .zip "$file" ./*.app)
    ;;
*)
    echo "$usage" >&2
    exit 1
    ;;
esac

size=$(stat -c %s "$file")
echo "$file: $((size / 1000000)) MB"
