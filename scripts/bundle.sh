#!/bin/sh
# Packs the game and the data into a folder which runs on other Linux computers.
# Needs uv, for the compiler which links against an older C library.
set -eu

out=${1:?usage: scripts/bundle.sh FOLDER}
data=${RTD_SIM_DATA:-${XDG_DATA_HOME:-$HOME/.local/share}/rtd-sim}
target=x86_64-unknown-linux-gnu
cd "$(dirname "$0")/.."
commit=$(git describe --always --dirty)
game=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
format=$(sed -n 's/.*FORMAT_VERSION: u32 = \(.*\);/\1/p' crates/core/src/pack.rs)

# Debian 12 and Ubuntu 22.04 have at least this version of the C library.  The
# libraries on the build computer may need a newer one.  Crash reports show the
# paths of sources, without the builder's name.
RTD_SIM_VERSION="$game ($commit)" \
    RUSTFLAGS="--remap-path-prefix=$HOME=~ -C link-arg=-Wl,--allow-shlib-undefined" \
    uvx cargo-zigbuild zigbuild --release -p rtd-game --target "$target.2.35"

mkdir -p "$out/data/assets"
strip --strip-debug -o "$out/rtd-sim" "target/$target/release/rtd-sim"
cat > "$out/VERSION" <<END
game $game
commit $commit
pack format $format
END
cp docs/PLAYING.md "$out/README.md"
cp assets/icon.svg scripts/add-to-menu.sh "$out/"
cat assets/CREDITS.md assets/people/CREDITS.md > "$out/CREDITS.md"
# The time stamps keep the prepared textures valid.
rsync -a --delete "$data/pack" "$out/data/"
rsync -a --delete "$data/assets/textures" "$data/assets/sounds" "$out/data/assets/"
du -sh "$out"
