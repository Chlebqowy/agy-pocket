# Orbit (`agy-pocket`) Architecture

Mobile-first Android client + Termux/PC bridge for **Google Antigravity CLI (`agy`)**, **Claude Code CLI (`claude`)**, **OpenAI Codex CLI (`codex`)**, and PC-only **Local LLMs** (`Ollama` / `coder`).

## How to build / run / test

- **Web UI** (`web/`): ensure Node.js is on `PATH` (e.g. `%APPDATA%\fnm\aliases\default` on Windows), then `npm install && npm run build`. Dev server: `npm run dev`.
- **Bridge** (`bridge/`): `npm install && node server.mjs` (or `./start-pc.ps1` on Windows PC, `bash termux-setup.sh` in Android Termux).
- **micro engine** (`micro-wasm/`): Go → WebAssembly build of micro's syntax highlighter. `powershell -File micro-wasm/build.ps1` (Go at `%LOCALAPPDATA%\go\bin`) writes `web/public/micro/{micro.wasm,wasm_exec.js}` (committed, so web/APK builds don't need Go) and runs `micro-wasm/test/smoke.mjs`.
- **Android APK** (`android/`): run `powershell -ExecutionPolicy Bypass -File android/build-apk.ps1` (pass `-Install` to sideload via `adb`). Uses user-scope Android SDK (`%LOCALAPPDATA%\Android\Sdk`) and Gradle 8.11.1 (`%LOCALAPPDATA%\gradle-8.11.1`).

## Directory map

