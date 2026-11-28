# Z4 surface brief (shared by every surface agent U1-U6)

You restyle/restructure ONE surface of Orbit Native (`android-egui/`, egui 0.37) so it matches Orbit
Web (`web/src`) 1:1. Read first: `ARCHITECTURE.md`, `PLAN-egui-android.md` (Decisions, Findings,
"Z4 work packages"), `PARITY-AUDIT.md` (gaps per surface + protocol notes).

## What the user said (verbatim)
- "make the rust version as close as possible to web version. Read code of the web version for that."
- "Focus on: 1. Porting the effects 1:1 and applying them correctly and in correct places
  2. Correct fonts and icons 3. The layout, so size and positioning. Try to make the UX 1:1,
  especially with settings (organise new features manually but make them look consistent with
  other ones)."
- Issues they saw: "Unanimated planets", "Completely different discussion UI", "Wrong home screen
  and settings layout", "Unapplied and innacurate effects", "Missing icons".
- "Please mostly base it on available code as it's closer to perfect than screenshots."
- "there are a ton of menus" -> every menu, popup, sheet, tooltip and state in your surface.
- "make sure no previous features are missing" -> keep every native feature in your files
  (incl. native-only ones; restyle them in the web's look) and add the web features your surface
  lacks (see PARITY-AUDIT.md).
- Standing rules: every text input stays a native Android `EditText` (`text_field.rs`; egui can't
  draw over it, so popups must not cover a mounted field); Full/Fast effects as on the web
  (`[data-effects]` rules); 60 fps on a mid-range phone (no per-frame CPU rasterising).

## The spec
The web source: the TSX for structure/behaviour/states, `web/src/styles.css` + `theme.css` for every
value (grep each class; rules are spread out, later ones override; check `[data-theme]`,
`[data-effects]`, `[data-agent]`, media queries for <= 420/360 px, `::before/::after`).
1 CSS px = 1 egui point. Screenshots only check the result.

## Shared foundation: USE it, don't edit it (report what's missing; local helper meanwhile)
- `theme.rs`: `Palette` (= every theme.css token for the current theme + animated agent ramp;
  field docs name the CSS var), `pal.with_agent(..)` for fixed-agent tiles/tags, `pal.tone(Tone::..)`,
  `theme::{mix, fade, lerp, hex, rgba}` (exact `color-mix`), `Gradient` + `gradient_rect`,
  `gradient_stroke`, `fill_gradient`..., `BoxShadow`, constants `SPACE`, `RADIUS_*`, `CONTROL_H*`,
  `TEXT_XS..XL`. `style::current(ctx)` = this frame's palette.
- `fonts.rs`: `fonts::font(Family, Weight, size)` / `sans`/`display`/`mono`; letter-spacing via
  `TextStyle::new(..).tracking(em)`.
- `icons.rs`: `Icon::*` (every web icon, named like `Icons.tsx`), `Icon::agent(backend)`,
  `paint_icon(painter, icon, center, size, colour)`, `icons::icon(ui, ..)`, `paint_orbit_mark`.
- `fx.rs`: READ ITS MODULE DOC TABLE (effect -> exact web selectors) and apply each effect exactly
  where the web does. `Fx::of(ctx)` is the frame clock + Full/Fast mode: always use it (never
  `ctx.input(|i| i.time)` directly; screenshots fix the clock). Recipes: `topbar`, `composer`,
  `drawer`, `floating(kind)` (slash menu, popover, modal sheet, dir picker, toast, permission card,
  usage notice, unavailable callout, editor home card), `sheet_header`; `glass`, `menu_blobs`,
  `edge_h/v/ring`, `edge_breathe`, `sheen`, `prism_line`, `pill_glint`, `spinner`, `dot_pulse`,
  `typing_dots`, `launch_ring`, `presence(ctx, id, open, Motion)` (+ `Presence::transform`), `tween`.
- `planet.rs`: `planet::paint(..)` animated orbit scene (LARGE/SMALL).
- `style.rs` shared widgets (`Chip`, `button`, `pill`, `card`, `field_box`...) are shared: if one
  is wrong for your surface, write a local version in your file and report it.

## Verify by looking (required)
- `bash tools/parity-shots.sh '<spec>' ...` (repo root, Git Bash) writes
  `android-egui/shots/parity/{web,native}/<name>.png` (412x915). Spec = `HASH[@WEBJS][%CLICKS]`:
  the demo hash (`populated&open=drawer`), optional JS to open a web menu, optional native
  `--click` labels `a|b`. See the script header and `PARITY-AUDIT.md` for every demo hash.
  Web dev server: http://localhost:5199/ (the script starts it if down).
- Native at other sizes: `cd android-egui && cargo run --example screenshot -- --hash "state=..."
  --size 320x800 --out shots/x.png` (also `--scale 2.625` for crisp detail, `--time <s>`).
- Open the web + native images with Read, compare region by region (position, size, colour, font,
  icon, effect), fix, repeat. Check every state of your surface, a light theme
  (`&theme=light`), another agent (`&agent=claude`), Fast (`&effects=fast`) and 320 px width.

## Rules
- Own only the files in your brief. `lib.rs` belongs to U1; others may add only a few clearly
  marked wiring lines there (`// U<n>`), e.g. routing events or an action into their module.
- Checks: `cd android-egui && cargo test && cargo clippy --all-targets` clean; at the end also
  `cargo ndk -t arm64-v8a -P 26 -o ../android/app/src/native/jniLibs build --release --lib`
  (env `ANDROID_HOME=%LOCALAPPDATA%\Android\Sdk`). Don't install on devices: the lead tests on the
  phone.
- Commit on your worktree branch (messages end with
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`); don't push; don't edit PLAN,
  ARCHITECTURE or PARITY-AUDIT.
- Report (<= 450 words): changes with file:line; web classes/states covered; features added;
  native-only features kept and where; approximations; anything needing shared/protocol/other
  surfaces' work; interactions not exercised; commands + results; branch + commit hash.
