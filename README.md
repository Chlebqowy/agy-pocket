# Orbit

> [!NOTE]
> This project is **mostly vibe-coded** with AI coding agents, even where individual git commits do not have agents explicitly marked in the commit trailers.
> Not all of the code has been read by a human but the app is actively used and tested

A mobile-first Android client (native Rust/egui + legacy WebView) and lightweight zero-native-dep bridge for **Antigravity (`agy`)**, **Claude Code (`claude`)**, **OpenAI Codex (`codex`)**, and **PC-only Local LLMs** (`Ollama` / `coder`). Also pairs with **Orbit Deck** (companion desktop TUI — *not publicly released yet*).

## Screenshots

| Orbit (Dark) · Antigravity (Chat) | Black Hole · Codex (Editor / micro) | Aurora Light · Claude (Home) | Slate · Local (Shell Terminal) |
| :---: | :---: | :---: | :---: |
| ![Orbit Dark Chat with Antigravity](docs/screenshots/orbit-agy.png) | ![Black Hole micro Editor with Codex](docs/screenshots/black-hole-codex.png) | ![Aurora Light Home with Claude Code](docs/screenshots/aurora-claude.png) | ![Slate Shell Terminal with Local LLM](docs/screenshots/slate-local.png) |

## Highlights

- **Multi-agent workspace**: Switch between **Antigravity**, **Claude Code**, **OpenAI Codex**, and (when connected to a PC bridge) **Local LLM** (`Ollama` / `coder`) with live OKLCH palette transitions, per-agent 3D planetary home scenes, and real-time streaming.
- **Orbit Native (Rust + egui on GPU)**: Native Android app (`com.orbit.app`) drawn by `egui` 0.37 (`eframe` + `GameActivity` + GLES `glow`) at 60 fps with native Android `EditText` overlays for system-native text editing, selection handles, magnifier, and IME support.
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

## Design System & Visual Specification

Orbit uses a unified **"deep space" glass & nebula** design language shared 1:1 between the web reference (`web/src/theme.css`, `web/src/styles.css`) and Orbit Native (`android-egui/src/{theme,fonts,fx,planet}.rs`), where `1 CSS px = 1 egui point`.

### 1. Typography

- **Default bundled families** (SIL OFL 1.1; switchable to platform `Roboto` / `DroidSansMono` via **Settings → Look → Font → System**):
  - `--font-sans`: **Inter** (weights `400`, `600`; CSS Font Matching maps `500 → 400`, `700 → 600`)
  - `--font-display`: **Space Grotesk** (weights `500`, `700`; maps `400 → 500`, `600 → 700`)
  - `--font-mono`: **JetBrains Mono** (weights `400`, `700`) + **Symbols Nerd Font Mono** (terminal/capsule glyphs)
  - **Emoji fallback**: **Noto Emoji** across proportional and monospace families
