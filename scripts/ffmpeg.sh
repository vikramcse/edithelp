#!/bin/bash
# Puts FFmpeg in vendor/tools, to be shipped inside the app: scripts/ffmpeg.sh mac|windows
# Both are builds without GPL parts, so the app may be shared. See vendor/tools/LICENCE.txt.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD; out=$root/vendor/tools; work=$root/vendor/work
rm -rf "$out"; mkdir -p "$out" "$work"

take() { # url sha256 file
  [ -f "$3" ] || curl -fL --retry 3 -sS -o "$3" "$1"
  if command -v shasum >/dev/null; then got=$(shasum -a 256 "$3" | cut -d' ' -f1); else got=$(sha256sum "$3" | cut -d' ' -f1); fi
  [ "$got" = "$2" ] || { rm -f "$3"; echo "$3 isn't the file expected: $got" >&2; exit 1; }
}

case ${1:-} in
mac)
  version=9.1
  take "https://ffmpeg.org/releases/ffmpeg-$version.tar.xz" 1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433 "$work/ffmpeg-$version.tar.xz"
  rm -rf "$work/ffmpeg-$version"; tar xf "$work/ffmpeg-$version.tar.xz" -C "$work"; cd "$work/ffmpeg-$version"
  export MACOSX_DEPLOYMENT_TARGET=13.4
  ./configure --prefix="$work/mac" --disable-autodetect --enable-videotoolbox --enable-audiotoolbox --enable-securetransport --enable-zlib --enable-bzlib \
    --disable-doc --disable-ffplay --disable-debug --disable-indevs --disable-outdevs --enable-indev=lavfi > "$work/configure.log"
  make -j"$(( $(sysctl -n hw.ncpu) - 2 ))" > "$work/make.log" 2>&1 || { tail -20 "$work/make.log"; exit 1; }
  cp ffmpeg ffprobe "$out/"; strip "$out/ffmpeg" "$out/ffprobe"
  cp COPYING.LGPLv2.1 "$out/LICENCE.txt"
  ;;
windows)
  build=autobuild-2026-11-30-12-45; name=ffmpeg-n9.1-7-gb19b76de55-win64-lgpl-shared-9.1
  take "https://github.com/BtbN/FFmpeg-Builds/releases/download/$build/$name.zip" 6a8af335105d39a89a4314b03d913e5e2d37a54301ba3c88e9d4a02b04fdced7 "$work/$name.zip"
  rm -rf "$work/$name"; "$(cygpath "$SYSTEMROOT")/System32/tar.exe" -xf "$(cygpath -w "$work/$name.zip")" -C "$(cygpath -w "$work")"
  cp "$work/$name"/bin/{ffmpeg,ffprobe}.exe "$work/$name"/bin/*.dll "$out/"
  cp "$work/$name/LICENSE.txt" "$out/LICENCE.txt"
  ;;
*) echo "Say mac or windows" >&2; exit 2 ;;
esac
{ echo; echo "FFmpeg is free software by the FFmpeg developers, ffmpeg.org. Its source code is at ffmpeg.org/releases."; } >> "$out/LICENCE.txt"
ls -lh "$out" | tail -n +2 | awk '{print $5, $9}'
