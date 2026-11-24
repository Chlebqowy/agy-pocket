#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail

export PATH="$PREFIX/bin:$HOME/.local/bin:$PATH"

echo "[1/4] Checking Termux pacman..."
if ! command -v pacman >/dev/null 2>&1; then
  pkg update -y
  pkg install -y pacman curl
fi

echo "[2/4] Configuring Termux gpkg (glibc) repository..."
PACMAN_CONF="$PREFIX/etc/pacman.conf"
if ! grep -q '^\[gpkg\]' "$PACMAN_CONF" 2>/dev/null; then
  printf '\n[gpkg]\nServer = https://service.termux-pacman.dev/gpkg/$arch\n' >> "$PACMAN_CONF"
fi
pacman-key --init || true
pacman-key --populate || true

echo "[3/4] Installing glibc and glibc-runner..."
pacman -Syu --noconfirm glibc glibc-runner

echo "[4/4] Installing Antigravity CLI (agy) for Termux..."
curl -fsSL https://raw.githubusercontent.com/wallentx/antigravity-cli-termux/dev/install.sh | bash

export PATH="$PREFIX/bin:$HOME/.local/bin:$HOME/bin:$PATH"
if command -v agy >/dev/null 2>&1; then
  echo "Done! Installed agy at: $(command -v agy)"
  echo "Next: open the TUI tab (or Termux) and run 'agy acp --login' to sign in."
else
  echo "Installer finished, but 'agy' was not found on PATH yet. Check ~/.bashrc or ~/.local/bin."
  exit 1
fi
