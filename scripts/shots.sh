#!/bin/bash
# Pictures of screens, side by side: scripts/shots.sh <folder> home editing ...
cd "$(dirname "$0")/.." || exit 1
out=$1; shift; mkdir -p "$out"
cargo build 2>&1 | grep -E '^(error|warning)|-->' ; [ "${PIPESTATUS[0]}" = 0 ] || exit 1
for s in "$@"; do ( perl -e 'alarm 45; exec @ARGV' ./target/debug/edithelp --snap "$out/$s.png" --scene "$s" --settle > "$out/$s.log" 2>&1 || echo "$s failed: $(tail -1 "$out/$s.log")" ) & done; wait
