#!/usr/bin/env bash
set -euo pipefail

export PATH="${PREFIX:-/usr}/bin:$HOME/.local/bin:$HOME/bin:$PATH"

echo "[1/3] Installing OpenAI Codex CLI (@openai/codex)..."
npm install -g @openai/codex

echo "[2/3] Fixing shebang if on Termux..."
CODEX_BIN="$(command -v codex || true)"
if [ -n "$CODEX_BIN" ] && [ -f "$CODEX_BIN" ] && [ -n "${PREFIX:-}" ]; then
  if command -v termux-fix-shebang >/dev/null 2>&1; then
    termux-fix-shebang "$CODEX_BIN" || true
  else
    sed -i "1s|^#!/usr/bin/env |#!$PREFIX/bin/env |" "$CODEX_BIN" || true
  fi
fi

echo "[3/3] Verifying codex..."
if command -v codex >/dev/null 2>&1; then
  echo "Installed codex at: $(command -v codex)"
  if codex --version; then
    echo "Done! Sign in by opening the TUI tab (CLI: codex) or running 'codex login'."
  else
    echo ""
    echo "NOTE: 'codex' installed, but failed to execute on this CPU/OS."
    echo "If you are on Android Termux, @openai/codex may require a PC bridge (connect to PC in Orbit)."
    exit 1
  fi
else
  echo "Installer finished, but 'codex' was not found on PATH."
  exit 1
fi
