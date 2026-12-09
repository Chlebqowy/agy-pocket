#!/usr/bin/env bash
set -euo pipefail

export PATH="${PREFIX:-/usr}/bin:$HOME/.local/bin:$HOME/bin:$PATH"

echo "[1/2] Installing Kimi Code CLI (kimi-code)..."
npm install -g kimi-code@latest

# npm's Unix shims use /usr/bin/env; make a global shim runnable on Termux too.
KIMI_BIN="$(command -v kimi || true)"
if [ -n "$KIMI_BIN" ] && [ -f "$KIMI_BIN" ] && [ -n "${PREFIX:-}" ]; then
  if command -v termux-fix-shebang >/dev/null 2>&1; then
    termux-fix-shebang "$KIMI_BIN" || true
  fi
fi

echo "[2/2] Verifying kimi..."
if ! command -v kimi >/dev/null 2>&1; then
  echo "Installer finished, but 'kimi' was not found on PATH. Ensure npm's global bin directory is on PATH." >&2
  exit 1
fi
if ! kimi --version; then
  echo "'kimi' installed but failed to run. Kimi Code requires Node.js 22.19.0 or later." >&2
  exit 1
fi

echo "Installed kimi at: $(command -v kimi)"
echo "Done! Open the Kimi TUI tab (or run 'kimi') and use /login to sign in."
