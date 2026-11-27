#!/usr/bin/env bash
# Web <-> native parity screenshots, one spec string drives both (same demo hash).
#
#   bash tools/parity-shots.sh                       # default list (every demo state, drawer,
#                                                    #  settings tabs, each theme on populated)
#   bash tools/parity-shots.sh 'empty&agent=claude' 'populated&open=drawer'
#   bash tools/parity-shots.sh 'populated@WEBJS%CLICK|CLICK'
#
# Spec = HASH[@WEBJS][%NATIVECLICKS]
#   HASH          the demo hash without "state=" ("populated&open=drawer"; a full "state=..." is fine)
#   @WEBJS        JS run in the web page after load (e.g. open a menu without a hash)
#   %CLICKS       native --click labels, separated by '|' (the same menu, by its label)
# Native-only hash keys are ignored by the web: settings-tab=accounts|bridges|look|diagnostics, time=<s>.
# Output: android-egui/shots/parity/web/<name>.png and android-egui/shots/parity/native/<name>.png
# (412x915, scale 1). Env: ONLY=web|native, FRAMES (native frames per step), TIME (native fixed
# animation clock in seconds, default 3), WEB_URL (default http://localhost:5199/).
set -u
cd "$(dirname "$0")/.."
ROOT=$PWD
export PATH="/c/Users/Chlebqowy/AppData/Roaming/fnm/aliases/default:$PATH"
WEB_URL=${WEB_URL:-http://localhost:5199/}
export WEB_URL
OUT=$ROOT/android-egui/shots/parity
mkdir -p "$OUT/web" "$OUT/native"
TIME=${TIME:-3}
ONLY=${ONLY:-both}

# JS that clicks the settings tab with this label (web).
web_settings_tab() {
  echo "[...document.querySelectorAll('.settings-tab')].find(b=>b.textContent.trim().toLowerCase()==='$1')?.click()"
}

if [ $# -gt 0 ]; then
  SPECS=("$@")
else
  SPECS=(
    populated empty loading error permission question launching tui shell editor-home visual limit warn
    'populated&agent=claude' 'populated&agent=codex' 'populated&agent=local'
    'empty&agent=claude' 'empty&unavailable=agy'
    'populated&open=drawer' 'populated&open=settings'
    "populated&open=settings&settings-tab=bridges@$(web_settings_tab bridges)"
    "populated&open=settings&settings-tab=look@$(web_settings_tab look)"
    'populated&theme=black-hole' 'populated&theme=light' 'populated&theme=light-color'
    'populated&theme=slate' 'populated&theme=custom'
    'populated&effects=fast' 'populated&font=system' 'populated&target=pc'
  )
fi

# Web dev server
if [ "$ONLY" != native ] && ! curl -s -o /dev/null --max-time 3 "$WEB_URL"; then
  echo "starting vite on :5199"
  (cd web && nohup npx vite --port 5199 > "$OUT/vite.log" 2>&1 &)
  for _ in $(seq 1 40); do curl -s -o /dev/null --max-time 2 "$WEB_URL" && break; sleep 1; done
fi

# Native: build once, then run the binary directly (one wgpu start per shot)
BIN=""
if [ "$ONLY" != web ]; then
  (cd android-egui && cargo build --example screenshot) || exit 1
  BIN=$ROOT/android-egui/target/debug/examples/screenshot
  [ -f "$BIN.exe" ] && BIN=$BIN.exe
fi

for spec in "${SPECS[@]}"; do
  clicks=""; webjs=""
  case $spec in *%*) clicks=${spec#*%}; spec=${spec%%%*};; esac
  case $spec in *@*) webjs=${spec#*@}; spec=${spec%%@*};; esac
  hash=$spec
  case $hash in state=*) ;; *) hash="state=$hash";; esac
  name=$(echo "${hash#state=}" | sed 's/&/_/g; s/=/-/g; s/,/+/g')
  echo "== $name  ($hash)"
  if [ "$ONLY" != native ]; then
    webspec="$name=$hash"
    [ -n "$webjs" ] && webspec="$webspec@$webjs"
    node tools/webshot.mjs "$OUT/web" "$webspec" || echo "  web shot failed: $name"
  fi
  if [ "$ONLY" != web ]; then
    args=(--out "$OUT/native/$name.png" --size 412x915 --scale 1 --hash "$hash&time=$TIME")
    [ -n "${FRAMES:-}" ] && args+=(--frames "$FRAMES")
    IFS='|' read -ra cl <<< "$clicks"
    for c in "${cl[@]}"; do [ -n "$c" ] && args+=(--click "$c"); done
    (cd android-egui && "$BIN" "${args[@]}") || echo "  native shot failed: $name"
  fi
done
echo "done: $OUT"
