#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail

export PREFIX="${PREFIX:-/data/data/com.termux/files/usr}"
export TERMUX_VERSION="${TERMUX_VERSION:-0.118.3}"
export PATH="$PREFIX/bin:$HOME/.local/bin:$HOME/bin:$PATH"
export DEBIAN_FRONTEND=noninteractive

APT_OPTS="-y -o Dpkg::Options::=--force-confdef -o Dpkg::Options::=--force-confold"

echo "[1/4] Checking Termux base dependencies (ca-certificates, resolv-conf)..."
apt-get update -y || true
apt-get install $APT_OPTS ca-certificates resolv-conf curl || true

echo "[2/4] Checking Termux glibc loader..."
if [ ! -e "$PREFIX/glibc/lib/ld-linux-aarch64.so.1" ]; then
  echo "Installing glibc-repo..."
  if ! apt-get install $APT_OPTS glibc-repo; then
    echo "Mirror did not list glibc-repo; installing official glibc-repo .deb directly..."
    TMP_DEB="${PREFIX}/tmp/glibc-repo_1.0_all.deb"
    mkdir -p "${PREFIX}/tmp"
    if curl -fsSL "https://packages.termux.dev/apt/termux-main/pool/main/g/glibc-repo/glibc-repo_1.0_all.deb" -o "$TMP_DEB"; then
      dpkg -i "$TMP_DEB" || apt-get install -f $APT_OPTS || true
      rm -f "$TMP_DEB"
    else
      echo "Falling back to writing glibc.list directly..."
      mkdir -p "$PREFIX/etc/apt/sources.list.d"
      echo "deb https://packages.termux.dev/apt/termux-glibc glibc stable" > "$PREFIX/etc/apt/sources.list.d/glibc.list"
    fi
  fi

  echo "Updating apt index & installing glibc + glibc-runner..."
  apt-get update -y || true
  apt-get install $APT_OPTS glibc glibc-runner
else
  echo "Found existing Termux glibc loader."
fi

echo "[3/4] Installing Antigravity CLI (agy) for Termux..."
curl -fsSL https://raw.githubusercontent.com/wallentx/antigravity-cli-termux/dev/install.sh \
  | AGY_INSTALL_SKIP_LAUNCH=1 TERMUX_VERSION="$TERMUX_VERSION" PREFIX="$PREFIX" bash

echo "[4/4] Verifying agy..."
export PATH="$PREFIX/bin:$HOME/.local/bin:$HOME/bin:$PATH"
if command -v agy >/dev/null 2>&1; then
  echo "Done! Installed agy at: $(command -v agy)"
  agy --version || true
  echo "Next: open the TUI tab (with CLI: agy) or Termux and run 'agy acp --login' to sign in."
else
  echo "Installer finished, but 'agy' was not found on PATH yet. Check ~/.bashrc or ~/.local/bin."
  exit 1
fi
