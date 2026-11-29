# Plan: Rust-drawn (egui) Android UI for Orbit, sharing code with Sol

Living checklist. **Read "How to use this file" first.** Global info is at the top; the
checklist is below it. When usage runs out, the next agent continues from the first
unchecked item: nothing else is needed.

## How to use this file (rules for every agent)

1. **Never redo an item marked `[x]`.** Its commit hash is next to it; trust it, build on it.
2. **Claim before you start:** change `[ ]` to `[~]` and append `(claimed <YYYY-MM-DD HH:MM>)`,
   commit + push that one-line change. A `[~]` older than 6 hours with no newer commit touching
   its area is abandoned: take it over (note that you did).
3. **Finish:** change `[~]` to `[x]`, append ` — <short commit hash>: <one-line result>` and
   commit the plan update **in the same commit as the code** (or right after), then push.
4. **Small commits** (user rule, `~/.claude/CLAUDE.md`): one commit per checklist item, each
   building and passing its check. Never batch several items.
5. **Learned something future agents need?** Add it under "Findings" (dated). Changed a
   decision? Edit "Decisions" and say why. Keep this file short; details go in code/ARCHITECTURE.md.
6. **Blocked on the user** (a decision, an install > 2 GB, unlocking the phone)? Mark the item
   `[?]` with the question, tell the user, and continue with the next unblocked item.
7. Before stopping with work unfinished, make sure the plan reflects reality (claims released
   or still accurate) and everything that works is committed and pushed.

## Goal

Replace the Android app's WebView UI (`web/`, React) with a native Rust UI drawn by **egui on
the GPU**, so colour changes (agent switch, Phone/PC shift) and animations cost nothing extra
(no CSS restyle/repaint; measured 100–150 ms per colour change in the WebView). Share as much
code as possible with **Sol** (`~/Projects/sol`, the egui desktop app that replaces Orbit Deck).
A thin Kotlin layer stays for Android-only things (Termux RUN_COMMAND, file intents, pickers).
Done = the APK opens straight into the egui UI with chat-tab parity, at 60 fps on the test
phone, and the web UI is no longer needed for chat. **It must look almost identical to the
web version** (same layout, colours, glass, blobs, ribbons, edges, typography): compare
side-by-side screenshots of the web UI (`npm run dev` / demo states) and the egui app.

## What the user said (verbatim where it matters)

- Chose option B: "I've got a lot of usage left, fuck it, do B. But make sure that other agents
  can easily carry on if the usage runs out."
- "Try to avoid writing future code in js"; the PWA / full web app "is not needed".
- Hue transition must be smooth, retargetable when switching agents again, **no cooldown**.
- Full / Fast effects modes (moving blobs etc. vs. none) must stay.
- Codex implements functional prototypes and code. Keep workflows, navigation, labels, feedback,
  and keyboard behavior consistent with original Orbit and Android. Claude owns the final
  visual consistency pass, including the finished Termux appearance.
- Commit often (one commit per finished item).
- Install tools freely, but **ask first** for anything over ~2 GB, admin, drivers (user CLAUDE.md).
- 2026-11-27: "you should reimplement the web background, the sol one is different as it's for
  PC and not for mobile" -> the backdrop is a port of the web one (`android-egui/src/backdrop.rs`),
  **not** Sol's `sky.rs`. "make it look almost identical to the web version at the end".
- "test it in stages": every item checks itself step by step: `cargo test` + clippy -> headless
  desktop screenshot (`cargo run --example screenshot`) -> `cargo ndk` build -> arm64 test phone.
  Run x86_64 Android tests only at major milestones. Release packaging still builds both ABIs.
- NDK lives on D: (user's choice), linked into the SDK.
- 2026-11-27: Android text fields must behave exactly like Android's ("the android menu with
  the copy button", "the regular selection with the extension bars", double-tap, cursor handle,
  "keyboard selection that works like almost everything else"). After rebuilding these in egui
  kept differing in details, the user asked: "why can't you just use regular android text
  boxes?" -> native `EditText` for all text input (Decisions). Sol (desktop) keeps egui
  `TextEdit`, whose keyboard selection already matches desktop conventions.
- Check input and feel on the **test phone** with Gboard and real touch.
- 2026-11-27: the egui app gets its own icon: the Orbit icon with **orange instead of blue**
  ("rust is orange").
- 2026-11-27: its launcher name is **"Orbit Native"** ("egui sounds too technical"); at 2.0
  it becomes the only app, named "Orbit".
