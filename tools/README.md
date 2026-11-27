# tools/

Dev-only helpers (not shipped).

## perf/ — WebView profiling on a phone over CDP
Debug APKs expose the WebView to DevTools. `fwd.sh` forwards the phone's
`webview_devtools_remote_<pid>` socket to `tcp:9223` and runs a script
(`ORBIT_TEST_DEVICE` = adb serial, default the test phone). Keep the screen on during runs:
`adb -s <serial> shell svc power stayon usb` (restore with `... stayon false`).

- `sh tools/perf/fwd.sh tools/perf/cdp-prof.mjs <label> 9223` — idle / stream (`#perf=stream`) /
  agent-switch scenarios: rAF frame stats, trace buckets, CPU profile top functions.
  `EXTRA_HASH='&effects=fast'` adds to the demo hash. Output: `.perf-out/` (gitignored).
- `toggles.mjs <port> '<hash>'` — fps with CSS suspects switched off (edit `variants`).
- `fxcost.mjs` — cost of writing palette tokens per frame. `switch-trace.mjs` — one switch traced.

## fake-claude/ — scripted `claude` for bridge tests (no tokens)
`cargo build --release` (in this folder), then start a bridge with
`CLAUDE_BIN=<path to target/release/claude(.exe)> FAKE_CLAUDE_LOG=<file> HOME=<tmp> USERPROFILE=<tmp> node bridge/server.mjs --port 8790`
and run `node tools/fake-claude/bridge-test.mjs 8790 <log file>` (12 checks: sub-agents,
auto = bypassPermissions, manual = Allow/Deny box, deny reaches Claude).
