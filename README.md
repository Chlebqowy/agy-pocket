# Orbit

Website and APK download: **https://chlebqowy.github.io/orbit/**

> [!NOTE]
> This project is **mostly vibe-coded** with AI coding agents, even where individual git commits do not have agents explicitly marked in the commit trailers.
> Not all of the code has been read by a human but the app is actively used and tested

A mobile-first Android client (native Rust/egui + legacy WebView) and lightweight zero-native-dep bridge for **Antigravity (`agy`)**, **Claude Code (`claude`)**, **OpenAI Codex (`codex`)**, and **PC-only Local LLMs** (`Ollama` / `coder`). Also pairs with **Orbit Deck** (companion desktop TUI — *not publicly released yet*).

## Screenshots

| Orbit (Dark) · Antigravity (Chat) | Black Hole · Codex (Editor / micro) | Aurora Light · Claude (Home) | Slate · Local (Shell Terminal) |
| :---: | :---: | :---: | :---: |
| ![Orbit Dark Chat with Antigravity](docs/screenshots/orbit-agy.png) | ![Black Hole micro Editor with Codex](docs/screenshots/black-hole-codex.png) | ![Aurora Light Home with Claude Code](docs/screenshots/aurora-claude.png) | ![Slate Shell Terminal with Local LLM](docs/screenshots/slate-local.png) |

## Highlights

- **Highly integrated enviroment**: AI chat, file manager, code editor and terminal emulator, all in one app with a consistent visual style.
- **Multi-agent workspace**: Switch between **Antigravity**, **Claude Code**, **OpenAI Codex**, and (when connected to a PC bridge) **Local LLM** (`Ollama` / `coder`) with live OKLCH palette transitions, per-agent 3D planetary home scenes, and real-time streaming.
- **Orbit Native (Rust + egui on GPU)**: Native Android app (`io.github.chlebqowy.orbit`) drawn by `egui` 0.37 (`eframe` + `GameActivity` + GLES `glow`) at 60 fps with native Android `EditText` overlays for system-native text editing, selection handles, magnifier, and IME support.
- **Any-to-any connections**:
  - **Phone ↔ Local Termux** (`127.0.0.1:8787`)
  - **Phone ↔ PC** over LAN or Tailscale using the included PC bridge (`bridge/start-pc.ps1` / `node server.mjs --lan`)
  - **Phone ↔ Phone** (`~/.agy-pocket/start-bridge.sh --lan` or one-tap **Enable LAN hosting** + QR pairing in Settings)
  - **PC ↔ PC** (multiple peer targets with Bearer token auth)
- **Native Chat · Files · Editor · Shell tabs**:
  - **Chat**: Markdown with syntax-highlighted fenced code blocks, collapsible thinking blocks, categorized tool-call cards with nested sub-agents, plan step timelines, tool approvals & `AskUserQuestion` cards, slash commands, model/mode/effort pills, and rolling 5h/7d usage meters.
  - **Files**: Browse bridge files, open them in Editor, add file paths to the chat draft, and move files to the hidden `~/.orbit-trash` directory on the bridge host.
  - **Shell**: Persistent VT100 PTYs (`/ws/tui`) with theme- and agent-synced ANSI palettes, touch keys, and scrollback.
  - **Editor**: Visual GUI editor (monospace native editing, Undo/Redo, Find, Wrap, syntax preview) with 1-tap switching to the Terminal Editor (`micro` / `$VISUAL` / `$EDITOR`).
- **Claude Remote Control (`claude rc`)**: Start/stop `claude remote-control` on a supported PC bridge or join an existing session via `/rc <link>`.
- **Cloud Conversations & Config Sync**: Multi-location Git conversation sync (`~/.orbit-cloud`) and cross-agent instruction/config sync (`CLAUDE.md` / `GEMINI.md` / `AGENTS.md`).
- **Optional Termux Rice**: One-tap Starship capsule prompt, `ble.sh`, `fastfetch` greeting, `eza`/`bat`/`fzf` theme, and JetBrains Mono Nerd Font synced to your active Orbit theme and agent (with full backup & restore).

## Android Prerequisites (Important)

Running Orbit locally on Android requires:

