#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail

export PATH="$PREFIX/bin:$HOME/.local/bin:$HOME/bin:$PATH"

echo "[1/3] Checking Termux glibc loader..."
if [ ! -e "$PREFIX/glibc/lib/ld-linux-aarch64.so.1" ]; then
  echo "Installing glibc-repo via pkg (apt)..."
  pkg update -y || true
  if pkg install -y glibc-repo; then
    pkg update -y || true
    pkg install -y glibc glibc-runner
  else
    echo ""
    echo "ERROR: 'glibc-repo' was not found in your current Termux apt mirrors."
    echo "If you are still on Google Play Termux, switch to the F-Droid or GitHub release of Termux."
    echo "If you are already on F-Droid/GitHub Termux, run 'termux-change-repo' and pick a synced mirror, then retry."
    exit 1
  fi
else
  echo "Found existing Termux glibc loader."
fi

echo "[2/3] Installing Antigravity CLI (agy) for Termux..."
curl -fsSL https://raw.githubusercontent.com/wallentx/antigravity-cli-termux/dev/install.sh | bash

echo "[3/3] Verifying agy..."
export PATH="$PREFIX/bin:$HOME/.local/bin:$HOME/bin:$PATH"
if command -v agy >/dev/null 2>&1; then
  echo "Done! Installed agy at: $(command -v agy)"
  echo "Next: open the TUI tab (or Termux) and run 'agy acp --login' to sign in."
else
  echo "Installer finished, but 'agy' was not found on PATH yet. Check ~/.bashrc or ~/.local/bin."
  exit 1
fi
