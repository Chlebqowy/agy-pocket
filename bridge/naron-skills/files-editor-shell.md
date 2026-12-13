---
name: files-editor-shell
description: Naron's Files, Editor (Vis/View/Hex/Term) and Shell tabs, their buttons, limits and keyboard shortcuts, plus naron-edit. Use when the user asks how to browse, open, edit or link files, or how to use the shell or an agent's TUI.
---

# Files, Editor and Shell tabs

The main tab bar is "Chat", "Files", "Editor", "Shell". On narrow screens only the icons show.

All three of these tabs share one toolbar style:
- **Portrait:** buttons wrap onto several lines.
- **Landscape:** buttons sit on one row that scrolls sideways.

## Files

Files browses the folders of the **bridge** machine (Termux or the PC), not the phone's shared storage. To reach shared storage, go to `~/storage/shared` after `termux-setup-storage`.

**Toolbar:**
- "Home" goes to the bridge's home folder. "Up" goes to the parent folder.
- "Shell" opens a shell in the folder on show.
- "File" and "Folder" open an inline field to create one. "Create" or Enter confirms it.
  - A new file opens in the editor.
  - A new folder is entered.
- Up to 3 chips for recently opened files.
- A path bar ("~/projects") with "Go".

**Listing:**
- Folders come first, then files. Dotfiles are sorted last.
- `.git` and `node_modules` are never listed.
- At most 120 folders and 300 files are shown.
- There is no hidden-files toggle.
- Names are coloured by the host's `LS_COLORS` (by type and extension): Naron's Termux appearance colours when applied, else the bridge's own environment.

**Folder rows** have one button, "Open a shell in <folder>": a new shell tab there. On a host with a single shell that is already running, the `cd` command is typed for the user to send.

**Tapping a file name:**
- Markdown (`.md`, `.markdown`, `.mdx`, `.mkd`) opens Editor in **View** (preview).
- Files with syntax-highlight support open in **Vis**.
- Anything else opens in the phone's default app.

**Row buttons** (icon only; the tooltip says which is which):
- **Open:** opens the file in the device's default app.
- **Link:** adds `File: "<path>"` to the chat draft and switches to Chat. This is how users point the agent at a file.
- **Edit:** opens the Vis editor, even for Markdown.
- **Trash:**
  - The first tap arms it (a red check), and the second moves the file to `~/.naron-trash`.
  - Files only, not folders.
  - It is refused while that file is open in Editor.

**Hardware keys:**
- arrows or `j`/`k` move
- Enter or `l` opens; Backspace or `h` goes up
- `e` edit, `o` open, `c` link to chat
- Delete trashes (press twice)
- `n` new file, `m` new folder, `r` refresh, `t` shell in this folder, `T` shell in the highlighted folder

## Editor

With nothing open it shows "No file open". Files can be opened from:
- Files
- tapping a file in a chat message
- the recent chips
- `naron-edit`
- `/edit <path>`

**Modes** (segmented control `Vis | View | Hex | Term`; View shows only for Markdown):
- **Vis:** the text editor.
  - Line numbers, find, undo/redo (100 steps), Indent/Dedent, Dup (duplicate line), Wrap.
  - Syntax highlighting is always on while editing (first 4000 lines). Wrap is on by default; turning it off scrolls long lines sideways.
  - "A−"/"A+" zoom (8–24 pt); pinch also zooms.
- **View:** rendered Markdown. Text can be selected and copied.
  - Vis and View switch live and keep the draft.
- **Hex:** a byte editor with hex and ASCII columns (16 bytes per row, or 8 or 4 when the screen is too narrow).
  - Tap a cell to edit it.
  - "+00" appends a byte, "Del" deletes one.
  - A command input works with five buttons (Enter repeats the last one):
    - "Go": offset `255`, `0x1F`, `+16` or `-16`.
    - "Find": `DE AD` (also `0xDE,0xAD`) or `"text"`; wraps to the start.
    - "Ins": inserts such bytes or text before the selected byte.
    - "Fill": `byte [count]`, e.g. `FF 16`, overwrites from the selected byte, growing the file at its end.
    - "Cut": truncates to the given length (a longer one pads with zeros); empty cuts from the selected byte on.
  - It has its own undo.
