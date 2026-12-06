#!/bin/sh
# Records asciiverse/starvigil.cast, the catalog preview (100x30), with
# hub's castrec (../hub from the repo). Run from the repo after
# cargo build --release. The demo pilot flies a mission (a fixed galaxy,
# --seed), 12 frames a second to keep the file small; q ends it cleanly.
set -eu
cd "$(dirname "$0")/.."
hub=${HUB:-../hub}
seed=${SEED:-21}
secs=${SECS:-48}
home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
CAST_COLS=100 CAST_ROWS=30 HOME="$home" XDG_STATE_HOME="$home/state" PATH="$PWD/target/release:$PATH" \
  python3 "$hub/tools/castrec.py" asciiverse/starvigil.cast . "w$secs;kq" -- starvigil --demo --mute --seed "$seed" --fps 12
