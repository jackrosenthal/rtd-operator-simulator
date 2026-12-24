#!/bin/bash
# Wait for one of the build slots shared by every worktree, then run a command.
slots=${XDG_RUNTIME_DIR:-/tmp}/rtd-build-slots
mkdir -p "$slots"
while :; do
    for n in 1 2 3 4; do
        exec 9>"$slots/$n"
        flock -n 9 && exec "$@"
    done
    sleep 3
done
