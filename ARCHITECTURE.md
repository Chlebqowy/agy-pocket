# agy-pocket Architecture

Mobile-first Android client + Termux/PC bridge for Google Antigravity CLI (`agy`).

## How to build / run / test

- **Web UI** (`web/`): prepend `C:\Users\Chlebqowy\AppData\Roaming\fnm\aliases\default` to `PATH`, then `npm install && npm run build`. Dev server: `npm run dev`.
- **Bridge** (`bridge/`): `npm install && node server.mjs` (or `./start-pc.ps1` on Windows PC, `bash termux-setup.sh` in Android Termux).
- **Android APK** (`android/`): copies `web/dist` into `android/app/src/main/assets/web` and builds with Gradle (`./build-apk.ps1`).

## Directory map

- `bridge/` — Zero-native-dep Node.js HTTP + WebSocket bridge (`server.mjs`), Linux/Termux stdlib PTY helper (`pty-helper.py`), Termux setup script (`termux-setup.sh`), and Windows PC launcher (`start-pc.ps1`).
- `web/` — React + TypeScript + Vite mobile-first UI styled via chezmoi theme tokens (`~/.config/agy-pocket/theme.css` with compiled-in blue fallbacks).
- `android/` — Native Kotlin WebView wrapper APK that serves bundled `web/dist` via `WebViewAssetLoader` and triggers Termux background startup via `com.termux.RUN_COMMAND` intent.

## Data flow

1. **Android APK** launches `MainActivity` -> loads bundled `web/dist` at `https://appassets.androidplatform.net/assets/web/index.html` and exposes `window.AndroidBridge` (`startTermuxBridge()`, `openTermux()`, `copyToClipboard()`).
2. When the **Phone (Termux)** target is active, the UI calls `AndroidBridge.startTermuxBridge()` -> Android fires `com.termux.RUN_COMMAND` for `~/.agy-pocket/start-bridge.sh` -> Termux starts `bridge/server.mjs` on `127.0.0.1:8787`.
3. When the **PC** target is active, the UI connects directly over LAN/Tailscale to `ws://<pc-ip>:8787/ws` with Bearer token auth.
4. `bridge/server.mjs` spawns `agy acp --stdio` (JSON-RPC 2.0 Agent Client Protocol) for structured chat, streaming tokens, thinking blocks, tool-call cards, live step checklists, and interactive `session/request_permission` approvals.
5. The optional **TUI** tab opens `/ws/tui` -> `pty-helper.py` spawns `agy` in a real Linux/Termux PTY and streams to an interactive terminal view with touch shortcut keys (`Ctrl+K`, `Ctrl+C`, `Esc`, `Tab`, arrows).

## Key decisions

- **Zero native Node addons in `bridge/`**: Termux doesn't need `clang`/`node-gyp` to install `bridge/`; PTY support uses Python 3's stdlib `pty` module.
- **ACP (`agy acp`) over terminal scraping**: Gives clean structured thinking, tool calls, step plans, and one-tap permission approvals without fragile ANSI parsing.
- **`WebViewAssetLoader` in Android**: Avoids `file://` origin restrictions so ES modules, `localStorage`, and `ws://127.0.0.1:8787` work reliably offline inside the APK.

## Known gotchas

- `agy` on Android requires Termux (VA39-patched wrapper or `proot-distro` Ubuntu) because the official Linux ARM64 binary uses glibc + 48-bit VA TCMalloc.
- Termux requires `allow-external-apps = true` in `~/.termux/termux.properties` (handled by `termux-setup.sh`) for `com.termux.RUN_COMMAND` to work.
