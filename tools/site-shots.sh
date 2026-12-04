#!/usr/bin/env bash
# Renders the website's screenshots (site/shots/*.webp) from the native app's demo states.
#
#   bash tools/site-shots.sh
#
# Every shot uses the same agent (agy) and the phone target, so the colours match each other
# and the site's Antigravity palette. Rendered headlessly by android-egui's screenshot example
# (412x915 points at scale 2), then converted to WebP with ImageMagick (`magick`).
set -eu
cd "$(dirname "$0")/.."
ROOT=$PWD
OUT=$ROOT/site/shots
TMP=$ROOT/android-egui/shots/site
mkdir -p "$OUT" "$TMP"

# name=demo hash (without agent/target/time, added below)
SHOTS=(
  chat=populated
  approve=permission
  sessions='populated&open=drawer'
  files=files
  editor=visual
  shell=shell
)

(cd android-egui && cargo build --example screenshot) || exit 1
BIN=$ROOT/android-egui/target/debug/examples/screenshot
[ -f "$BIN.exe" ] && BIN=$BIN.exe

for shot in "${SHOTS[@]}"; do
  name=${shot%%=*}
  hash=${shot#*=}
  echo "== $name ($hash)"
  "$BIN" --out "$TMP/$name.png" --size 412x915 --scale 2 --hash "state=$hash&agent=agy&target=phone&time=3"
  magick "$TMP/$name.png" -quality 82 -define webp:method=6 "$OUT/$name.webp"
done
ls -la "$OUT"
