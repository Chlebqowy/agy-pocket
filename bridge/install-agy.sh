#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail

export PREFIX="${PREFIX:-/data/data/com.termux/files/usr}"
export TERMUX_VERSION="${TERMUX_VERSION:-0.118.3}"
export PATH="$PREFIX/bin:$HOME/.local/bin:$HOME/bin:$PATH"
export DEBIAN_FRONTEND=noninteractive

APT_OPTS="-y -o Dpkg::Options::=--force-confdef -o Dpkg::Options::=--force-confold"
TMP_DIR="${PREFIX}/tmp"
mkdir -p "$TMP_DIR"

echo "[1/4] Updating Termux keyring & package index..."
if ! apt-get update -y 2>&1; then
  echo "apt-get update reported a signing or mirror issue; refreshing official termux-keyring..."
  KEYRING_DEB="$TMP_DIR/termux-keyring.deb"
  if curl -fsSL "https://packages.termux.dev/apt/termux-main/pool/main/t/termux-keyring/termux-keyring_3.14_all.deb" -o "$KEYRING_DEB"; then
    dpkg -i "$KEYRING_DEB" || true
    rm -f "$KEYRING_DEB"
  fi
  # Ensure primary sources.list points to the official Termux main repo if still broken
  if ! apt-get update -y 2>&1; then
    echo "Switching Termux main mirror to https://packages.termux.dev/apt/termux-main..."
    echo "deb https://packages.termux.dev/apt/termux-main stable main" > "$PREFIX/etc/apt/sources.list"
    apt-get update -y
  fi
fi

echo "[2/4] Ensuring base dependencies (ca-certificates, resolv-conf, curl)..."
apt-get install $APT_OPTS ca-certificates resolv-conf curl || true

echo "[3/4] Checking Termux glibc loader..."
if [ ! -e "$PREFIX/glibc/lib/ld-linux-aarch64.so.1" ]; then
  if ! apt-get install $APT_OPTS glibc-repo; then
    echo "Installing official glibc-repo package directly..."
    GLIBC_REPO_DEB="$TMP_DIR/glibc-repo_1.0_all.deb"
    curl -fsSL "https://packages.termux.dev/apt/termux-main/pool/main/g/glibc-repo/glibc-repo_1.0_all.deb" -o "$GLIBC_REPO_DEB"
    dpkg -i "$GLIBC_REPO_DEB" || apt-get install -f $APT_OPTS || true
    rm -f "$GLIBC_REPO_DEB"
  fi

  # Make sure glibc.list points to the official signed termux-glibc repo
  if [ -f "$PREFIX/etc/apt/sources.list.d/glibc.list" ]; then
    sed -i 's|https\?://[^ ]*/apt/termux-glibc|https://packages.termux.dev/apt/termux-glibc|g' "$PREFIX/etc/apt/sources.list.d/glibc.list" || true
  else
    mkdir -p "$PREFIX/etc/apt/sources.list.d"
    echo "deb https://packages.termux.dev/apt/termux-glibc glibc stable" > "$PREFIX/etc/apt/sources.list.d/glibc.list"
  fi

  apt-get update -y
  apt-get install $APT_OPTS glibc
else
  echo "Found existing Termux glibc loader."
fi

echo "[4/4] Installing Antigravity CLI (agy) for Termux..."
curl -fsSL https://raw.githubusercontent.com/wallentx/antigravity-cli-termux/dev/install.sh \
  | AGY_INSTALL_SKIP_LAUNCH=1 TERMUX_VERSION="$TERMUX_VERSION" PREFIX="$PREFIX" bash

export PATH="$PREFIX/bin:$HOME/.local/bin:$HOME/bin:$PATH"
if command -v agy >/dev/null 2>&1; then
  echo "Done! Installed agy at: $(command -v agy)"
  agy --version || true
  echo "Next: open the TUI tab (with CLI: agy) or Termux and run 'agy acp --login' to sign in."
else
  echo "Installer finished, but 'agy' was not found on PATH yet. Check ~/.bashrc or ~/.local/bin."
  exit 1
fi
