# Orbit (`agy-pocket`) Architecture

Mobile-first Android client + Termux/PC bridge for **Google Antigravity CLI (`agy`)** and **Claude Code CLI (`claude`)**.
Private GitHub repo: `https://github.com/Chlebqowy/agy-pocket`

## How to build / run / test

- **Web UI** (`web/`): prepend `C:\Users\Chlebqowy\AppData\Roaming\fnm\aliases\default` to `PATH`, then `npm install && npm run build`. Dev server: `npm run dev`.
- **Bridge** (`bridge/`): `npm install && node server.mjs` (or `./start-pc.ps1` on Windows PC, `bash termux-setup.sh` in Android Termux).
- **Android APK** (`android/`): run `powershell -ExecutionPolicy Bypass -File android/build-apk.ps1` (pass `-Install` to sideload via `adb`). Uses user-scope Android SDK (`%LOCALAPPDATA%\Android\Sdk`) and Gradle 8.11.1 (`%LOCALAPPDATA%\gradle-8.11.1`).

## Directory map

- `bridge/` — Zero-native-dep Node.js HTTP + WebSocket bridge (`server.mjs`), Linux/Termux stdlib PTY helper (`pty-helper.py`), Termux setup script (`termux-setup.sh`), one-tap installers (`install-agy.sh`, `install-claude.sh`), and Windows PC launcher (`start-pc.ps1`).
- `web/` — React + TypeScript + Vite mobile-first UI, "deep space" theme: nebula/starfield backdrop, glass surfaces, bundled Inter + Space Grotesk + JetBrains Mono (`@fontsource`). Tokens in `src/theme.css` supporting **Orbit (`dark`)**, **Light (`light`)**, **Aurora Light (`light-color`)**, **Slate (`slate`, dark gray)**, **Custom (`custom`, user-editable palette)**, and config-gated **Chezmoi (`chezmoi`, only visible when `enableChezmoiTheme: true` in `~/.config/agy-pocket/config.json` and served at `/chezmoi-theme.css`)**. Demo states: `#state=populated|empty|permission|tui|error|loading` plus `&agent=claude|codex|local`, `&open=drawer|settings`, `&theme=light|light-color|slate|custom|chezmoi`.
- `android/` — Native Kotlin WebView wrapper APK (`android:label="Orbit"`, `applicationId="com.agypocket.app"`, layered orbital adaptive vector icon, `FileProvider` for opening bridge files in default Android apps) serving bundled `web/dist` via `WebViewAssetLoader` and triggering Termux via `com.termux.RUN_COMMAND` intent.

## Data flow

1. **Android APK** launches `MainActivity` -> loads bundled `web/dist` at `https://appassets.androidplatform.net/assets/web/index.html` and exposes `window.AndroidBridge` (`startTermuxBridge()`, `restartTermuxBridge()`, `openTermux()`, `openRemoteFile()`, `copyToClipboard()`, `getPlatformInfo()`).
2. **Multi-peer Targets**: Supports default **Phone** (`127.0.0.1:8787`) and **PC** plus arbitrary user-added Phone/PC peers for **Phone↔Phone** (`start-bridge.sh --lan`), **PC↔PC**, and **Phone↔PC** connections with Bearer token auth.
3. **Quad Agent Backends (`agy`, `claude`, `codex`, PC-only `local`)**:
   - **Antigravity (`agy`)**: `bridge/server.mjs` spawns `agy acp --stdio` (JSON-RPC 2.0 ACP) for structured streaming, thinking blocks, tool-call cards, live step checklists, and interactive `session/request_permission` approvals.
   - **Claude Code (`claude`)**: persistent `claude -p --verbose --input-format stream-json --output-format stream-json --include-partial-messages` process with control-request permissions.
   - **OpenAI Codex (`codex`)**: `codex exec [resume <thread_id>] --json --sandbox <mode>` streaming reasoning, messages, command execution, and file changes.
   - **Local LLM (`local`, PC-only)**: `coder ask --raw` (code mode) or streaming Ollama `/api/chat` (chat mode), emitting `acp:phase` (`launching` → `thinking`) and `tokensPerSec`.
4. **Global Cloud Conversations**: Optional private Git repo sync (`cloud:sync|status|list|save|load`) stored at `~/.orbit-cloud/conversations/<id>.json`, shared with Orbit Deck (`agytui/src/cloud.rs`).
5. **Raw TUI & Terminal Editor** (`/ws/tui?backend=agy|claude|codex` or `cmd=editor&file=...`): `pty-helper.py` spawns the CLI or Termux default editor (`$VISUAL`→`$EDITOR`→`git core.editor`→`micro`/`nano`/`vim`/`vi`). `TuiView.tsx` renders a composer-style bottom input bar matching Chat unless direct keyboard mode (`Kbd`) is toggled on.
6. **ToS-safe local usage metering**: 5h/7d usage limits are estimated purely from local transcript `.jsonl` files (no undocumented third-party OAuth scraping).
7. **In-app maintenance**: `bridge:restart`, `bridge:run_setup`, `setup:install_agy`, and `setup:install_claude` stream live logs into banners.

## Key decisions

- **Zero native Node addons in `bridge/`**: Termux doesn't need `clang`/`node-gyp` to install `bridge/`; PTY support uses Python 3's stdlib `pty` module.
- **Keep `applicationId = "com.agypocket.app"`** after renaming app label to **Orbit** so `adb install -r` upgrades in place without losing `localStorage` settings.
- **Per-agent usage isolation**: `usageByBackend` tracks token/context/cost/tok-per-sec usage separately per backend.
- **Agent registry (`web/src/agents.tsx`)**: one entry per agent (`agy`, `claude`, `codex`, `local`, all `implemented: true`). `local` has `pcOnly: true` and `hasLaunchPhase: true`.
- **Config-gated Chezmoi**: Chezmoi theme is hidden unless `enableChezmoiTheme: true` in `~/.config/agy-pocket/config.json`, while `Custom` and `Slate` remain available for every user.
- **Per-agent colour identity**: `<html data-agent="agy|claude">` swaps the `--agent-*` ramp (agy = cyan→indigo, Claude = amber→orchid) so the whole UI shows which agent is active. Elements that must show a *specific* agent (drawer tiles, session tags, past messages) use `tile-*`/`agent-*`/`tag-*` classes that re-declare the ramp; derived vars (`--agent-grad`, `--fill-grad`, `--agent-soft`) must be re-declared in the same selector list or they resolve to the root agent's colours. Filled buttons use the darker `--fill-*` ramp for white-text contrast.

## Known gotchas

- Never write `*/` inside a CSS comment (e.g. `.tile-*/`): it closes the comment and silently drops the token block.

- **Google Play Termux** (`googleplay.*`) strips `RunCommandService` and uses dead/old mirrors without `glibc-repo`. Use **F-Droid or GitHub Releases Termux** for both `RUN_COMMAND` auto-start and `pkg install glibc-repo` (needed by `wallentx/antigravity-cli-termux` for the 39-bit VA / glibc loader).
- **Do not use `pacman` on apt-based Termux** — it fails with `database is incorrect version`. Use `pkg install glibc-repo && pkg update && pkg install glibc glibc-runner`.
- `npm install` / `vite build` / `adb` / `git` on Windows need `BypassSandbox: true` when accessing network, USB/ADB daemon, or directories created outside the sandbox.