- `bridge/` — Zero-native-dep Node.js HTTP + WebSocket bridge (`server.mjs`), Linux/Termux stdlib PTY helper (`pty-helper.py`), Termux setup script (`termux-setup.sh`), one-tap installers (`install-agy.sh`, `install-claude.sh`, `install-codex.sh`), and Windows PC launcher (`start-pc.ps1`).
- `web/` — React + TypeScript + Vite mobile-first UI, "deep space" theme: nebula/starfield backdrop, glass surfaces, bundled Inter + Space Grotesk + JetBrains Mono (`@fontsource`) with a `Default | System` font toggle (`data-font`). Tokens in `src/theme.css` supporting **Orbit (`dark`)**, **Black Hole (`black-hole`, OLED black)**, **Starlight (`light`)**, **Aurora Light (`light-color`)**, **Slate (`slate`, dark gray)**, **Custom (`custom`, mid-gray & purple default, user-editable palette)**, and config-gated **Chezmoi (`chezmoi`, only visible when `enableChezmoiTheme: true` in `~/.config/agy-pocket/config.json` and served at `/chezmoi-theme.css`)**. Demo states: `#state=populated|empty|permission|tui|visual|launching|error|loading` plus `&agent=claude|codex|local`, `&open=drawer|settings`, `&theme=dark|black-hole|light|light-color|slate|custom|chezmoi`, `&font=default|system`, `&unavailable=codex`.
- `micro-wasm/` — `pkg/highlight` verbatim from micro v2.0.15 (MIT) + all built-in `runtime/syntax/*.yaml`, and `main.go`: a line buffer implementing `highlight.LineStates` (incremental re-highlight), filetype detection (filename → header → signature, like micro's `UpdateRules`), coalescing undo/redo, find, bracket match. Exposed as global `OrbitMicro`; `web/src/micro.ts` loads and wraps it.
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
   - Working directory switching (`fs:list_dirs`, `session:set_cwd`, `/cd <path>`, `/workspace`, `/pwd`, workspace bar picker above the chat) updates active session `cwd` cleanly and persists recent directories.
   - Non-blocking async CLI version probing (`bridge:hello` + `bridge:versions` + `versions:refresh`) reports Orbit app, bridge, Termux, agent CLIs, and `micro` versions in Settings.
5. **Multi-location Cloud Conversations & Multi-target Config Sync**:
   - Cloud Conversations support multiple Git locations (`~/.orbit-cloud` primary + `~/.orbit-cloud-locations/<id>` or custom local paths) with in-app repo initialization (`cloud:init`) and per-location sync/save/load (`cloud:sync|status|list|save|load`).
   - Agent Config Git Sync supports configurable `baseAgent` (`claude` | `gemini` | `codex`) and optional per-agent branches, renaming forked instructions to each agent's canonical filename (`CLAUDE.md` / `GEMINI.md` / `AGENTS.md`) and skipping disabled or absent directories cleanly.
   - Automatic serialized background sync runs on startup (~2.5s), every 5 minutes, and debounced ~25s after turns.
6. **Tabs: Chat · TUI · Editor · Shell** (`ViewTab`, remembered in localStorage):
   - **Persistent PTYs** (`/ws/tui`): one per key — `tui:<backend>` (agent CLI), `editor` (`cmd=editor&file=`, `$VISUAL`→`$EDITOR`→`git core.editor`→micro/nano/vim), `shell` (`cmd=shell`, login shell). They survive WebSocket closes (tab switches), replay ~256 KB of output on re-attach, die after 30 min with nobody attached; `fresh=1` restarts. The client keeps one PTY socket (`BridgeClient.connectTui(PtySpec)`); `TuiView.tsx` (`kind: agent|editor|shell`, xterm.js) renders whichever tab is visible.
   - **Editor tab**: `EditorHome` (shared `PathBrowser` file picker, `fs:list_dirs includeFiles`, "From phone") or `VisualEditorView` on the micro engine (highlighting for every micro filetype, micro undo history, find). The editor stays mounted across tab switches so unsaved edits survive; `Visual | Terminal` switches to the PTY editor for bridge files.
   - **Android files**: `MainActivity` accepts VIEW/EDIT/SEND for text/code MIME types (+octet-stream; binaries refused), hands `{uri,name,text,writable}` to `window.__orbitOpenFile` (or `takePendingFile()` on cold start); Save writes back with `writeContentUri`; `pickFile()` uses the system picker (persisted write grant).
7. **Usage & limits (same shape for every agent)**: `scanUsageLimits()` → `{pct5h, pct7d, exact, resets5hAt, resets7dAt, limitHit, limitResetsAt, limitMessage}` per backend. Exact values come only from what each CLI reports locally: Claude's stream-json `rate_limit_event` (utilization, resetsAt), Codex's `~/.codex/sessions` rollout `rate_limits`; agy has no quota API, so its % is a transcript estimate marked `~`. Limit errors from any backend are recognised in one place (`sendPrompt` → `noteLimitError`, reset time parsed from the message). Sessions keep running conversation totals (`addTurnUsage`; agy from its per-session transcript). `web/src/usage.ts` turns this into the composer pill, tooltip, and the ≥90% warning / limit-reached notice with reset time.
8. **Agent CLI health, models & auth**: availability is probed async (`probeAgentCli`: missing / broken / slow; a slow phone start counts as installed) and cached; the connection handler never spawns CLIs synchronously. Claude's model list comes from Claude Code itself (stream-json `initialize` control request → `models`) merged with explicit IDs (Opus/Sonnet/Haiku 5.5, Fable 5.2); the model menu also takes any custom ID. Auth runs the CLI login in a 4000-column PTY (URLs never wrap), classifies links as `auto` (localhost callback) or `manual` (code paste), and opens them via `AndroidBridge.openUrl`. `~/.agy-pocket/logs/bridge.log` (Settings → Diagnostics) records probes, installs, logins, crashes.
9. **In-app maintenance & auto-update**: `bridge:restart`, `bridge:run_setup`, `bridge:update_files` (pushes APK-bundled `assets/bridge/*` to `~/.agy-pocket/bridge-update` and runs `termux-setup.sh` automatically on app update), `setup:install_agy`, `setup:install_claude`, and `setup:install_codex`.

## Key decisions

- **Popups share one look + motion**: `.slash-menu`, `.modal-sheet`, `.workspace-popover` (blob glass + prism line), rise/fade in via `float-in`, sink/fade out via `usePresence` + `[data-presence='exit']` (uses `translate`/`scale` properties so it composes with `transform`-positioned toasts). Settings scrolls its backdrop, not itself, so its frame/background span the whole menu.
- **Shift fades**: `--agent-*`, `--fill-*`, `--bg-*` are `@property` colors with a `:root` transition, so agent switches fade like the Phone↔PC hue shift, and back-to-back switches of either kind retarget instead of snapping.
- **Termux Claude stays pinned**: `install-claude.sh --harden` (run by `termux-setup.sh`) sets `DISABLE_AUTOUPDATER` in `$PREFIX/etc/profile.d` + `~/.profile` + `~/.bashrc` and `autoUpdates:false` in `~/.claude.json`; Termux login shells skip `.bashrc`, and an auto-update to the native-only release is what used to "break" Claude.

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
