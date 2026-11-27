# Web -> native parity audit (2026-11-28, Z4)

Temporary working file for the Z4 pass (delete at 2.0). Web = `web/src/`, native = `android-egui/src/`.
Line numbers approximate. PRESENT = exists natively (still needs restyle), MISSING = must be added,
DIFFERENT = rework to match web.

## Demo hashes (web, `api/demoStates.ts:185-240`)
`#state=` populated | empty | loading | error | permission | question | launching | tui | shell |
editor-home | visual | limit | warn. Modifiers: `agent=agy|claude|codex|local`, `target=phone|pc`,
`open=drawer|settings`, `theme=dark|black-hole|light|light-color|slate|custom|chezmoi`,
`font=default|system`, `effects=full|fast`, `unavailable=<comma list>`, `perf=stream`.
Needs a click after load (no hash): model/slash/mode/effort menus, workspace picker, individual
Settings tabs, usage pill tooltip, editor find bar, delete-armed/rename session rows.

## Gaps by surface
**Top bar** (`App.tsx` ~2880-3030): inline session rename (`topbar-rename-*`) MISSING; view tabs
are a `segmented-compact` icon control with `seg-dot` on Editor, native uses text pills (DIFFERENT).
**Drawer** (`Drawer.tsx`): Cloud section `drawer-cloud` (save, sync, config, `cloud-loc-pills`,
cloud list; 507-615) MISSING; footer theme-cycle button (618-635) MISSING. Rest PRESENT.
**Home** (`ChatView.tsx` 559-750): suggest grid (4 `suggest-card`, `agents.tsx:140`) MISSING;
`preview-note` / `chip-pending` MISSING; `agent-stage-note` MISSING; `unavailable-callout`
(Install CLI, Check again, New session) DIFFERENT; loading `state-center` DIFFERENT; planet static.
**Chat**: user bubble `msg-user`/`bubble`, assistant `msg` avatar/author/time DIFFERENT; tool cards
(`tool-item tone-*`, header icon, status chip, `dot-pulse`, Input/Output `tool-pre`) DIFFERENT
(plain CollapsingHeaders); `subagent-text` not trimmed to 600; steps card (`steps-card`, progress
bar, "Now") DIFFERENT; `launch-ring` missing; agy error banner (492-555: setup log, stderr,
Install, New session, Dismiss) MISSING. Native-only to keep: per-message usage pill, history
retry, Jump to latest.
**Permission/question cards**: PRESENT, restyle.
**Composer**: all present (usage notice, model menu + custom ID, slash menu, mode/effort/model/
slash/usage pills, send/stop); restyle to `slash-menu` look etc.
**Workspace**: present (+ native recent workspaces, keep).
**Settings** (`SettingsSheet.tsx`): web tabs accounts, bridges, editor, look, sync, about;
native Accounts, Bridges, Look, Diagnostics. MISSING: Editor tab (preferred terminal editor
pills, custom command; 1039-1090), Sync tab (cloud conversations: enable, location pills,
name/branch/repo/path, enabled, auto-save, Init...; config sync: repo, base agent, per-agent
branches, auto-sync, push/pull/branch; 1237-1650), Bridges Link type select (Orbit bridge /
Claude Remote Control, RC join/start/stop; 810-860, 1000-1030), chezmoi theme (config-gated).
DIFFERENT: web has Save/Cancel footer (`modal-actions`), native auto-saves; "Hide address"
lives in drawer natively; About version footer reduced (app/bridge/host/micro rows).
Native-only to keep: Termux appearance/rice, QR pairing, Agent colours toggle.
**TUI/Shell/Editor**: EditorHome phone-file picker (`pickFile`) MISSING; find bar (count,
prev/next) reduced; status bar differs (syntect vs micro is fine).
**Toasts/banners/scrims**: present, restyle with presence animations.

## Protocol for the missing features (orbit-proto 7d331a1, see `tools/protocol-notes.md` §7)
`orbit_proto::sync` types (`CloudConfig`, `CloudLocation`, `SyncConfig`, replies) + request builders
(`sync_configure`, `sync_action`, `sync_merge_branch`, `sync_all`, `cloud_init`, `cloud_action`,
`cloud_list`, `cloud_save`, `cloud_load`, `claude_rc_start|stop|status`, `auth_status`,
`pairing_info`) + `ServerEvent` variants. Persist natively like web localStorage:
`agy-pocket.sync.v1` = `SyncConfig`, `agy-pocket.cloud.v1` = `CloudConfig` (saving either also sends
`configure_request()`); on `bridge:hello` adopt `syncDefaults` into the cloud config only if it has
no repo URL. `sync:auto_report` broadcast -> toast its `summary`. Claude RC is PC-only (Termux
answers `bridge:error`); link type is not persisted.
