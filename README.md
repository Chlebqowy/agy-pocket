# Orbit

A mobile-first Android & Web client + lightweight bridge for **Antigravity (`agy`)**, **Claude Code (`claude`)**, **OpenAI Codex (`codex`)**, and **PC-only Local LLMs** (`Ollama` / `coder`). Also pairs with **Orbit Deck** (companion desktop TUI — *not publicly released yet*).

## Highlights

- **Multi-agent workspace**: Switch between Antigravity, Claude Code, OpenAI Codex, and (when connected to a PC bridge) your Local LLM (`Ollama` / `coder`) with distinct visual themes and real-time streaming.
- **Any-to-any connections**:
  - **Phone ↔ Local Termux** (`127.0.0.1:8787`)
  - **Phone ↔ PC** over LAN or Tailscale using the included PC bridge (`bridge/start-pc.ps1` / `node server.mjs --lan`) or the companion **Orbit Deck** desktop TUI *(not publicly released yet)*
  - **Phone ↔ Phone** (`~/.agy-pocket/start-bridge.sh --lan` or one-tap **Enable LAN hosting** in Settings)
  - **PC ↔ PC** (add multiple PC bridge peers in Settings, or via Orbit Deck once released)
- **Claude Remote Control (`claude rc`)**: Start/stop official `claude remote-control` sessions on your PC bridge right from Orbit Settings or `/rc`.
- **In-app Auth**: Sign in to agent CLIs (`agy`, `claude`, `codex`) and pair devices with `orbit://pair?...` links directly inside Settings.
- **Global Cloud Conversations**: Optionally sync conversations across your devices via your own private Git repository (`~/.orbit-cloud/conversations/*.json`).
- **Interactive files & Terminal Editor**: Tap files produced or edited by agents to see `+N/-M` diff summaries, open them in your default Android/desktop app, or edit them in your Termux default editor (`$VISUAL` / `$EDITOR` / `micro` / `nano`) with a matching bottom composer input (toggleable via `Kbd` for direct keystrokes).
- **Rich Themes**: Orbit (Dark), Light, **Aurora Light** (vibrant colored light theme), **Slate** (neutral dark gray), and a **Custom** theme editable right in Settings. (Chezmoi palette integration is opt-in via host config.)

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

1. Install **Termux** from F-Droid or GitHub Releases (not Google Play).
2. Copy `bridge/` to your phone and run:
   ```bash
   bash termux-setup.sh
   ```
   To let another phone or PC connect to this phone (**Phone ↔ Phone**):
   ```bash
   ~/.agy-pocket/start-bridge.sh --lan
   ```
3. Build & install the Android APK:
   ```powershell
   powershell -ExecutionPolicy Bypass -File android/build-apk.ps1 -Install
   ```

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
