#!/bin/bash
# Publishes the version in Cargo.toml to everybody who has the app: scripts/release.sh "What is new"
#
# Before: raise `version` in Cargo.toml, commit, push, run `gh workflow run build`, and wait for it to finish.
# Needs `rune` and `rune-update-sign` on PATH, and the signing key in ~/.edithelp-release.
set -euo pipefail
cd "$(dirname "$0")/.."
stop() { echo "$1" >&2; exit 1; }
notes=${1:-}; [ -n "$notes" ] || stop "Say what is new, in quotes."
key=${EDITHELP_SIGNING_KEY:-$HOME/.edithelp-release/signing-key}; [ -f "$key" ] || stop "The signing key isn't at $key."
repo=$(sed -n 's/^pub const OWNER: &str = "\(.*\)";/\1/p' src/update.rs)/$(sed -n 's/^pub const REPO: &str = "\(.*\)";/\1/p' src/update.rs)
v=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
[ -z "$(git status --porcelain)" ] || stop "Commit your changes first, so both computers get the same version."
gh repo view "$repo" --json visibility -q .visibility | grep -qx PUBLIC || stop "$repo must exist and be public, or the app can't read it."
gh release view "v$v" --repo "$repo" >/dev/null 2>&1 && stop "Version $v is already out. Raise it in Cargo.toml."
run=$(gh run list --commit "$(git rev-parse HEAD)" --workflow build --status success --limit 1 --json databaseId -q '.[0].databaseId')
[ -n "$run" ] || stop "GitHub has no finished build of this commit for Windows. Start one with: gh workflow run build --ref $(git branch --show-current)   See how it went with: gh run list"

out=dist/$v; rm -rf "$out"; mkdir -p "$out"
gh run download "$run" -n windows -D "$out/windows"
# The receipt names files the Windows way; here they are simply beside it.
python3 - "$out/windows/edithelp.bundle.json" <<'P'
import json, sys
f = sys.argv[1]; d = json.load(open(f))
for x in d["artifacts"]: x["path"] = x["path"].replace("\\", "/").rsplit("/", 1)[-1]
json.dump(d, open(f, "w"), indent=2)
P
[ -x vendor/tools/ffmpeg ] || scripts/ffmpeg.sh mac
export RUNE_BUNDLE_SIGN_IDENTITY=${RUNE_BUNDLE_SIGN_IDENTITY:-$(security find-identity -v -p codesigning | awk '/Apple Development/ {print $2; exit}')}
rune bundle --format app-zip -o "$out/mac"
scripts/dmg.sh "$out/mac"/*.app.zip "$out/mac/edithelp-macos-aarch64.dmg"

IFS=. read -r a b c <<< "$v"; web=https://github.com/$repo/releases/download/v$v
rune-update-sign manifest --app edithelp --artifact edithelp --channel stable --version "$v" --sequence $(( a * 1000000 + b * 1000 + c )) --notes "$notes" --key-file "$key" \
  --from-bundle "$out/mac/edithelp.bundle.json@$web" --from-bundle "$out/windows/edithelp.bundle.json@$web" -o "$out/latest.json"
files=("$out/latest.json"); for f in "$out"/mac/*.{zip,dmg} "$out"/windows/*.{zip,exe}; do [ -f "$f" ] && files+=("$f"); done
printf '%s\n' "${files[@]}"
# Hidden until every file is there, so nobody gets half a release.
gh release create "v$v" "${files[@]}" --repo "$repo" --title "Edithelp $v" --notes "$notes" --target "$(git rev-parse HEAD)" --draft
gh release edit "v$v" --repo "$repo" --draft=false --latest
echo "Version $v is out: https://github.com/$repo/releases/latest"
