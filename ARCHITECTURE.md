# Orbit (`agy-pocket`) Architecture

Mobile-first Android client + Termux/PC bridge for **Google Antigravity CLI (`agy`)**, **Claude Code CLI (`claude`)**, **OpenAI Codex CLI (`codex`)**, and PC-only **Local LLMs** (`Ollama` / `coder`).

## How to build / run / test

- **Web UI** (`web/`): ensure Node.js is on `PATH` (e.g. `%APPDATA%\fnm\aliases\default` on Windows), then `npm install && npm run build`. Dev server: `npm run dev`.
- **Bridge** (`bridge/`): `npm install && node server.mjs` (or `./start-pc.ps1` on Windows PC, `bash termux-setup.sh` in Android Termux).
- **Android APK** (`android/`): run `powershell -ExecutionPolicy Bypass -File android/build-apk.ps1` (pass `-Install` to sideload via `adb`). Uses user-scope Android SDK (`%LOCALAPPDATA%\Android\Sdk`) and Gradle 8.11.1 (`%LOCALAPPDATA%\gradle-8.11.1`).

## Directory map

- `bridge/` — Zero-native-dep Node.js HTTP + WebSocket bridge (`server.mjs`), Linux/Termux stdlib PTY helper (`pty-helper.py`), Termux setup script (`termux-setup.sh`), one-tap installers (`install-agy.sh`, `install-claude.sh`, `install-codex.sh`), and Windows PC launcher (`start-pc.ps1`).
- `web/` — React + TypeScript + Vite mobile-first UI, "deep space" theme: nebula/starfield backdrop, glass surfaces, bundled Inter + Space Grotesk + JetBrains Mono (`@fontsource`) with a `Default | System` font toggle (`data-font`). Tokens in `src/theme.css` supporting **Orbit (`dark`)**, **Black Hole (`black-hole`, OLED black)**, **Starlight (`light`)**, **Aurora Light (`light-color`)**, **Slate (`slate`, dark gray)**, **Custom (`custom`, mid-gray & purple default, user-editable palette)**, and config-gated **Chezmoi (`chezmoi`, only visible when `enableChezmoiTheme: true` in `~/.config/agy-pocket/config.json` and served at `/chezmoi-theme.css`)**. Demo states: `#state=populated|empty|permission|tui|visual|launching|error|loading` plus `&agent=claude|codex|local`, `&open=drawer|settings`, `&theme=dark|black-hole|light|light-color|slate|custom|chezmoi`, `&font=default|system`, `&unavailable=codex`.
- `android/` — Native Kotlin WebView wrapper APK (`android:label="Orbit"`, `applicationId="com.agypocket.app"`, layered orbital adaptive vector icon, `FileProvider` for opening bridge files in default Android apps) serving bundled `web/dist` via `WebViewAssetLoader` and triggering Termux via `com.termux.RUN_COMMAND` intent.

## Data flow

1. **Android APK** launches `MainActivity` -> loads bundled `web/dist` at `https://appassets.androidplatform.net/assets/web/index.html`, bundles `bridge/*` + `bridge-version.txt` in `assets/bridge/`, auto-runs `termux-setup.sh` on APK version/build updates, and exposes `window.AndroidBridge` (`startTermuxBridge()`, `restartTermuxBridge()`, `runTermuxSetup()`, `getAppBuildTag()`, `getBundledBridgeJson()`, `openTermux()`, `openRemoteFile()`, `copyToClipboard()`, `getPlatformInfo()`).
2. **Multi-peer Targets**: Supports default **Phone** (`127.0.0.1:8787`) and **PC** plus arbitrary user-added Phone/PC peers for **Phone↔Phone** (`start-bridge.sh --lan`), **PC↔PC**, and **Phone↔PC** connections with Bearer token auth.
3. **Quad Agent Backends (`agy`, `claude`, `codex`, PC-only `local`)**:
   - **Antigravity (`agy`)**: `bridge/server.mjs` spawns `agy acp --stdio` (JSON-RPC 2.0 ACP) for structured streaming, thinking blocks, tool-call cards, live step checklists, and interactive `session/request_permission` approvals.
   - **Claude Code (`claude`)**: persistent `claude -p --verbose --input-format stream-json --output-format stream-json --include-partial-messages` process with control-request permissions.
   - **OpenAI Codex (`codex`)**: `codex exec [resume <thread_id>] --json --sandbox <mode>` streaming reasoning, messages, command execution, and file changes.
   - **Local LLM (`local`, PC-only)**: `coder ask --raw` (code mode) or streaming Ollama `/api/chat` (chat mode), emitting `acp:phase` (`launching` → `thinking`) and `tokensPerSec`.
   - **In-memory Orbit runtime awareness**: injects a tiny `[Orbit runtime]` system/first-turn note in memory (never written to `~/.claude`, `~/.gemini`, or `~/.codex` on disk) so agents know about Orbit client commands.