- 2026-11-27: Orbit Native and the WebView app must not replace each other ("one can override
  the other in processes") -> **separate apps**: "rename it to com.orbit.app without the native
  part and keep the old one the same". Gradle flavors in `android/app`: `web` =
  `com.agypocket.app` (Orbit, unchanged id), `native` = `com.orbit.app` (Orbit Native).
- 2026-11-27: "after the port is finished, bump to 2.0".
- 2026-11-27: "can you make fast effects instantly transition between colors instead of having
  the fade?" -> **Fast = instant colour switch** (`Backdrop::set(.., snap = true)`); Full keeps
  the spring fade.

## Global info

**Repos.** Orbit = `C:\Users\Chlebqowy\Projects\agy-pocket` (GitHub `Chlebqowy/agy-pocket`,
private, branch `main`, version 1.2.0). Sol = `C:\Users\Chlebqowy\Projects\sol`
(`Chlebqowy/sol`). Read `agy-pocket/ARCHITECTURE.md` (Roadmap section) and Sol's
`ARCHITECTURE.md` + `AGENTS.md` before coding.

**Sol has someone else's uncommitted work**: `src/orbit/` and `src/ui/` are untracked and
`src/lib.rs` is modified (from the 2026-11-26 session, handoff
`~/.claude/handoffs/2026-11-26-0717-orbit-deck-gradients-and-sol.md`). **Do not edit, commit
or move anything in the sol repo.** Copy what you need into agy-pocket (allowed by the user's
borrowing rules; say in commit messages which Sol file it came from). Making Sol depend on the
shared crates is the last item and needs the user's OK.

**What Sol already has (reuse targets, ~14k lines, egui/eframe 0.37):**
| Sol file | What | Reuse on Android |
|---|---|---|
| `src/ui/stream.rs` (368) | conversation: messages, thinking, tool rows, permission prompt | yes, adapt to touch |
| `src/ui/markdown.rs` (188), `src/ui/style.rs` (316) | markdown + styling | yes |
| `src/orbit/theme.rs` (1030) | palette/theme | yes |
| `src/sky.rs` (761) | animated nebula/planet/stars background (pure fn of args) | yes (Full mode) |
| `src/orbit/remote.rs` (1083) | **bridge WebSocket client** (the phone app is a bridge client) | yes |
| `src/orbit/acp/*`, `state.rs` (2267), `usage.rs` (325) | protocol types, app state, usage | mostly |
| `src/orbit/backend.rs`, `engine.rs`, `checkpoint.rs`, `sync.rs`, `cloud.rs` | spawn agent CLIs locally, checkpoints | no (the bridge does this) |
Check sizes/contents again before copying: the uncommitted files may have changed.

**Orbit pieces to reuse:** `core/orbit-core` (Rust: diff, files, colour/OKLCH, `fx` spring
palette transitions + nebula, `decor` tiles) — use directly from the egui app. Bridge protocol:
`bridge/server.mjs` (WS message switch near `case 'session:new'`), client reference
`web/src/api/bridgeClient.ts` and `web/src/App.tsx` (`handleBridgeEvent`, `applyAcpUpdate`).
Android shell: `android/app/src/main/java/com/agypocket/app/MainActivity.kt`
(`window.AndroidBridge` methods: `startTermuxBridge`, `bootstrapTermux`, `runTermuxScript`,
`openRemoteFile`, `copyToClipboard`, file intents) — port these to plain Kotlin/JNI calls.

**Toolchain on this PC.** Rust 1.100 (`rustup`, targets: msvc, `wasm32-unknown-unknown`,
`aarch64-linux-android`, `x86_64-linux-android`; `cargo-ndk` 4.1.2).
Android SDK user-scope at `%LOCALAPPDATA%\Android\Sdk` (platforms, build-tools, emulator,
cmdline-tools); **NDK r30** at `Sdk\ndk\30.0.16248370` (`Sdk\ndk` is a junction to
`D:\Android\ndk`). Gradle 8.11.1 at `%LOCALAPPDATA%\gradle-8.11.1`;
current APK build: `powershell -ExecutionPolicy Bypass -File android/build-apk.ps1`.
Node via fnm (`C:\Users\Chlebqowy\AppData\Roaming\fnm\aliases\default` on PATH). Log every
install in `~/.claude/installed-tools.md`.

**Test devices.** Input, touch and feel are tested on the physical test phone, not the
emulator (user request). Physical test phone: adb serial **`0004614AK001900`** (Nothing A142,
arm64-v8a, Android 15, 120 Hz). It has a fingerprint lock: **never try to unlock it**, ask the
user. During measurements keep the screen on with `adb -s 0004614AK001900 shell svc power
stayon usb` and restore `... stayon false` afterwards. The user's personal phone is also on
adb (`f4fdebc`): never use it. At major milestones, use emulator AVD `orbit-test` (x86_64,
swiftshader GPU) with adb serial `emulator-5554`: `powershell -File ~/VMs/start-android-test.ps1`.
Measuring: WebView profiling scripts in `tools/perf/` (see `tools/README.md`); for egui use
`adb -s <serial> logcat | grep BufferQueueProducer` (prints fps per surface) and
`adb shell dumpsys gfxinfo <package>`.

**Termux bridge on the test phone:** installed and working (2026-11-27: "Set up Termux" in
Orbit, after a Termux package update; `/health` answers `platform: android, arm64`). Check: `adb -s 0004614AK001900 forward tcp:18787 tcp:8787 && curl
http://127.0.0.1:18787/health`. If it's down, test against the PC bridge
(`node bridge/server.mjs --port 8787` + `adb reverse tcp:8787 tcp:8787`).

## Decisions

- **Two apps, one Gradle project** (flavors, `android/app/build.gradle.kts`): `web` builds
  Orbit (`com.agypocket.app`, `src/web`), `native` builds Orbit Native (`com.orbit.app`,
  `src/native`: `EguiActivity`, the Rust `.so` in `src/native/jniLibs`, the orange icon, label).
  Shared Kotlin/assets stay in `src/main`; `MainActivity` is in both (launcher only in `web`;
  in `native` it will host the not-yet-ported tabs, A9). Kotlin package stays
  `com.agypocket.app` (JNI names depend on it, not on the application id).
  `build-apk.ps1 [-Install -Serial <adb serial>]` builds and installs both.
- **egui via eframe 0.37 on Android** (same version as Sol), `android-activity` with
  **GameActivity** (better soft-keyboard/IME support than NativeActivity), renderer **glow**
  (GLES; wgpu only if glow blocks something). Built with `cargo-ndk` into `jniLibs`, packaged by
  the existing Gradle project (new activity), not cargo-apk/xbuild.
- **Shared code lives in agy-pocket `core/`** as new workspace crates: `orbit-proto`
  (bridge client + protocol types, UI-agnostic) and `orbit-ui` (egui widgets: stream,
  markdown, style, theme, sky, fx glue). The app crate: `android-egui/` (cdylib). Sol adopts
  them later (last item, needs user OK).
- **Hybrid during migration:** the egui activity is the launcher; the WebView activity stays
  for tabs not ported yet (Editor/micro, Shell/TUI xterm) and is opened from egui.
- **Rust preferred, not forced** (user, 2026-11-27: "use edittext and change the plan to make
  it so that rust is preferred but not forced"). egui draws the UI, but where Android's own
  widget gives behaviour users expect from every other app, use the native widget, overlaid on
  the egui surface and positioned by Rust each frame. Decide per feature: native when it buys
  real platform behaviour (or a lot of it), egui otherwise. Known cases:
  - **Every text input is a native `EditText`** (composer, rename, settings fields, search):
    selection handles, toolbar, magnifier, double-tap, keyboard shortcuts, autofill, spellcheck,
    accessibility, all IMEs. Rust: `android-egui/src/text_field.rs` (`text_field(ui, ..)`, egui
    `TextEdit` on the desktop); Kotlin: the field overlay in `EguiActivity`. egui can't draw over
    a native field, so popups must not cover one (the slash menu opens above the composer).
  - System pickers, share sheets, notifications, permission dialogs: native (Kotlin) as before.
  Rebuilding Android text editing in egui (S5 detour: GameTextInput bridge, handles, toolbar)
  always came out slightly different from the real thing; don't go back to it.
- **Look = the web UI, not Sol.** Visuals (backdrop, glass, decor, spacing, fonts) are ported
  from `web/src/styles.css` + `theme.css`; Sol's code is reused for logic/widgets, restyled.
  The backdrop: `orbit_core::fx::render_nebula` texture (1 texel / 8 pt) + the 8-dot starfield
  tile + orbit arc (`android-egui/src/backdrop.rs`). Panel decor: `orbit_core::decor` tiles
  moved by transforms/UV (blob drift = `fx-drift`).
- **Colours/effects:** palette transitions use `orbit_core::fx::Transition` (spring, OKLCH,
  retargetable, no cooldown) and are applied to egui visuals every frame; Full = spring fades +
  decor motion, Fast = everything static and **colour changes snap instantly** (user request). Same modes and storage key semantics as the web app.

## Checklist

### S. Toolchain + spike (go/no-go)
- [x] S1 Ask the user to OK the Android NDK install (r27+, roughly 2–3 GB unpacked) via
      `cmdline-tools\latest\bin\sdkmanager "ndk;<version>"`; install, log it. — S1 commit: NDK r30
      `30.0.16248370` in `D:\Android\ndk` (user asked for D:), linked into the SDK.
- [x] S2 `rustup target add aarch64-linux-android x86_64-linux-android`; `cargo install
      cargo-ndk`; log both. — S2 commit: both targets + cargo-ndk 4.1.2 installed, logged.
- [x] S3 `android-egui/` crate: minimal eframe app (GameActivity, glow) showing a text field,
      a long scrolling list and the backdrop; builds with
      `cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs build --release`. — S3 commit:
      crate `orbit-egui` (lib `orbit_egui`), web backdrop port + blob panel + fps/IME log;
      desktop tests/clippy/screenshot OK, arm64 + x86_64 `.so` build (needs `ANDROID_HOME`,
      `-P 26`). Not run on a device yet (S4).
- [x] S4 Gradle: add a GameActivity-based `EguiActivity` (keep `MainActivity` as is for now,
      second launcher entry "Orbit (egui)"), APK installs and runs on the test phone. — S4 commit:
      `EguiActivity` + games-activity 4.4.0, `build-apk.ps1` runs `cargo ndk` (step 4b); runs on
      the emulator (launch, render, keyboard opens, safe-area insets) and on the test phone
      (60 fps Full mode, worst frame 20 ms, first look).
- [x] S5 Measure + test on the phone: fps idle/scroll/animating (target 60+), soft keyboard
      (typing, backspace, autocorrect, emoji, paste, IME composition), back button,
      pause/resume, rotation, memory. — commits 1e7b186, 63eb76a, 7e4a30a, c97e038: 60 fps in
      every case; **keyboard gate passed without the EditText fallback** (GameTextInput bridge,
      user-tested on Gboard: typing, autocorrect, suggestions, swipe typing, emoji input, paste,
      held backspace, cursor taps, long-press selection, handles, system toolbar); resume and
      rotation fine; ~30 MB native heap + ~112 MB graphics. Open: Back (A-items), emoji glyphs (E1).

- [x] S6 Native text fields: `EditText` overlays positioned by Rust (`text_field.rs` +
      `EguiActivity` field overlay; JNI out: rect/visible band/style/text, in: text/focus/
      heights/Done), transparent and styled from Rust, cursor/handles/highlight in the accent.
      GameTextInput bridge, vendored egui-winit patch and the Kotlin IME workarounds removed.
      — S6 commit: user-tested on the phone: "Behaves like Android" (selection, handles,
      toolbar, double-tap, held backspace, keyboard selection); 60 fps with the keyboard up.

### P. Shared crates
- [x] P1 `core/orbit-proto`: bridge WS client + message/ACP types, checked against
      `bridge/server.mjs` (reference: `tools/protocol-notes.md`). — P1 commit: `types`, `event`
      (`ServerEvent`, `AcpUpdate`), `request`, `chat::ChatModel` (the web fold, filtered by
      session), `client::BridgeClient` (own tokio thread, poll + wake callback, reqId matching,
      reconnect 4.5 s, ping 15 s; tokio-tungstenite, no TLS). 16 tests incl. an in-process WS
      server; `cargo run -p orbit-proto --example smoke -- ws://127.0.0.1:8790` against the PC
      bridge + tools/fake-claude: permission, sub-agent nesting, streamed answer all correct.
      Not taken from Sol: its client hand-rolls WebSocket framing (see protocol notes §5).
- [ ] P2 `core/orbit-ui`: theme/style/markdown/stream from Sol (restyled to the web look; the
      backdrop from `android-egui/src/backdrop.rs`, not Sol's sky) + `orbit-core` fx glue
      (palette springs applied to `egui::Visuals` per frame); `cargo test`, `cargo clippy`
      clean; headless screenshot test like Sol's `examples/screenshot.rs`.

### A. Android app (chat parity), one item per commit
- [x] A1 Connect: targets (Phone 127.0.0.1:8787, PC, peers with token), status chip, reconnect;
      Kotlin `startTermuxBridge` / `bootstrapTermux` via JNI. Verified on the arm64 test phone:
      Termux permission granted, connected chip, live sessions, and native Bridges fields.
- [x] A2 Sessions drawer: list, new, inline rename, confirmed delete, switch, and agent picker.
      The hamburger opens the left navigation and selecting a session updates the top bar.
      The drawer and connected empty home are functional prototypes. The final pass is Z4.
- [x] A3 Chat stream prototype: selected-session history, Markdown with highlighted fenced code,
      collapsible thinking and nested tool cards (`parentToolCallId`), usage, and frame-batched
      live updates. Reconnect replays a snapshot and resumes in-progress turns. Verified against
      an isolated Orbit bridge with a scripted backend, and at 320 and 412 points in egui.
- [x] A4 Composer: text (native field via `text_field`, S6), send/stop, slash commands,
      model/mode (auto/manual/accept-edits/plan)/effort pills. — prototype in `composer.rs`:
      native multiline field (hidden while overlays open), send/stop, auto-session on send,
      slash command menu & execution (`!cmd`, `/run`, `/new`, `/rename`, `/cd`, `/clear`,
      `/halt`, `/backend`, `/claude`, `/codex`, `/local`, `/model`, `/mode`, `/effort`, etc.),
      mode/effort/model pills with effort-variant grouping, custom model ID, usage pill & notices.
      Verified with Rust tests, clippy, and 320/412pt screenshots.
- [x] A5 Permissions: Allow / Always allow / Deny box, AskUserQuestion cards. — prototype in
      `permissions.rs` kept in view directly above the composer: tool approval cards (rawInput,
      all bridge options with Allow/Always allow/Deny styling + Approve/Disapprove fallback) and
      AskUserQuestion cards (single/multi-select options, descriptions, Send answers / Skip),
      optimistic dismiss + `permission:respond`. Verified with Rust tests and clippy.
- [x] A6 Agent/link colour transitions with `orbit_core::fx` (smooth, retargetable, no
      cooldown); Full/Fast effects setting; **"Agent colours" on/off** (user: "make the colors
      changing in response to agents optional"; off = Orbit's default palette for every agent,
      `Backdrop::set_follow_agent`, already in the spike), persisted with the other settings.
      — `style::apply_visuals` applies animated OKLCH palette to `egui::Visuals` every frame;
      Full mode springs/drifts/pulses busy hairline, Fast mode snaps instantly and parks decor;
      `effects` and `follow_agent` persist in `settings.json`. Verified with Rust tests & clippy.
- [x] A7 Settings: targets/bridges, theme (themes from `web/src/theme.css`; **each theme has a
      base palette** used when agent colours are off: user "for aurora the default is local";
      others agy's blues unless the user says otherwise; `Backdrop::set_base_agent`), font, effects,
      accounts (install/update/sign-in agents), diagnostics. — tabbed `settings_ui.rs` (Accounts,
      Bridges, Look, Diagnostics), all 6 themes with Aurora Light -> Local base palette, custom hex
      palette, font/effects/agent-colours persisted in `settings.json`, `EguiActivity.openUrl`,
      account install/update/sign-in & interactive auth input, diagnostics event/terminal logs &
      version refresh.
  - [x] Optional Termux appearance setup: configure Starship and ble.sh for interactive Bash,
        and set the terminal background, foreground, and ANSI colors from the Orbit palette.
        Back up each affected config locally before changing it, record files created by the
        setup, and provide a restore action. Reapplying the setup should preserve the original
        backup and avoid duplicate shell startup entries. — bridge handlers
        `termux:appearance_status|apply|restore` + Look tab controls; preserves original backups
        on reapply via manifest and marked `.bashrc` block.
- [x] A8 Workspace/cwd picker, files list per message (open via Kotlin `openRemoteFile`). —
      `workspace.rs` interactive folder browser (`fs:list_dirs`, `fs:create`, `session:set_cwd`,
      `~ Home`, `.. Up`, recent workspaces persisted in `settings.json`, `/cd` trigger);
      per-message touched files list in `chat.rs` using `orbit_core::files::extract` with +/- diff
      counts and `EguiActivity.openRemoteFile` via JNI.
- [x] A9 Open the WebView activity for Editor / Shell / TUI tabs (hybrid). — top tab strip
      (`Chat · TUI · Editor · Shell`), `/tui`, `/shell`, `/edit`, and message file Visual/TUI
      buttons launch `MainActivity` via `EguiActivity.openWebTab` with target tab/backend/file;
      tapping `Chat` in hybrid `MainActivity` calls `returnToNativeChat()` (`finish()`) to return
      to Orbit Native.
- [ ] A10 Orbit Native (`com.orbit.app`) is the app: measure again on the phone, release as
      **2.0.0** after the user's manually-written Z4 (user: "after the port is finished, bump to
      2.0", "I want to write Z4 myself. And I don't want to replace orbit web yet. And I still
      want to do A10 after the manually-written Z4"), named "Orbit". Keep `com.agypocket.app`
      (Orbit Web) intact alongside it until the user says otherwise; carry settings over
      (targets, tokens, theme: export/import or via the bridge).

- [x] E1 Emoji render (user: "emojis don't render but can be typed"): egui's fonts have no
      emoji and egui can't draw colour emoji fonts. Options: colour emoji as images (e.g. Noto
      Color Emoji PNGs / twemoji in a texture atlas, laid out as inline images) to match the
      web, or a bundled monochrome emoji font (OFL) as the cheap first step. Ask the user if
      unsure; check licences. — bundled Google Noto Emoji (`NotoEmoji.ttf`, SIL OFL 1.1, logged in
      `THIRD_PARTY_NOTICES.md`) as Proportional & Monospace fallback font via `style::install_fonts`.
      Verified with glyph rasterization test (`🚀 🔥 😀`).
- [x] E2 Back button: reaches egui as `Key::BrowserBack` and the activity stays. Close the
      topmost thing (toolbar, drawer, sheet, keyboard) first, else leave the app
      (`moveTaskToBack`) like the WebView app does. — closes composer popups -> workspace picker ->
      settings sheet -> drawer inline rename -> drawer -> focused keyboard (`hideSoftKeyboard`) ->
      `moveTaskToBack(true)`.

### Z. Later / needs the user
- [ ] Z1 Ask the user: should Sol now depend on `core/orbit-proto` + `core/orbit-ui` (and drop
      its copies)? Coordinate with whoever owns Sol's uncommitted work.
- [x] Z2 Port Editor (micro) and Shell/TUI tabs to egui (keeping `web/` + `com.agypocket.app`
      intact per user's instruction not to replace Orbit Web yet). — `core/orbit-proto/src/pty.rs`
      (`/ws/tui` client), `android-egui/src/terminal.rs` (VT100 PTY terminal with theme/agent-synced
      ANSI palette, touch keys, `Kbd` bar, scrollback, `Restart` for Shell, Agent TUI, and Terminal
      Editor), and `android-egui/src/editor.rs` (native file browser + Visual Editor with `FieldKind::Code`
      monospace native `EditText`, Undo/Redo, Find, Wrap, `syntect` Highlight preview, Save/Reload,
      and `Visual | Terminal` toggle).
- [x] Z3 Generate a QR code for the selected bridge's pairing link. Encode the existing
      `orbit://pair` format with the reachable URL and pairing token so another device can pair.
      — `qrcode` crate in `settings_ui.rs` (Bridges tab) draws a crisp vector QR matrix for the
      active bridge's reachable `pairingUri` (or selected target's `pairing_link()`), plus Copy
      pairing link and Enable LAN hosting (`bridge:enable_lan`).
- [ ] Z4 **User / Claude: final UI consistency pass & Termux rice remake.** (2026-11-27: user
      chose to handle Z4 with Claude before A10; do not auto-run Z4 without asking.)
      - Use the original Orbit UI and its CSS as the reference for the finished app (typography,
        sizes, spacing, colors, interaction states across sidebar, home, chat, and settings).
      - **Remake the Termux rice and make it less minimalist**: build a richer Orbit-flavored rice
        (currently `bridge/server.mjs` installs Starship, ble.sh, eza, bat, fzf, fastfetch, sets up
        `~/.bashrc` + `~/.bash_profile` + `~/.termux/colors.properties` + `~/.config/starship.toml`
        with backup/restore). Use Orbit-specific prompt info/elements, and consider rendering
        Orbit prompt/status chrome outside the terminal (in egui) instead of relying solely on
        Starship.
      - **Sync the terminal and prompt color scheme to the active Orbit theme and current agent**
        (both the native terminal surface/ANSI palette and the Termux/Starship prompt palette).
      - **Terminal prompt handoff for the next model:** generate a custom visual effect for the
        Orbit Native prompt. Render it in egui behind the editable terminal line. Keep the prompt
        text, cursor, wrapping and terminal selection intact. Use the active theme and agent
        colors, and check Full and Fast effects on the phone.

### Z4 work packages (2026-11-28, user started Z4 with Claude)
User (2026-11-28): "make the rust version as close as possible to web version. Read code of the
web version for that ... Focus on: 1. Porting the effects 1:1 and applying them correctly and in
correct places 2. Correct fonts and icons 3. The layout, so size and positioning. Try to make the
UX 1:1, especially with settings (organise new features manually but make them look consistent
with other ones)." Issues seen: "Unanimated planets, Completely different discussion UI, Wrong
home screen and settings layout, Unapplied and innacurate effects, Missing icons". "Please mostly
base it on available code as it's closer to perfect than screenshots". "there are a ton of menus"
(every menu/popup must be ported). "make sure no previous features are missing". "Test everything
on the physical connected phone". Then rice (lower priority), then bump to 2.0 (A10).
**The web source (`web/src/**/*.tsx`, `styles.css`, `theme.css`) is the spec; screenshots only check.**
- [ ] **Priority: font-size and typeface parity across the app.** Audit computed web font sizes,
      families, weights and line heights. Check Android system font scaling and native text fields
      alongside egui labels. Compare the drawer, composer and pickers on the same phone first,
      then cover the top bar, transcript, Settings and editor at narrow and default widths.
- [ ] **Landscape parity.** Compare the native and web layouts on the same phone in landscape.
      Check safe areas, the keyboard and composer, drawer and sheet scrolling, and terminal and
      editor sizing. Exercise portrait-to-landscape rotation with overlays and the keyboard open.
- [ ] **Animation parity is a priority for every surface agent.** Compare timing, easing,
      clipping and layer order with the web. Check opening, closing, switching and interruption
      in Full and Fast modes. Verify intermediate frames and test on the physical phone.
Reference shots: `node tools/webshot.mjs <outDir> name=<hash>[@js]` (web dev server on :5199,
`cd web && npx vite --port 5199`); native: `cargo run --example screenshot` (demo states: F3).
Agents: custom type `egui-port` (opus), each in its own git worktree, one owner per file.

Foundation (parallel):
- [x] F1 (c6f5884: `theme.rs`, `fonts.rs`, `icons.rs`, 39 web icons via resvg, tokens within 3/255 of web) Tokens, fonts, icons: every `theme.css` token resolved per theme + animated agent palette
      (`style::Palette` grows into the full token set; light/slate/black-hole/custom correct),
      Inter / Space Grotesk / JetBrains Mono (+ System toggle), the web's SVG icons
      (`Icons.tsx`, `agents.tsx`) drawn exactly, same font in the native `EditText`s.
- [x] F2 (da8a9fe + 5f57ee2: `fx.rs` with effect->selector table, `planet.rs`; `Fx::of(ctx)` frame clock) Effects: glass, blobs (`menu-blob-drift`, FxDecor `fx-*`), flowing/breathing edges,
      ribbons, prism line/scan, sheen, presence (float-in/sink, sheet-up, toast, scrim), busy
      pulses/spinners, and the animated planet scene (`orbit-scene`: spinning rings + 3D moons),
      Full/Fast aware; an effect->web-selector map in `fx.rs` docs.
- [x] F3 (1dead82: `demo.rs`, `--hash`, `tools/parity-shots.sh`) Demo states for native screenshots (port `web/src/api/demoStates.ts`), screenshot flags
      matching the web hash (`--state --agent --open --theme --font --tab`), parity script.
Surfaces (U1–U6 integrated, working tree):
- [x] U1 shell (`lib.rs`, `workspace.rs`): `fx::topbar` with right-aligned `.segmented-compact` icon/text view switcher (`Chat · TUI · Editor · Shell` + Editor `.seg-dot`), compact phone status chip, flush `.workspace-bar`, `.state-center.state-hero` home (animated planet, 26 px Display hero, model pill, 4-card `.suggest-grid`, `.unavailable-callout`), and `.state-center` loading view.
- [x] U2 drawer (`drawer.rs`): tighter section padding & session margins, directory below provider badge with 8 px gap before timestamp, 11 px metadata, 14 px rename/trash icons in 28 px buttons, Cloud section.
- [x] U3 discussion (`chat.rs`, `markdown.rs`, `permissions.rs`): user gradient bubbles, assistant avatars + 2 px `--agent-line` rail, `.steps-card` plan timeline, categorized `.tool-item.tone-*` cards + nested sub-agents (600-char trim), theme-aware Markdown + 3-dot code blocks, `.file-row` Visual/TUI actions, `fx::launch_ring`/`typing_dots`, and `fx::floating` permission/question cards with enter/exit presence.
- [x] U4 composer + menus (`composer.rs`): glass composer, meta pills with glint, slash/model/usage menus with exit-before-enter presence, landscape height clamping, no top prism bar on popups.
- [x] U5 settings (`settings_ui.rs`): all 6 tabs (Accounts, Bridges, Editor, Look, Sync, About), theme-aware checkboxes, `.modal-actions` divider, no top prism bar on sheet header.
- [x] U6 tabs (`editor.rs`, `terminal.rs`): `.editor-home-card` file manager with filetype badges, Visual editor with 44 px `.ve-gutter` line numbers, `micro` features (`:line` go-to-line, Indent/Dedent, `Ctrl+D` duplicate line, bracket match indicator, styled `.ve-findbar` & `.ve-statusbar`), shared toolbar controls with Terminal mode.
Remaining: editor phone-file picker (`ACTION_OPEN_DOCUMENT`), physical-device verification (portrait + landscape + animations), Termux rice + custom egui terminal prompt effect, A10 2.0.0.

## Findings
- 2026-11-27 (Claude Code on Termux, user: "update claude code cli version to one that supports
  opus 5.5", "make sure it supports both aarch64 and x86_64"): **Opus 5.5 needs Claude Code
  >= 2.1.280** (the API answers 2.1.112 with `claude_code_version_too_old`), and every release
  after 2.1.112 is native-only. `bridge/install-claude.sh` installs the native Linux glibc build
  (npm `@anthropic-ai/claude-code-linux-arm64|x64`, dist-tag `stable`, override
  `CLAUDE_CODE_TERMUX_VERSION`) with its ELF interpreter patched (`patchelf`) to Termux's glibc
  loader, behind a `$PREFIX/bin/claude` wrapper (DISABLE_AUTOUPDATER, USE_BUILTIN_RIPGREP=0).
  x86_64: Android's app seccomp filter blocks the legacy `access` syscall the glibc loader uses
  ("Bad system call"), so it runs under `proot` with `LD_PRELOAD` unset (termux-exec is bionic;
  the glibc loader would try to load it). Fallback: pure-JS 2.1.112 (no Opus 5.5). Verified:
  phone (arm64) 2.1.326 ran an Opus 5.5 prompt signed in; emulator (x86_64) 2.1.326 via proot
  starts and reaches the API. Known x86_64 limit: commands Claude runs inherit no termux-exec,
  so `#!/usr/bin/env` scripts may fail there.
- 2026-11-27 (S6): native `EditText` overlay = a transparent `FrameLayout` added with
  `addContentView` over GameActivity's surface; touches outside its fields fall through to the
  egui surface. GameActivity stays edge-to-edge, so the field layer and the surface share
  coordinates (Rust's points * pixels_per_point = view pixels). egui text styling for native
  fields isn't the web font yet (system font; match fonts with the rest in A-items).
- 2026-11-27 (S5, keyboard): **GameTextInput restarts the input connection** (= keyboard drops
  key repeat + composition) on `setState`, on show/hide (`setSoftKeyboardActive`) and after
  every key event its `onKey` handles. egui-winit also toggles the IME off/on on every tap in
  a focused field (`should_interrupt_composition`). Fixes, all needed: vendored egui-winit with
  an Android-only patch (`android-egui/vendor/README.md`); cursor moves go through
  `EguiActivity.setImeSelection` (GameTextInput's own `setSelection` + `immUpdateSelection` +
  `stateUpdated`, via reflection); `EguiActivity.dispatchKeyEvent` runs GameTextInput's
  `processKeyEvent` without the restart. Full `setState` only on focus / app-side text edits.
  Reflection targets are games-activity 4.4.0 internals: recheck on upgrade.
- 2026-11-27 (JNI): ndk-context's `context()` is the **Application**, not the activity: call
  activity methods on `AndroidApp::activity_as_ptr()`. Always clear a pending Java exception
  after a failed call (`platform::try_call_activity`), or the next JNI call aborts the app.
- 2026-11-27: egui's long-touch allows ~6 pt of movement and its drag-select then overwrites the
  selection: real fingers need own detection (16 pt slop) that holds the word until release.
- 2026-11-27 (S5, test phone, `bash tools/perf/egui-measure.sh`): Full idle / scroll / rapid
  agent switching all **60 fps, worst frame 17-22 ms**; Fast idle draws no frames, Fast scroll
  60 fps. The surface runs at 60 Hz on the 120 Hz panel (no frame-rate hint set yet; could ask
  for 120 with `ANativeWindow_setFrameRate` later). The app logs `fps .. worst ..` every 120
  frames (`adb logcat -s orbit-egui`); a window spanning idle gaps shows the gap as "worst".
- 2026-11-27 (S4): **GameActivity always draws edge-to-edge**; `content_rect()` covers the status
  bar, and neither the theme's `windowOptOutEdgeToEdgeEnforcement` nor
  `WindowCompat.setDecorFitsSystemWindows(window, true)` changes that. Working fix:
  `EguiActivity.onApplyWindowInsets` (GameActivity is the insets listener) sends system bars +
  cutout + IME insets to Rust via JNI `nativeOnInsets` (`android-egui/src/platform.rs`, raw
  `jint` args, no jni crate); the UI lays out in screen minus insets, the backdrop fills the screen.
- 2026-11-27 (S4, emulator): tapping a `TextEdit` **opens the soft keyboard**, but **typed text
  never reaches egui** (`adb shell input text` lands in the IME, egui gets no `Text`/`Ime`/`Key`
  events): winit 0.30's Android backend drops GameActivity's text-input events. S5 plan: when a
  TextEdit has focus, mirror it into GameTextInput (`AndroidApp::set_text_input_state`) and read
  `AndroidApp::text_input_state()` back each frame (text + selection + compose region) into the
  field; else the EditText-overlay fallback (Decisions).
- 2026-11-27: PowerShell `>` corrupts binary output (`adb exec-out screencap -p > x.png`); use
  the Bash tool for screenshots. Emulator (swiftshader) runs the spike at ~40-47 fps: not a
  measurement, use the phone.
- 2026-11-27: eframe 0.37 -> winit 0.30.13 -> android-activity 0.6.1, which needs the Gradle
  dependency `androidx.games:games-activity:4.4.0` (do NOT enable its prefab/C++ glue).
  eframe doesn't re-export winit: `android_main` takes `winit::platform::android::activity::AndroidApp`
  (direct `winit = 0.30` dep, feature `android-game-activity`). eframe 0.37's `App` trait is
  `fn ui(&mut self, ui, frame)`; `CentralPanel::show_inside` is deprecated (use `show`).
- 2026-11-27: WebView colour change = whole-document restyle + repaint + re-raster, 100–150 ms
  per change on the test phone; decorations animating `background-position` each re-raster big
  layers (Full streaming 21 fps → 60 fps after moving them to Rust tiles + GPU transforms).
  These costs disappear in egui, where colours are per-frame values.
