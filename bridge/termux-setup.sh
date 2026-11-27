#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail

echo "=== agy-pocket Termux Setup ==="

# 1. Install runtime dependencies only if missing
if ! command -v node >/dev/null 2>&1 || ! command -v python3 >/dev/null 2>&1 || ! command -v curl >/dev/null 2>&1; then
  pkg update -y || true
  pkg install -y nodejs python git curl
fi

# ripgrep: Claude Code's Glob/Grep tools need a system `rg` on Android (its bundled one is
# not built for Android; the bridge sets USE_BUILTIN_RIPGREP=0 on Termux)
if ! command -v rg >/dev/null 2>&1; then
  pkg install -y ripgrep || echo "Warning: could not install ripgrep; Claude's Glob/Grep tools won't work"
fi

# 2. Enable allow-external-apps so the agy-pocket Android APK can auto-start the bridge
mkdir -p "$HOME/.termux"
PROPS="$HOME/.termux/termux.properties"
touch "$PROPS"
if grep -q '^allow-external-apps' "$PROPS"; then
  sed -i 's/^allow-external-apps.*/allow-external-apps = true/' "$PROPS"
else
  echo 'allow-external-apps = true' >> "$PROPS"
fi
termux-reload-settings || true

# 3. Install bridge files to ~/.agy-pocket/bridge
DEST="$HOME/.agy-pocket/bridge"
mkdir -p "$DEST"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
for f in package.json server.mjs pty-helper.py install-agy.sh install-claude.sh install-codex.sh termux-setup.sh bridge-version.txt; do
  if [ -f "$SCRIPT_DIR/$f" ] && [ "$SCRIPT_DIR/$f" != "$DEST/$f" ]; then
    cp "$SCRIPT_DIR/$f" "$DEST/$f"
  fi
done
chmod +x "$DEST/install-agy.sh" "$DEST/install-claude.sh" "$DEST/install-codex.sh" "$DEST/termux-setup.sh"
# Reinstall dependencies whenever package.json changed (new optional deps arrive with updates)
PKG_SUM="$(md5sum "$DEST/package.json" 2>/dev/null | cut -d' ' -f1)"
if [ ! -d "$DEST/node_modules/ws" ] || [ "$PKG_SUM" != "$(cat "$DEST/.package.sum" 2>/dev/null)" ]; then
  (cd "$DEST" && npm install --omit=dev)
  echo "$PKG_SUM" > "$DEST/.package.sum"
fi

# 4. Create the launcher script called by Android RUN_COMMAND intent & Termux:Boot
# Supports: --restart, --lan (listen on 0.0.0.0 for Phone<->Phone or PC<->Phone), --token <tok>, --port <p>
LAUNCHER="$HOME/.agy-pocket/start-bridge.sh"
cat > "$LAUNCHER" <<'EOF'
#!/data/data/com.termux/files/usr/bin/bash
export PATH="$PREFIX/bin:$HOME/.local/bin:$PATH"
export DISABLE_AUTOUPDATER=1
PIDFILE="$HOME/.agy-pocket/bridge.pid"
LOGFILE="$HOME/.agy-pocket/bridge.log"
TOKENFILE="$HOME/.agy-pocket/lan.token"

RESTART=0
LAN=0
KEEP_ALIVE=0
PORT=8787
TOKEN=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --restart) RESTART=1 ;;
    --lan) LAN=1; RESTART=1 ;;
    --keep-alive) KEEP_ALIVE=1 ;;
    --port) shift; PORT="${1:-8787}" ;;
    --token) shift; TOKEN="${1:-}" ;;
  esac
  shift || true
done

# Keep Termux's command service active while its detached bridge is running.
# Follow its PID file across bridge restarts and allow a short gap during setup.
keep_termux_service() {
  [ "$KEEP_ALIVE" -eq 1 ] || return 0
  exec 9>"$HOME/.agy-pocket/bridge-service.lock"
  flock -n 9 || return 0
  local misses=0
  while [ "$misses" -lt 4 ]; do
    if [ -s "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
      misses=0
    else
      misses=$((misses + 1))
    fi
    sleep 5
  done
}

if [ "$RESTART" -eq 1 ]; then
  if [ -f "$PIDFILE" ]; then
    kill "$(cat "$PIDFILE")" 2>/dev/null || true
  fi
  pkill -f "node server.mjs" 2>/dev/null || true
  sleep 1
elif [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
  keep_termux_service
  exit 0
fi

cd "$HOME/.agy-pocket/bridge"
if [ "$LAN" -eq 1 ]; then
  if [ -z "$TOKEN" ]; then
    if [ -f "$TOKENFILE" ]; then
      TOKEN="$(cat "$TOKENFILE")"
    else
      TOKEN="$(node -e "console.log(require('crypto').randomBytes(12).toString('hex'))")"
      echo "$TOKEN" > "$TOKENFILE"
      chmod 600 "$TOKENFILE"
    fi
  fi
  echo "Starting Orbit Termux bridge on LAN (0.0.0.0:$PORT)"
  echo "Token: $TOKEN"
  nohup node server.mjs --lan --port "$PORT" --token "$TOKEN" > "$LOGFILE" 2>&1 &
else
  nohup node server.mjs --host 127.0.0.1 --port "$PORT" > "$LOGFILE" 2>&1 &
fi
echo $! > "$PIDFILE"
keep_termux_service
EOF
chmod +x "$LAUNCHER"

# 5. Optional Termux:Boot auto-start
mkdir -p "$HOME/.termux/boot"
ln -sf "$LAUNCHER" "$HOME/.termux/boot/agy-pocket-bridge.sh"

# 6. Keep an existing Termux Claude Code install from auto-updating into a build that can't run here
if command -v claude >/dev/null 2>&1; then
  bash "$DEST/install-claude.sh" --harden || true
fi

# 7. Check if `agy` is installed
if ! command -v agy >/dev/null 2>&1; then
  echo ""
  echo "NOTE: 'agy' was not found on PATH yet."
  echo "To install the VA39-patched Antigravity CLI for Termux, run:"
  echo "  curl -fsSL https://raw.githubusercontent.com/wallentx/antigravity-cli-termux/dev/install.sh | bash"
  echo "Then authenticate with: agy acp --login"
else
  echo "Found agy at: $(command -v agy)"
fi

echo ""
echo "Starting bridge..."
"$LAUNCHER" --restart
for _ in {1..10}; do
  if curl -fs --max-time 1 http://127.0.0.1:8787/health; then
    echo ""
    echo "Setup complete!"
    exit 0
  fi
  sleep 1
done
echo "The bridge did not become ready. Recent output from $HOME/.agy-pocket/bridge.log:" >&2
tail -n 20 "$HOME/.agy-pocket/bridge.log" >&2
exit 1
