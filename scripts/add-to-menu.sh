#!/bin/sh
# Adds the game to the desktop's list of applications.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
apps=${XDG_DATA_HOME:-$HOME/.local/share}/applications
mkdir -p "$apps"
cat > "$apps/rtd-sim.desktop" <<END
[Desktop Entry]
Type=Application
Name=RTD Operator Simulator
Comment=Operate the buses and trains of Denver
Exec="$here/rtd-sim"
Icon=$here/icon.svg
Categories=Game;Simulation;
StartupWMClass=rtd-sim
END
echo "Added $apps/rtd-sim.desktop"
