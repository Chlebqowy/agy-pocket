#!/usr/bin/env bash
set -euo pipefail

export PATH="${PREFIX:-/usr}/bin:$HOME/.local/bin:$HOME/bin:$PATH"

IS_TERMUX=0
if [ -n "${TERMUX_VERSION:-}" ] || [[ "${PREFIX:-}" == *com.termux* ]]; then IS_TERMUX=1; fi

# On Termux, a native Termux build (if the repo has one) beats the npm package.
if [ "$IS_TERMUX" -eq 1 ] && pkg show codex >/dev/null 2>&1; then
  echo "[1/3] Installing Codex from the Termux repository (native build)..."
  pkg install -y codex
else
  echo "[1/3] Installing OpenAI Codex CLI (@openai/codex)..."
  npm install -g @openai/codex

  # npm skips the per-platform binary package on Android: @openai/codex-linux-arm64 is
  # declared for os "linux" while Termux reports "android". The launcher supports Android
  # arm64 (it looks for the aarch64 musl build), so fetch that package where it expects it.
  if [ "$IS_TERMUX" -eq 1 ]; then
    ARCH="$(uname -m)"
    case "$ARCH" in
      aarch64|arm64) PLAT="linux-arm64"; TRIPLE="aarch64-unknown-linux-musl" ;;
      x86_64) PLAT="linux-x64"; TRIPLE="x86_64-unknown-linux-musl" ;;
      *) echo "Codex has no build for $ARCH."; exit 1 ;;
    esac
    ROOT="$(npm root -g)/@openai/codex"
    VER="$(node -p "require('$ROOT/package.json').version")"
    DEST="$ROOT/node_modules/@openai/codex-$PLAT"
    if [ ! -x "$DEST/vendor/$TRIPLE/bin/codex" ]; then
      echo "      Fetching the $PLAT binary (npm skips it on Android)..."
      TMP="$(mktemp -d)"
      (cd "$TMP" && npm pack "@openai/codex@${VER}-${PLAT}" >/dev/null)
      rm -rf "$DEST"
      mkdir -p "$DEST"
      tar -xzf "$TMP"/*.tgz -C "$DEST" --strip-components=1
      rm -rf "$TMP"
      chmod +x "$DEST/vendor/$TRIPLE/bin/"* 2>/dev/null || true
    fi
  fi
fi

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
    echo "NOTE: 'codex' installed but failed to run on this device. Check the output above,"
    echo "or use Codex through a PC bridge."
    exit 1
  fi
else
  echo "Installer finished, but 'codex' was not found on PATH."
  exit 1
fi
