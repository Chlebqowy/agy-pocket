# Third-Party Open Source Notices

Orbit (`agy-pocket`) is released under the MIT License (see `LICENSE`).
It bundles or depends on the following open-source libraries, all under MIT-compatible permissive licenses:

## Web UI (`web/package.json`)
- **React & React DOM** (`react`, `react-dom`) — MIT License — Copyright (c) Meta Platforms, Inc. and affiliates.
- **xterm.js & Fit Addon** (`@xterm/xterm`, `@xterm/addon-fit`) — MIT License — Copyright (c) The xterm.js authors.
- **Fontsource Inter, JetBrains Mono, Space Grotesk** (`@fontsource/*`) — SIL Open Font License 1.1 (fonts) / MIT License (packaging).
- **Vite, TypeScript, @vitejs/plugin-react** (build-time devDependencies) — MIT / Apache-2.0.

## micro editor engine (`micro-wasm/`, shipped as `web/public/micro/micro.wasm`)
- **micro** (`github.com/zyedidia/micro` v2.0.15: `pkg/highlight` and `runtime/syntax/*.yaml`) — MIT License — Copyright (c) 2016-2020 Zachary Yedidia, et al. Full text: `micro-wasm/UPSTREAM_MICRO_LICENSE.txt`.
- **go-yaml v2** (`gopkg.in/yaml.v2`) — Apache License 2.0 / MIT — Copyright (c) 2011-2016 Canonical Ltd.
- **Go runtime & `wasm_exec.js`** — BSD 3-Clause License — Copyright (c) 2009 The Go Authors.

## Bridge (`bridge/package.json`)
- **ws** (`ws`) — MIT License — Copyright (c) Einar Otto Stangvik.

## Android Wrapper (`android/app/build.gradle.kts`)
- **AndroidX Core KTX, AppCompat, WebKit** (`androidx.*`) — Apache License 2.0 — Copyright (c) The Android Open Source Project.

## Orbit Native chat (`android-egui/Cargo.toml`)
- **pulldown-cmark** — MIT License — CommonMark parsing.
- **syntect** — MIT License — syntax and theme assets for fenced code.
- **qrcode** — MIT / Apache-2.0 License — QR code matrix generation for pairing links.
- **vt100** — MIT License — VT100/ANSI terminal emulation for native Shell, TUI, and terminal editor tabs.
- **Noto Emoji** (`android-egui/assets/fonts/NotoEmoji.ttf`) — SIL Open Font License 1.1 — Copyright Google LLC. Full text: `android-egui/assets/fonts/NOTO_EMOJI_OFL.txt`.
