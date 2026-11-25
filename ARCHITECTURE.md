# Orbit (`agy-pocket`) Architecture

Mobile-first Android client + Termux/PC bridge for **Google Antigravity CLI (`agy`)** and **Claude Code CLI (`claude`)**.
Private GitHub repo: `https://github.com/Chlebqowy/agy-pocket`

## How to build / run / test

- **Web UI** (`web/`): prepend `C:\Users\Chlebqowy\AppData\Roaming\fnm\aliases\default` to `PATH`, then `npm install && npm run build`. Dev server: `npm run dev`.
- **Bridge** (`bridge/`): `npm install && node server.mjs` (or `./start-pc.ps1` on Windows PC, `bash termux-setup.sh` in Android Termux).
- **Android APK** (`android/`): run `powershell -ExecutionPolicy Bypass -File android/build-apk.ps1` (pass `-Install` to sideload via `adb`). Uses user-scope Android SDK (`%LOCALAPPDATA%\Android\Sdk`) and Gradle 8.11.1 (`%LOCALAPPDATA%\gradle-8.11.1`).

## Directory map

- `bridge/` — Zero-native-dep Node.js HTTP + WebSocket bridge (`server.mjs`), Linux/Termux stdlib PTY helper (`pty-helper.py`), Termux setup script (`termux-setup.sh`), one-tap installers (`install-agy.sh`, `install-claude.sh`), and Windows PC launcher (`start-pc.ps1`).
- `web/` — React + TypeScript + Vite mobile-first UI, "deep space" theme: nebula/starfield backdrop, glass surfaces, bundled Space Grotesk + JetBrains Mono (`@fontsource`). Tokens in `src/theme.css` (hues map to chezmoi `--c-*` with compiled-in fallbacks, so Android needs no chezmoi) plus a "dawn" Light mode and a flat "Chezmoi" theme that uses the user's machine palette directly (`[data-theme="dark|light|chezmoi"]`, cycled from the drawer or `/theme`). Backgrounds are a three-hue mesh per agent (`--bg-1..3`), never black-to-colour. Demo states for screenshots: `#state=populated|empty|permission|tui|error|loading` plus `&agent=claude`, `&open=drawer|settings`, `&theme=light|chezmoi`.
- `android/` — Native Kotlin WebView wrapper APK (`android:label="Orbit"`, `applicationId="com.agypocket.app"`, layered orbital adaptive vector icon) serving bundled `web/dist` via `WebViewAssetLoader` and triggering Termux via `com.termux.RUN_COMMAND` intent (with clipboard + open-Termux fallback).

## Data flow

1. **Android APK** launches `MainActivity` -> loads bundled `web/dist` at `https://appassets.androidplatform.net/assets/web/index.html` and exposes `window.AndroidBridge` (`startTermuxBridge()`, `restartTermuxBridge()`, `openTermux()`, `copyToClipboard()`, `getPlatformInfo()`).
2. **Targets**: **Phone (Termux)** connects to `ws://127.0.0.1:8787/ws`; **PC (Remote)** connects over LAN/Tailscale to `ws://<pc-ip>:8787/ws` with Bearer token auth.
3. **Dual Agent Backends (`agy` ↔ `claude`)**:
   - **Antigravity (`agy`)**: `bridge/server.mjs` spawns `agy acp --stdio` (JSON-RPC 2.0 ACP) for structured streaming, thinking blocks, tool-call cards, live step checklists, and interactive `session/request_permission` approvals.
   - **Claude Code (`claude`)**: spawns `claude -p <text> --output-format stream-json --verbose` with `--resume <claudeSessionId>`, `--model`, `--effort`, and `--permission-mode`, mapping events into the same structured Chat UI + per-agent token/context/cost usage display.
4. **Raw TUI tab** (`/ws/tui?backend=agy|claude`): `pty-helper.py` spawns either `agy` or `claude` in a real Linux/Termux PTY with touch shortcut keys (`CLI: agy/claude`, `Ctrl+K`, `Ctrl+C`, `Esc`, `Tab`, arrows, `/model`, `/usage`).
5. **In-app maintenance**: `bridge:restart` cleanly restarts `server.mjs`; `setup:install_agy` and `setup:install_claude` stream live install logs into scrollable error/setup banners.

## Key decisions

- **Zero native Node addons in `bridge/`**: Termux doesn't need `clang`/`node-gyp` to install `bridge/`; PTY support uses Python 3's stdlib `pty` module.
- **Keep `applicationId = "com.agypocket.app"`** after renaming app label to **Orbit** so `adb install -r` upgrades in place without losing `localStorage` settings.
- **Per-agent usage isolation**: `usageByBackend` tracks token/context/cost usage separately for `agy` and `claude` so only the active agent's usage is shown.

- **Agent registry (`web/src/agents.tsx`)**: one entry per agent (name, labels, icon, modes, efforts, models, `implemented`, `pcOnly`, `hasLaunchPhase`). Codex and Local LLM are UI-only previews (`implemented: false`): selectable, but nothing is sent to the bridge. Local LLM is PC-only and has `code` (localcoder) and `chat` (Ollama) modes with separate model families; local replies can show a `phase: 'launching'` state before thinking.
- **Per-agent colour identity**: `<html data-agent="agy|claude">` swaps the `--agent-*` ramp (agy = cyan→indigo, Claude = amber→orchid) so the whole UI shows which agent is active. Elements that must show a *specific* agent (drawer tiles, session tags, past messages) use `tile-*`/`agent-*`/`tag-*` classes that re-declare the ramp; derived vars (`--agent-grad`, `--fill-grad`, `--agent-soft`) must be re-declared in the same selector list or they resolve to the root agent's colours. Filled buttons use the darker `--fill-*` ramp for white-text contrast.

## Known gotchas

- Never write `*/` inside a CSS comment (e.g. `.tile-*/`): it closes the comment and silently drops the token block.

- **Google Play Termux** (`googleplay.*`) strips `RunCommandService` and uses dead/old mirrors without `glibc-repo`. Use **F-Droid or GitHub Releases Termux** for both `RUN_COMMAND` auto-start and `pkg install glibc-repo` (needed by `wallentx/antigravity-cli-termux` for the 39-bit VA / glibc loader).
- **Do not use `pacman` on apt-based Termux** — it fails with `database is incorrect version`. Use `pkg install glibc-repo && pkg update && pkg install glibc glibc-runner`.
- `npm install` / `vite build` / `adb` / `git` on Windows need `BypassSandbox: true` when accessing network, USB/ADB daemon, or directories created outside the sandbox.
