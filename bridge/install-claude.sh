#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail

export PATH="$PREFIX/bin:$HOME/.local/bin:$HOME/bin:$PATH"
export DISABLE_AUTOUPDATER=1

# Newer @anthropic-ai/claude-code versions require a Linux glibc/musl native binary
# that does not ship an android-arm64 build for Termux. Pin to 2.1.112 (last pure-JS build).
CLAUDE_VERSION="${CLAUDE_CODE_TERMUX_VERSION:-2.1.112}"

# Keep the pinned build from replacing itself. Claude Code's auto-updater installs the
# latest (native-only) release, which cannot run on Termux, so the CLI "breaks" until it is
# reinstalled. Termux sessions are login shells that read $PREFIX/etc/profile.d and
# ~/.profile but not ~/.bashrc, so set the switch in all of them plus Claude's own config.
harden_claude() {
  mkdir -p "$PREFIX/etc/profile.d"
  {
    echo '# Added by Orbit: keep the Termux-compatible Claude Code build pinned'
    echo 'export DISABLE_AUTOUPDATER=1'
  } > "$PREFIX/etc/profile.d/orbit-claude.sh"
  for rc in "$HOME/.bashrc" "$HOME/.profile"; do
    touch "$rc"
    grep -q 'DISABLE_AUTOUPDATER=1' "$rc" || echo 'export DISABLE_AUTOUPDATER=1' >> "$rc"
  done
  node -e '
    const fs = require("fs"), p = require("path").join(require("os").homedir(), ".claude.json");
    let c = {};
    try { c = JSON.parse(fs.readFileSync(p, "utf8")); } catch {}
    if (c.autoUpdates !== false) {
      c.autoUpdates = false;
      fs.writeFileSync(p, JSON.stringify(c, null, 2));
    }
  ' || true
}

if [ "${1:-}" = "--harden" ]; then
  harden_claude
  exit 0
fi

echo "[1/4] Removing any incompatible Claude Code install..."
if [ -d "$PREFIX/lib/node_modules/@anthropic-ai/claude-code" ]; then
  chmod -R u+w "$PREFIX/lib/node_modules/@anthropic-ai/claude-code" 2>/dev/null || true
fi
npm uninstall -g @anthropic-ai/claude-code >/dev/null 2>&1 || true

echo "[2/4] Installing Termux-compatible Claude Code (@anthropic-ai/claude-code@${CLAUDE_VERSION})..."
DISABLE_AUTOUPDATER=1 npm install -g "@anthropic-ai/claude-code@${CLAUDE_VERSION}"

echo "[3/4] Fixing shebang for Termux..."
CLAUDE_BIN="$(command -v claude || true)"
CLAUDE_CLI="$PREFIX/lib/node_modules/@anthropic-ai/claude-code/cli.js"
for f in "$CLAUDE_BIN" "$CLAUDE_CLI"; do
  if [ -n "$f" ] && [ -f "$f" ]; then
    if command -v termux-fix-shebang >/dev/null 2>&1; then
      termux-fix-shebang "$f" || true
    else
      sed -i "1s|^#!/usr/bin/env |#!$PREFIX/bin/env |" "$f" || true
    fi
  fi
done

# Stop manual Termux runs from self-updating into the unsupported native build
harden_claude

echo "[4/4] Verifying claude..."
if command -v claude >/dev/null 2>&1; then
  echo "Done! Installed claude at: $(command -v claude)"
  DISABLE_AUTOUPDATER=1 claude --version
  echo "Next: open the TUI tab (with CLI: claude) or Termux and run 'claude' once to sign in."
else
  echo "Installer finished, but 'claude' was not found on PATH."
  exit 1
fi
