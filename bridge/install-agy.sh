#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail

export PREFIX="${PREFIX:-/data/data/com.termux/files/usr}"
export TERMUX_VERSION="${TERMUX_VERSION:-0.118.3}"
export PATH="$PREFIX/bin:$HOME/.local/bin:$HOME/bin:$PATH"
export DEBIAN_FRONTEND=noninteractive

case "$(uname -m)" in
  aarch64|arm64) ;;
  *) echo "This Termux Antigravity build requires ARM64. Detected $(uname -m)." >&2; exit 1 ;;
esac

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
  if ! apt-get update -y 2>&1; then
    echo "Switching Termux main mirror to https://packages.termux.dev/apt/termux-main..."
    echo "deb https://packages.termux.dev/apt/termux-main stable main" > "$PREFIX/etc/apt/sources.list"
    apt-get update -y
  fi
fi

echo "[2/4] Ensuring base dependencies (ca-certificates, resolv-conf, curl, tar, gzip)..."
apt-get install $APT_OPTS ca-certificates resolv-conf curl tar gzip || true

echo "[3/4] Checking Termux glibc loader..."
if [ ! -e "$PREFIX/glibc/lib/ld-linux-aarch64.so.1" ]; then
  if ! apt-get install $APT_OPTS glibc-repo; then
    echo "Installing official glibc-repo package directly..."
    GLIBC_REPO_DEB="$TMP_DIR/glibc-repo_1.0_all.deb"
    curl -fsSL "https://packages.termux.dev/apt/termux-main/pool/main/g/glibc-repo/glibc-repo_1.0_all.deb" -o "$GLIBC_REPO_DEB"
    dpkg -i "$GLIBC_REPO_DEB" || apt-get install -f $APT_OPTS || true
    rm -f "$GLIBC_REPO_DEB"
  fi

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

echo "[4/4] Downloading & installing Antigravity CLI (wallentx/antigravity-cli-termux)..."
URL="${AGY_INSTALL_URL:-https://github.com/wallentx/antigravity-cli-termux/releases/latest/download/antigravity-termux-standalone.tar.gz}"
ARCHIVE="$TMP_DIR/antigravity-termux-standalone.tar.gz"
EXTRACT_DIR="$TMP_DIR/.agy-extract"

rm -rf "$EXTRACT_DIR" "$ARCHIVE"
mkdir -p "$EXTRACT_DIR" "$PREFIX/bin"

echo "Downloading archive (~93 MB)..."
curl -fL --retry 3 --retry-delay 2 -sS "$URL" -o "$ARCHIVE"
echo "Downloaded $(wc -c < "$ARCHIVE") bytes."

echo "Extracting binaries..."
tar --no-same-owner --no-same-permissions -xzvf "$ARCHIVE" -C "$EXTRACT_DIR" agy agy.va39

install -m 0755 "$EXTRACT_DIR/agy" "$PREFIX/bin/agy"
install -m 0755 "$EXTRACT_DIR/agy.va39" "$PREFIX/bin/agy.va39"
rm -rf "$EXTRACT_DIR" "$ARCHIVE"

echo "Verifying agy..."
export PATH="$PREFIX/bin:$HOME/.local/bin:$HOME/bin:$PATH"
if command -v agy >/dev/null 2>&1; then
  agy --version
  echo "Done! Installed agy at: $(command -v agy)"
  echo "Next: open the TUI tab (with CLI: agy) or Termux and run 'agy acp --login' to sign in."
else
  echo "Installer finished, but 'agy' was not found on PATH."
  exit 1
fi
