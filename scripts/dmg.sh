#!/bin/bash
# Makes the Mac download from the finished app, with the Applications folder beside it to drag it into:
# scripts/dmg.sh edithelp-macos-aarch64.app.zip edithelp-macos-aarch64.dmg
set -euo pipefail
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
ditto -x -k "$1" "$t"
ln -s /Applications "$t/Applications"
hdiutil create -quiet -ov -volname Edithelp -srcfolder "$t" -format UDZO "$2"