1. **Termux from F-Droid** (or [Termux GitHub Releases](https://github.com/termux/termux-app/releases)) — **do not install Termux from Google Play** (the Play Store build is outdated and breaks `pkg`, glibc, and `RUN_COMMAND`).
2. **Termux command access** — grant Orbit the *Run commands in Termux* permission when Android prompts. The first-time setup in Orbit provides a command to enable `allow-external-apps` in Termux.
3. **Optional shared storage access** — run `termux-setup-storage` in Termux and grant storage permission if you want agents to work with shared files.

> **Automatic bridge updates:** Orbit bundles the matching `bridge/` scripts inside the Android APK. After initial setup, whenever you update Orbit to a newer version, it automatically syncs the updated bridge files into Termux and restarts `termux-setup.sh` for you.

## Building:

### Android
1. Install **Termux** from F-Droid or GitHub Releases and open it once.
2. Build and install both APKs (`app-web-debug.apk` and `app-native-debug.apk`):
   ```powershell
   powershell -ExecutionPolicy Bypass -File android/build-apk.ps1 -Install
   ```
3. Open Orbit, grant the Termux command permission, and select the phone connection. Copy the setup command from Orbit's chat screen, run it in Termux, then return to Orbit and tap **Set up Termux**. When setup finishes, return to Orbit and tap **Retry**.

If Android kills the phone bridge, Termux starts it again, and if the whole of Termux was closed, Orbit asks it to start the bridge while the app is open. After an unexpected drop Orbit shows which Android settings to change. The previous run's log is `~/.agy-pocket/bridge.log.old`. **Settings → Bridges** has shortcuts to the Android settings below.

The bridge holds Termux's wake lock while it runs, so agents keep working with the screen off (this uses more battery). If your phone still closes it, set Termux's battery usage to **Unrestricted**; some makers (OnePlus, Xiaomi, Samsung) also need background activity allowed, and Android 14+ has **Disable child process restrictions** in Developer options.

To let another phone or PC connect to this phone, run `~/.agy-pocket/start-bridge.sh --lan` in Termux.

### Desktop

```powershell
cd android-egui
cargo test
cargo run
cargo run --example screenshot -- --hash "state=populated&agent=agy&theme=dark" --size 412x915 --scale 2 --out shots/preview.png
```

## Version numbers

Orbit doesn't use SemVer. A version is `A.B.C+D`, and the number that changes tells you how big the release is:

| Part | Release contains |
|---|---|
| `A` | Major features, or a symbolic milestone once many features have piled up since the last one |
| `B` | Sizable features, not enough for `A` |
| `C` | A few small features |
| `+D` | Only small sets of fixes |

The biggest change in a release decides which part goes up, and the parts after it reset to zero. `A.B` is always written; a zero `C` or `D` is left out: `3.0`, `2.4`, `2.4+1`, `2.4.1`, `2.4.1+3`. Releases up to 2.2.1 were numbered before this scheme.

Compatibility has its own three numbers, separate from the version. Each goes up only when that compatibility breaks. They are shown under **Compatibility** at the bottom of Settings → About, and Orbit warns in the main view if the connected bridge or Acrux reports a different number.

| Compatibility | Raise it when | Defined in |
|---|---|---|
| Termux bridge | The app and Termux bridge compatibility breaks | `TERMUX_BRIDGE_COMPAT` in `android-egui/src/version.rs` and `bridge/server.mjs` |
| Regular bridge | The app and regular (PC / standalone) bridge compatibility breaks | `BRIDGE_COMPAT` in `android-egui/src/version.rs` and `bridge/server.mjs` |
| PC link (Acrux) | The PC/phone link compatibility breaks | `PEER_COMPAT` in `android-egui/src/version.rs` **and** in `src/lib.rs` of the Acrux repo (always the same number) |

## Bridge
The app can connect to a PC. You can either connect with the unreleased Sol app, with claude rc or like this

```powershell
# Windows PowerShell
cd bridge
.\start-pc.ps1
```

```bash
# Linux / macOS
cd bridge
npm install --omit=dev
token="$(openssl rand -hex 32)"
printf 'Pairing token: %s\n' "$token"
AGY_POCKET_TOKEN="$token" node server.mjs --lan --port 8787 --print-pairing
```

For the standalone bridge, paste the complete printed invitation in **Settings → Bridges** in Orbit Native. The invitation includes the HTTPS address, certificate fingerprint, and bearer token. For an active Orbit Deck chat, run the separate Deck `start-pc.ps1`, paste its invitation, and confirm the matching code on both devices.

Termux phone-to-phone sharing uses HTTPS on port `8788` by default. Open **Settings → Bridges**, enable LAN hosting, and share the new invitation. Its local connection stays on `127.0.0.1:8787`. Re-pair older HTTP peers and any peer whose host certificate changes.

For the legacy WebView, configure the Pocket bridge with `AGY_POCKET_TLS_CERT` and `AGY_POCKET_TLS_KEY` pointing to PEM files for a certificate trusted by Android. Use an HTTPS address that matches the certificate and the bearer token. Orbit Native can use the generated certificate directly through its fingerprint-bearing link.


## Themes & Customisation

- **Built-in**: `Orbit (Dark)`, `Black Hole`, `Starlight (Light)`, `Aurora Light`, `Slate`, and `Custom` (live hex color pickers in Settings → Look, including a full color scheme for each agent).
- **Optional Chezmoi integration**: Disabled by default for clean out-of-the-box installs. To enable it on a machine with `~/.config/agy-pocket/theme.css`, create `~/.config/agy-pocket/config.json`:
  ```json
  { "enableChezmoiTheme": true }
  ```

## Legal, License & Third-Party Notice

- **License**: Released under the [MIT License](LICENSE). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for bundled fonts and third-party libraries.
- **Bring Your Own CLIs & Accounts**: Orbit does **not** bundle, redistribute, or proxy proprietary AI binaries, API keys, or OAuth credentials. You install and authenticate official CLIs (`agy`, `claude`, `codex`, `ollama`) locally on your own devices under each provider's respective Terms of Service.
- **Local-only Usage Estimation**: Rolling 5h/7d usage meters are computed strictly from local transcript files on your own machine—no undocumented third-party OAuth endpoints are queried.
- **Trademarks**: Google Antigravity, Anthropic Claude / Claude Code, OpenAI Codex, and Ollama are trademarks of their respective owners. Orbit is an independent open-source project and is not affiliated with or endorsed by them.