- **Term:** opens the file in a terminal editor, chosen in Settings → Editor. Auto follows `$VISUAL`/`$EDITOR`, otherwise micro, nano, nvim or vim.
  - Extra keys: Save, Quit, Undo, Redo, Find, Esc, arrows.
  - Text typed in the input bar goes to the editor. "Kbd" types directly.
  - Tapping the editor badge opens Settings → Editor.

**Toolbar:** "Close", mode switch, filename (● when unsaved), Find, Undo/Redo, the text tools, zoom, "Reload", and "Save" (shows "Saving…", then "Saved").

**Find bar:**
- "Find or :line". Type text, or a number (or `:N`) to jump to that line.
- ↑ and ↓ (or Enter) step through matches.

**Footer:** file type, "Ln a/b", bracket match, Wrap, zoom, and the save state ("Saved" / "● Modified") with the path.

**Limits and errors:**
- Files over 2 MB can't be opened in Vis or Hex.
- A file with NUL bytes or that isn't UTF-8 shows "Cannot open in this mode", with "Retry", "Open in hex editor" and "Open in terminal editor".
- Load or save errors show "Could not load/save file". If the bridge is offline, the message is "Connect to a bridge to load this file."

**Unsaved changes:**
- Naron won't open another file, or switch to or from Hex or Term, until the current one is saved ("Save the current file before…").
- The **"Close" button discards unsaved changes without asking**. Tell users to Save first. Ctrl+Q is guarded.

**Keys:** `Ctrl+S` save, `Ctrl+F` find, `Ctrl+Z`/`Ctrl+Y` undo/redo, `Ctrl+D` duplicate line, `Ctrl++`/`-`/`0` zoom, `Ctrl+Q` close.

## Shell

A real terminal (VT100, 1500 lines of scrollback) on the bridge machine.

**Toolbar:**
- **"Shell" / "<Agent> TUI":** switches between a login shell and the selected agent's own terminal UI (`agy`, `claude`, `codex` or `kimi`). Local models have no TUI.
  - The agent TUI is useful for things the chat doesn't expose, such as Kimi sign-in or agent-native menus.
- **"+ Shell":** opens another persistent shell.
  - With two or more shells, a "Shell N ▾" picker appears.
  - "Close tab" detaches a shell (not Shell 1).
  - Needs a bridge that supports multiple shells.
- **"Kbd":**
  - Off: you type into an input bar ("Command…") and send whole lines. Sending it empty sends Enter.
  - On ("Kbd: ON"): keys go straight to the terminal.
- **"Ctrl":** a sticky modifier for the next key (e.g. Ctrl, then R for history search).
- **Extra keys:**
  - Shell: Ctrl+C, Tab, Esc, arrows, Enter. Tab sends the draft and then switches to direct mode so Bash completion works.
  - Agent TUI: Ctrl+K (approve), Ctrl+C, Esc, Tab, arrows, "/model", "/usage", Enter, Ctrl+L.
  - These keys, plus Kbd and Ctrl, hide when a hardware keyboard is connected.
- **"A−"/"A+":** zoom; pinch also zooms.
- **"Restart":** restarts the process.
- **"Bash"** (shell tabs, only when the default shell is not Bash): switches the shell tabs between the default shell and Bash.

**Scrolling:** drag to scroll back. The "↑ N lines" badge jumps back to the prompt.

**Copy and paste:**
- Text in the terminal grid can't be selected.
- Paste through the input bar (a normal Android text field), or with `Ctrl+Shift+V` on a hardware keyboard.

**Prompt:** Naron's Bash prompt shows `path · git branch (changes) · language ❯`.

**When the process ends:** a strip shows "Session ended (exit N)." with Restart.

## naron-edit

`naron-edit <file>` opens a file in Naron's Editor (Vis).
- **In an Naron Shell tab:** it's a shell function.
- **In the Termux app:** it's a script that brings Naron to the front, switches to the Phone bridge and opens the file.

Agents can suggest it as a quick way for the user to look at or edit a file.
