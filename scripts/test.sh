#!/bin/bash
# Every test: the groups that don't affect each other side by side, then playback on its own,
# because it measures real time.
cd "$(dirname "$0")/.." || exit 1
logs=$(mktemp -d); bad=0
cargo test --no-run 2>&1 | grep -E '^(warning|error)|-->|Finished' ; [ "${PIPESTATUS[0]}" = 0 ] || exit 1
names=(--lib); for f in tests/*.rs; do n=$(basename "$f" .rs); [ "$n" = live ] || names+=("$n"); done
pids=(); for n in "${names[@]}"; do
  if [ "$n" = --lib ]; then cargo test --lib > "$logs/lib" 2>&1 & else cargo test --test "$n" > "$logs/$n" 2>&1 & fi
  pids+=($!)
done
for p in "${pids[@]}"; do wait "$p" || bad=1; done
cargo test --test live > "$logs/live" 2>&1 || bad=1
for f in "$logs"/*; do echo "$(basename "$f"): $(grep 'test result' "$f" || echo 'DID NOT RUN')"; grep -E 'FAILED|panicked' -A4 "$f"; done
exit $bad
