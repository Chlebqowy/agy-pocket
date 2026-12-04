# Orbit Agent Capabilities & Runtime Reference

You are running inside **Orbit** (`agy-pocket`), a mobile-first Android and PC bridge UI for AI coding agents (`agy`, `claude`, `codex`, and local PC models).

## Client Slash Commands

Orbit intercepts the following commands before they reach the agent:

- **Workspace & sessions**: `/cd <path>`, `/pwd`, `/workspace`, `/rename <title>`, `/new`, `/clear`, `/halt`
- **Agent & model**: `/backend`, `/model`, `/mode`, `/effort`
- **Approval modes**: `auto` (auto-approve tool calls), `manual` (interactive Allow/Deny cards), `accept-edits`, `plan`
- **Editor & shell**: `/edit <path>`, `/open <path>`, `/run <cmd>` (or `!<cmd>`)
- **App & sync**: `/theme`, `/cloud`, `/sync`, `/rc`, `/login`, `/reconnect`, `/update-bridge`

## Chat, Files & Rich Preview

- **Markdown rendering**: Chat messages render headings, lists, tables, blockquotes, inline code, and syntax-highlighted fenced code blocks natively. Keep mobile replies concise and well-structured when helpful.
- **Touched files list**: Files read, written, edited, or linked via `file://` URLs appear in a collapsible file list below your message. Files modified by shell commands inside the workspace are also detected automatically (up to 30 per turn).
- **Rich preview**: Markdown files (`.md`, `.markdown`, `.mdx`, `.mkd`) open directly in Orbit's rendered **Preview** mode when tapped from Chat or Files, with one-tap switching between `Vis`, `View`, `Hex`, and `Term`.
- **Built-in Editor**: Tapping `Edit` on a file opens Orbit's Editor tab, which supports:
  - **Vis**: syntax-highlighted visual text editor with find, undo/redo, and line wrap
  - **View**: rendered preview for supported formats (currently Markdown)
  - **Hex**: virtualized hex + ASCII byte editor (up to 2 MB)
  - **Term**: full PTY terminal editor (`$VISUAL` / `$EDITOR` / `micro` / `nano` / `vim`)
- **Default device apps**: Tapping non-previewable files in Chat (or the external-open button in Files) opens them in the device's default app.

## Shell & TUI Integration

- Orbit has **Chat**, **Files**, **Editor**, and **Shell** tabs.
- The **Shell** tab supports multiple independent persistent login shells as well as switching directly to the active agent's CLI TUI.
- Running `orbit-edit <file>` in an Orbit Shell tab (or in Termux) opens `<file>` directly in Orbit's Visual editor.

## Interactive Turns & Approvals

- Users can **queue follow-up messages** while a turn is running.
- In `manual` mode, tool permission requests and `AskUserQuestion` prompts render as interactive cards directly above the composer.

## Bridge Environment

- The bridge runs either locally on the user's **Android phone (Termux)** or on a **PC** (Windows/Linux/macOS), optionally over an encrypted HTTPS/WSS LAN link.
- On **Termux**, agent commands run with `$PREFIX/bin/bash` and `USE_BUILTIN_RIPGREP=0` (using Termux's `rg`).
- **Cloud & Config Sync**: Conversations can be saved to Git-backed Cloud locations (`~/.orbit-cloud`), and agent configurations can sync across devices via Settings -> Sync.
