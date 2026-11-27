# Orbit

A mobile-first Android & Web client + lightweight bridge for **Antigravity (`agy`)**, **Claude Code (`claude`)**, **OpenAI Codex (`codex`)**, and **PC-only Local LLMs** (`Ollama` / `coder`). Also pairs with **Orbit Deck** (companion desktop TUI — *not publicly released yet*).

## Highlights

- **Multi-agent workspace**: Switch between Antigravity, Claude Code, OpenAI Codex, and (when connected to a PC bridge) your Local LLM (`Ollama` / `coder`) with distinct visual themes and real-time streaming.
- **Any-to-any connections**:
  - **Phone ↔ Local Termux** (`127.0.0.1:8787`)
  - **Phone ↔ PC** over LAN or Tailscale using the included PC bridge (`bridge/start-pc.ps1` / `node server.mjs --lan`) or the companion **Orbit Deck** desktop TUI *(not publicly released yet)*
  - **Phone ↔ Phone** (`~/.agy-pocket/start-bridge.sh --lan` or one-tap **Enable LAN hosting** in Settings)
  - **PC ↔ PC** (add multiple PC bridge peers in Settings, or via Orbit Deck once released)
- **Claude Remote Control (`claude rc`)**: Start or stop `claude remote-control` on a supported PC bridge. To join an existing session, paste its Claude Code link in Settings → Bridges or run `/rc <link>` in Orbit. The session opens in Claude Code on the web.
- **In-app Auth**: Sign in to agent CLIs (`agy`, `claude`, `codex`) and pair devices with `orbit://pair?...` links directly inside Settings.
- **Global Cloud Conversations**: Optionally sync conversations across your devices via your own private Git repository (`~/.orbit-cloud/conversations/*.json`).
- **Interactive files, Visual Editor & TUI Editor**: Tap files produced or edited by agents to see `+N/-M` diff summaries, open them in your default Android/desktop app, edit them in the built-in **Visual GUI editor** (line numbers, syntax highlighting, undo/redo, wrap, `Ctrl+S`), or switch 1-tap side-by-side to the real **`xterm.js` Terminal Editor** (`$VISUAL` / `$EDITOR` / `micro` / `nano` / `nvim`) selectable in Settings.
- **Rich Themes**: Orbit (Dark), Light, **Aurora Light** (vibrant colored light theme), **Slate** (neutral dark gray), and a **Custom** theme editable right in Settings. (Chezmoi palette integration is opt-in via host config.)

## Android Prerequisites (Important)

Running Orbit locally on Android requires:

1. **Termux from F-Droid** (or [Termux GitHub Releases](https://github.com/termux/termux-app/releases)) — **do not install Termux from Google Play** (the Play Store build is outdated and breaks `pkg`, glibc, and `RUN_COMMAND`).
2. **Termux command access** — grant Orbit the *Run commands in Termux* permission when Android prompts. The first-time setup in Orbit provides a command to enable `allow-external-apps` in Termux.
3. **Optional shared storage access** — run `termux-setup-storage` in Termux and grant storage permission if you want agents to work with shared files.

> **Automatic bridge updates:** Orbit bundles the matching `bridge/` scripts inside the Android APK. After initial setup, whenever you update Orbit to a newer version, it automatically syncs the updated bridge files into Termux and restarts `termux-setup.sh` for you.

## Quick Start

### 1. Run the PC Bridge (Windows / Linux / macOS)

```powershell
# Windows PowerShell
cd bridge
.\start-pc.ps1
```

```bash
# Linux / macOS
cd bridge
npm install --omit=dev
node server.mjs --lan --port 8787 --token your-secret-token
```

Open the printed URL in your browser or add it as a PC peer in the Orbit Android app.

### 2. Run on Android (Termux + Orbit APK)

1. Install **Termux** from F-Droid or GitHub Releases and open it once.
2. Build and install the Android APK:
   ```powershell
   powershell -ExecutionPolicy Bypass -File android/build-apk.ps1 -Install
   ```
3. Open Orbit, grant the Termux command permission, and select the phone connection. Copy the setup command from Orbit's chat screen, run it in Termux, then return to Orbit and tap **Set up Termux**. When setup finishes, return to Orbit and tap **Retry**.

To let another phone or PC connect to this phone, run `~/.agy-pocket/start-bridge.sh --lan` in Termux.

### 3. Build the Web UI

```bash
cd web
npm install
npm run build
```

## Themes & Customisation

- **Built-in**: `Orbit (Dark)`, `Light`, `Aurora Light`, `Slate`, and `Custom` (live color pickers in Settings).
- **Optional Chezmoi integration**: Disabled by default for clean out-of-the-box installs. To enable it on a machine with `~/.config/agy-pocket/theme.css`, create `~/.config/agy-pocket/config.json`:
  ```json
  { "enableChezmoiTheme": true }
  ```

## Legal, License & Third-Party Notice

- **License**: Released under the [MIT License](LICENSE).
- **Bring Your Own CLIs & Accounts**: Orbit does **not** bundle, redistribute, or proxy proprietary AI binaries, API keys, or OAuth credentials. You install and authenticate official CLIs (`agy`, `claude`, `codex`, `ollama`) locally on your own devices under each provider's respective Terms of Service.
- **Local-only Usage Estimation**: Rolling 5h/7d usage meters are computed strictly from local transcript files on your own machine—no undocumented third-party OAuth endpoints are queried.
- **Trademarks**: Google Antigravity, Anthropic Claude / Claude Code, OpenAI Codex, and Ollama are trademarks of their respective owners. Orbit is an independent open-source project and is not affiliated with or endorsed by them.
