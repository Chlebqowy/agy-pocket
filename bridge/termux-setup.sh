#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail

echo "=== agy-pocket Termux Setup ==="

# 1. Install runtime dependencies only if missing
if ! command -v node >/dev/null 2>&1 || ! command -v python3 >/dev/null 2>&1 || ! command -v curl >/dev/null 2>&1; then
  pkg update -y || true
  pkg install -y nodejs python git curl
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
cp "$SCRIPT_DIR/package.json" "$SCRIPT_DIR/server.mjs" "$SCRIPT_DIR/pty-helper.py" "$SCRIPT_DIR/install-agy.sh" "$SCRIPT_DIR/install-claude.sh" "$SCRIPT_DIR/termux-setup.sh" "$DEST/"
chmod +x "$DEST/install-agy.sh" "$DEST/install-claude.sh" "$DEST/termux-setup.sh"
(cd "$DEST" && npm install --omit=dev)

# 4. Create the launcher script called by Android RUN_COMMAND intent & Termux:Boot
LAUNCHER="$HOME/.agy-pocket/start-bridge.sh"
cat > "$LAUNCHER" <<'EOF'
#!/data/data/com.termux/files/usr/bin/bash
export PATH="$PREFIX/bin:$HOME/.local/bin:$PATH"
PIDFILE="$HOME/.agy-pocket/bridge.pid"
LOGFILE="$HOME/.agy-pocket/bridge.log"

if [ "${1:-}" = "--restart" ]; then
  if [ -f "$PIDFILE" ]; then
    kill "$(cat "$PIDFILE")" 2>/dev/null || true
  fi
  pkill -f "node server.mjs" 2>/dev/null || true
  sleep 1
elif [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
  exit 0
fi

cd "$HOME/.agy-pocket/bridge"
nohup node server.mjs --host 127.0.0.1 --port 8787 > "$LOGFILE" 2>&1 &
echo $! > "$PIDFILE"
EOF
chmod +x "$LAUNCHER"

# 5. Optional Termux:Boot auto-start
mkdir -p "$HOME/.termux/boot"
ln -sf "$LAUNCHER" "$HOME/.termux/boot/agy-pocket-bridge.sh"

# 6. Check if `agy` is installed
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
echo "Setup complete! Restarting bridge now..."
"$LAUNCHER" --restart
sleep 1
curl -s http://127.0.0.1:8787/health || true
echo ""
