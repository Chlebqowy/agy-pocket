#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail

export PATH="$PREFIX/bin:$HOME/.local/bin:$HOME/bin:$PATH"

echo "[1/2] Installing Claude Code CLI (@anthropic-ai/claude-code)..."
npm install -g @anthropic-ai/claude-code

echo "[2/2] Verifying claude..."
if command -v claude >/dev/null 2>&1; then
  echo "Done! Installed claude at: $(command -v claude)"
  claude --version || true
  echo "Next: open the TUI tab (with Agent CLI set to Claude) or Termux and run 'claude' once to sign in."
else
  echo "Installer finished, but 'claude' was not found on PATH."
  exit 1
fi