- **Type scale & line heights** (scaled by Android's system `fontScale`):

| Token / Role | Size | Family | Weight | Line Height / Tracking |
| :--- | :--- | :--- | :--- | :--- |
| `--text-xs` (chips, pills, tool cards, code blocks, captions) | `12 px` | Sans / Mono | `400` / `600` | `1.45`–`1.6` |
| `--text-sm` (body copy, bubbles, composer input, menu items) | `14 px` | Sans | `400` / `500` / `600` | `1.5` (composer `1.45`) |
| `--text-md` (top bar title, permission title, `.md-h3`) | `16 px` | Display / Sans | `700` / `600` | `-0.01 em` |
| `--text-lg` (brand title, modal sheet title, loading title) | `20 px` | Display | `700` | `-0.02 em` (brand) |
| `--text-xl` (home hero agent title) | `26 px` | Display | `700` | `1.15`, `-0.01 em` |
| Uppercase section & card headers (`.section-label`, `.permission-head`) | `12 px` | Display | `700` | `+0.06 em` |
| Compact metadata (timestamps, paths, `.md-code-lang`, `.tool-detail-label`) | `11 px` | Sans / Mono | `400` / `600` / `700` | `+0.06 em` on labels |
| Visual editor & terminal surface | `13 px` | Mono | `400` / `700` | `1.55` |

### 2. Spacing, Radii & Layout Geometry

- **Spacing scale (`--space-1`..`--space-7`)**: `4 px`, `8 px`, `12 px`, `16 px`, `24 px`, `32 px`, `48 px`
- **Corner radii**:
  - `--radius-sm` (buttons, tool cards, inputs, code pre): `8 px`
  - `--radius-md` (cards, code blocks, permission cards, popups): `14 px`
  - `--radius-pill` (chips, pills, suggestion cards): `16 px` (full capsule `height / 2` on single-line pills)
  - Composer container: `20 px`; Modal bottom sheet top corners: `22 px 22 px 0 0`
  - User message bubble (`.bubble`): `18 px 18 px 6 px 18 px` (max width `88%`, `12 px × 16 px` padding)
- **Control & layout metrics**:
  - Standard touch target (`--control-h`): `44 px`; compact control (`--control-h-compact`): `36 px`; composer meta pill: `30 px`
  - Chat/composer max centered column: `820 px`; navigation drawer width: `304 px`
  - Assistant message thread: `28 px` circular avatar + `2 px` vertical `--agent-line` rail (`13 px` inset, `12 px` body padding); `24 px` gap between messages
  - Tool cards: `1 px` `--border`, `3 px` left category strip, `28 × 28 px` tinted icon badge, `44 px` header height
  - Code blocks: `30 px` header with 3 macOS-style window dots (`#ef6b5f`, `#f0b54a`, `#5ad08a`, `8 px` diameter, `13 px` step) + lowercase language tag (`58 px` inset) + right-aligned `Copy` button

### 3. Color System (Themes, Per-Agent Ramps & Semantic Tones)

Ten animated core tokens (`--agent-1..3`, `--agent-ink`, `--fill-1..3`, `--bg-1..3`) spring smoothly in **OKLCH** color space whenever switching agents or Phone ↔ PC links (retargetable mid-flight with preserved velocity and zero cooldown; instant snap in **Fast** mode).

- **Per-agent identity ramps** (`agent-1`, `agent-2`, `agent-3` / `agent-ink` / `fill-1..3`):
  - **Antigravity (`agy`)**: `#36bdd8` → `#2887ed` → `#6b5cff` (ink `#7fd6ee` dark / `#0c5d99` Aurora)
  - **Claude Code (`claude`)**: `#f0a35e` → `#ed7665` → `#d179ca` (ink `#f6a98f` dark / `#9e3522` Aurora)
  - **Codex (`codex`)**: `#c084fc` → `#d946ef` → `#f43f5e` (ink `#e879f9` dark / `#7d158a` Aurora)
  - **Local LLM (`local`)**: `#5eead4` → `#10b981` → `#0ea5e9` (ink `#6ee7b7` dark / `#08684d` Aurora)
- **Built-in themes**:
  - **Orbit (`dark`)**: Deep-space nebula backdrops (`#0c1a3e / #07303f / #221358` for agy; shifted per agent), text `#e6ebff`, secondary `#bcc4e4`, muted `#9099c0`
  - **Black Hole (`black-hole`)**: True `#000000` OLED backdrop with high-contrast glass surfaces
  - **Starlight (`light`)**: Soft airy light nebula (`#ddf1fb / #e6e7ff / #f1e3fb`), ink `#161a33`
  - **Aurora Light (`light-color`)**: Saturated pastel aurora (`#b9e6ff / #c9d4ff / #e3c9ff`, warm peach-rose `#ffd8b8 / #ffc7dc / #e5c9ff` for Claude), Local base palette when Agent Colours is off
  - **Slate (`slate`)**: Neutral low-chroma dark gray (`#1c2026 / #20242c / #242832`)
  - **Custom (`custom`)**: User-editable `--custom-bg` (`#32303c`), `--custom-surface` (`#423f50`), `--custom-accent` (`#a855f7`), `--custom-text` (`#f3effa`)
  - **Chezmoi (`chezmoi`)**: Config-gated host palette integration
- **Tool category tones (dark)**: Read `#4fc8e8 → #5a9dff`, Edit `#f0b54a → #f08a5a`, Exec `#5ad08a → #3cc7b8`, Search `#b08cff → #e27ad8`, Web `#6aa5ff → #8f7dff`, Other `#9aa6d8 → #b59ad8`
- **Status semantics**: Success `#5ad08a`, Info `#36bdd8`, Warning `#f0b54a`, Danger `#ef7b6b`

### 4. Motion, Effects & 3D Planets

- **Easing & presence**:
  - Standard micro-interaction (`--ease`): `180 ms cubic-bezier(0.2, 0.7, 0.2, 1)`
  - Floating enter (`float-in`): `260 ms cubic-bezier(0.22, 1.12, 0.36, 1)`; exit: `200 ms` opacity + `220 ms` `18 px` sink (`scale 0.985`)
  - Modal sheet exit: `36 px` sink; Scrim fade: `220 ms ease-out`
- **Ambient GPU effects (Full mode)**:
  - Nebula backdrop texture (`1 texel / 8 pt` rendered in `orbit-core::fx` + GPU upscaled), 8-dot tiled starfield, and orbital horizon arc
  - Drifting glass blobs (`menu-blob-drift` `12 s / 13 s`), prism scan line (`prism-scan` `4.5 s` on `.slash-menu` & modal sheet headers), busy ribbons (`fx-sway` `7 s`), flowing accent edges (`fx-slide` `2.4 s` on top bar, drawer, and composer ring), pill hover/tap glint (`520 ms`), and `1.5 px` gradient border on permission cards & toasts
  - **3D Planetary Orbit Scene**: `perspective: 460 px`, `168 px` hero / `118 px` loading, per-agent tilted rings + two billboarded 3D moons (`11 s` forward, `7.5 s` reverse) depth-sorted in front of and behind the shaded sphere
- **Fast mode**: Drops backdrop blur, parks decorative loops on frame 0 (planet held at `38° / 214°`), snaps agent/link colors instantly, and keeps functional status indicators (`dot-pulse` `1.2 s`, `typing-dots` `1.1 s`, `launch-ring` `1.4 s`, `spinner` `0.8 s`) active.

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

Add the printed URL as a PC peer in the Orbit Android app (or scan the QR code from Settings → Bridges).

### 2. Build & Install on Android (Termux + Orbit APK)

1. Install **Termux** from F-Droid or GitHub Releases and open it once.
2. Build and install both APKs (`app-web-debug.apk` and `app-native-debug.apk`):
   ```powershell
   powershell -ExecutionPolicy Bypass -File android/build-apk.ps1 -Install
   ```
3. Open Orbit, grant the Termux command permission, and select the phone connection. Copy the setup command from Orbit's chat screen, run it in Termux, then return to Orbit and tap **Set up Termux**. When setup finishes, return to Orbit and tap **Retry**.

To let another phone or PC connect to this phone, run `~/.agy-pocket/start-bridge.sh --lan` in Termux.

### 3. Run Orbit Native on Desktop / Render Screenshots

```powershell
cd android-egui
cargo test
cargo run
cargo run --example screenshot -- --hash "state=populated&agent=agy&theme=dark" --size 412x915 --scale 2 --out shots/preview.png
```

## Themes & Customisation

- **Built-in**: `Orbit (Dark)`, `Black Hole`, `Starlight (Light)`, `Aurora Light`, `Slate`, and `Custom` (live hex color pickers in Settings → Look).
- **Optional Chezmoi integration**: Disabled by default for clean out-of-the-box installs. To enable it on a machine with `~/.config/agy-pocket/theme.css`, create `~/.config/agy-pocket/config.json`:
  ```json
  { "enableChezmoiTheme": true }
  ```

## Legal, License & Third-Party Notice

- **License**: Released under the [MIT License](LICENSE). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for bundled fonts and third-party libraries.
- **Bring Your Own CLIs & Accounts**: Orbit does **not** bundle, redistribute, or proxy proprietary AI binaries, API keys, or OAuth credentials. You install and authenticate official CLIs (`agy`, `claude`, `codex`, `ollama`) locally on your own devices under each provider's respective Terms of Service.
- **Local-only Usage Estimation**: Rolling 5h/7d usage meters are computed strictly from local transcript files on your own machine—no undocumented third-party OAuth endpoints are queried.
- **Trademarks**: Google Antigravity, Anthropic Claude / Claude Code, OpenAI Codex, and Ollama are trademarks of their respective owners. Orbit is an independent open-source project and is not affiliated with or endorsed by them.