4. **Sessions, Directory Switching & Version Info**:
   - Manual session renaming (`session:rename`, `/rename <title>`, Drawer & Topbar inline edit) persists `customTitle: true` in `~/.agy-pocket/sessions.json` and suppresses first-prompt auto-titling.
   - Working directory switching (`fs:list_dirs`, `session:set_cwd`, `/cd <path>`, `/workspace`, `/pwd`, Drawer folder browser) updates active session `cwd` cleanly and persists recent directories.
   - Non-blocking async CLI version probing (`bridge:hello` + `bridge:versions` + `versions:refresh`) reports Orbit app, bridge, Termux, agent CLIs, and `micro` versions in Settings.
5. **Multi-location Cloud Conversations & Multi-target Config Sync**:
   - Cloud Conversations support multiple Git locations (`~/.orbit-cloud` primary + `~/.orbit-cloud-locations/<id>` or custom local paths) with in-app repo initialization (`cloud:init`) and per-location sync/save/load (`cloud:sync|status|list|save|load`).
   - Agent Config Git Sync supports configurable `baseAgent` (`claude` | `gemini` | `codex`) and optional per-agent branches, renaming forked instructions to each agent's canonical filename (`CLAUDE.md` / `GEMINI.md` / `AGENTS.md`) and skipping disabled or absent directories cleanly.
   - Automatic serialized background sync runs on startup (~2.5s), every 5 minutes, and debounced ~25s after turns.
6. **Raw TUI, Terminal Editor (`xterm.js`) & Side-by-Side Visual Editor**:
   - `/ws/tui?backend=agy|claude|codex` or `cmd=editor&file=...&editor=...`: `pty-helper.py` spawns the CLI or Termux editor (`$VISUAL`→`$EDITOR`→`git core.editor`→`micro`/`nano`/`nvim`/`vim`/`vi`, configurable in Settings). `TuiView.tsx` renders with `@xterm/xterm` + `@xterm/addon-fit` and a composer-style bottom input bar (hidden when `Kbd` direct-keyboard mode is ON).
   - `VisualEditorView.tsx`: side-by-side GUI code editor (`file:read` / `file:write` over bridge WS) with line numbers, syntax highlighting, undo/redo, wrap toggle, `Ctrl+S` save, and a 1-tap `Visual | TUI` switcher (host slot for `v1.0.0`'s ported `micro` WASM GUI engine).
7. **ToS-safe local usage metering**: Local transcript `.jsonl` scanner (`scanAgyTranscripts`, `scanClaudeTranscripts`). For `agy`, displays actual measured local 5h/7d token totals rather than fabricated quota `%`; for `claude`, marks local transcript estimates with `~`.
8. **In-app maintenance & auto-update**: `bridge:restart`, `bridge:run_setup`, `bridge:update_files` (pushes APK-bundled `assets/bridge/*` to `~/.agy-pocket/bridge-update` and runs `termux-setup.sh` automatically on app update), `setup:install_agy`, `setup:install_claude`, and `setup:install_codex`.

## Key decisions

- **Zero native Node addons in `bridge/`**: Termux doesn't need `clang`/`node-gyp` to install `bridge/`; PTY support uses Python 3's stdlib `pty` module.
- **Keep `applicationId = "com.agypocket.app"`** after renaming app label to **Orbit** so `adb install -r` upgrades in place without losing `localStorage` settings.
- **Per-agent usage isolation**: `usageByBackend` tracks token/context/cost/tok-per-sec usage separately per backend.
- **Agent registry (`web/src/agents.tsx`)**: one entry per agent (`agy`, `claude`, `codex`, `local`, all `implemented: true`). `local` has `pcOnly: true` and `hasLaunchPhase: true`.
- **Config-gated Chezmoi**: Chezmoi theme is hidden unless `enableChezmoiTheme: true` in `~/.config/agy-pocket/config.json`, while `Custom`, `Slate`, and `Black Hole` remain available for every user.
- **Per-agent colour identity**: `<html data-agent="agy|claude|codex|local">` swaps the `--agent-*` ramp so the whole UI shows which agent is active. Elements that must show a *specific* agent (drawer tiles, session tags, past messages) use `tile-*`/`agent-*`/`tag-*` classes that re-declare the ramp; derived vars (`--agent-grad`, `--fill-grad`, `--agent-soft`) must be re-declared in the same selector list or they resolve to the root agent's colours.

## Known gotchas

- Never write `*/` inside a CSS comment (e.g. `.tile-*/`): it closes the comment and silently drops the token block.
- **Google Play Termux** (`googleplay.*`) strips `RunCommandService` and uses dead/old mirrors without `glibc-repo`. Use **F-Droid or GitHub Releases Termux** for both `RUN_COMMAND` auto-start and `pkg install glibc-repo` (needed by `wallentx/antigravity-cli-termux` for the 39-bit VA / glibc loader).
- **Do not use `pacman` on apt-based Termux** — it fails with `database is incorrect version`. Use `pkg install glibc-repo && pkg update && pkg install glibc glibc-runner`.
- `npm install` / `vite build` / `adb` / `git` on Windows need `BypassSandbox: true` when accessing network, USB/ADB daemon, or directories created outside the sandbox.
