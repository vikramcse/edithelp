#!/bin/bash
# Installs an old version, offers it a new one from this computer, and checks it replaces itself.
# Works on macOS and on Windows (Git Bash). Needs `rune` and `rune-update-sign` on PATH.
# Projects are safe: the test app gets its own empty data folder.
set -uo pipefail
cd "$(dirname "$0")/.."
t=$(mktemp -d); port=8931; mkdir -p "$t"/{old,new,feed,home}
case "$(uname)" in Darwin) win=; bin=target/debug/edithelp ;; *) win=1; bin=target/debug/edithelp.exe; t=$(cygpath -m "$t") ;; esac
pack() { # version folder formats
  echo "building $1 ($(date +%T))"
  EDITHELP_VERSION=$1 cargo build --bin edithelp 2>&1 | tail -4 || exit 1
  rune bundle --debug --version "$1" --bin-path "$bin" --format "$3" -o "$2" | sed 's/^/  /' || exit 1
}
pack 0.0.1 "$t/old" $([ $win ] && echo win-setup || echo app)
pack 0.0.2 "$t/new" $([ $win ] && echo win-zip || echo app-zip)
rune-update-sign keygen --out "$t/key" > "$t/key.txt"
export EDITHELP_KEY=$(sed -n 's/^public_key_hex: //p' "$t/key.txt") EDITHELP_FEED=http://127.0.0.1:$port/latest.json
cp "$t"/new/*.zip "$t/feed/"
rune-update-sign manifest --app edithelp --artifact edithelp --channel stable --version 0.0.2 --sequence 1 --from-bundle "$t/new/edithelp.bundle.json@http://127.0.0.1:$port" --key-file "$t/key" -o "$t/feed/latest.json" || exit 1
py=$(command -v python3 || command -v python)
(cd "$t/feed" && exec "$py" -m http.server $port --bind 127.0.0.1) > "$t/http.txt" 2>&1 & web=$!
if [ $win ]; then
  setup=$(ls "$t"/old/*etup*.exe); echo "installing with $(basename "$setup")"
  timeout 180 "$setup" --quiet --no-launch || { echo "the installer failed: $?"; exit 1; }
  app=$(cygpath -m "$LOCALAPPDATA")/Programs/Edithelp; exe=$app/edithelp.exe
  ls "$app"; export APPDATA=$t/home; data=$t/home/Edithelp
else
  cp -R "$t/old/Edithelp.app" "$t/"; app=$t/Edithelp.app; exe=$app/Contents/MacOS/edithelp
  export HOME=$t/home; data="$t/home/Library/Application Support/Edithelp"
fi
echo "before: $("$exe" --version)"
"$exe" > "$t/app.txt" 2>&1 & old=$!
for i in $(seq 1 60); do sleep 1; now=$("$exe" --version 2>/dev/null); [ "$now" = "edithelp 0.0.2 (stable)" ] && ! kill -0 $old 2>/dev/null && break; done
echo "after ${i}s: $now"
sleep 3
if [ $win ]; then again=$(tasklist //FI "IMAGENAME eq edithelp.exe" | grep -c edithelp); else again=$(pgrep -f "$exe" | wc -l | tr -d ' '); fi
echo "copies running again: $again"; echo "--- what was fetched"; grep -o '"GET[^"]*" [0-9]*' "$t/http.txt"; echo "--- diary"; tail -30 "$data/updates/diary.txt" 2>/dev/null; tail -12 "$data/updates/apply.log" 2>/dev/null; tail -5 "$t/app.txt"
kill $old $web 2>/dev/null
if [ $win ]; then taskkill //F //IM edithelp.exe > /dev/null 2>&1; "$exe" --uninstall --quiet; sleep 2; [ -e "$exe" ] && echo "uninstall left the app behind" || echo "uninstalled cleanly"; else pkill -f "$exe"; fi
[ "$now" = "edithelp 0.0.2 (stable)" ] && [ "$again" -ge 1 ] && echo "UPDATE WORKS" || { echo "UPDATE FAILED"; exit 1; }
