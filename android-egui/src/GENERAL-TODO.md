# Orbit Native TODOs

## 2.2

- [x] Document the native visual style in AESTHETIC.md.
- [x] Stabilize the workspace picker animation and its Change label.
- [x] Preserve the original Termux backup and let users choose the pre-reapply snapshot.
- [x] Highlight the open file in Files and share styling across Files, Editor, and Shell.
- [x] Address the native source TODOs for file actions, terminal input, prompt effects, and editor chrome.
- [x] Let the Shell pill switch to the selected agent TUI and add independent Shell tabs.
- [x] Preserve composer typography during overlays, including Android Bold text.
- [x] Verified the native APK on the Nothing test phone and prepared the ARM64 and x86_64 build for upload.

## 2.3

Test 2.2 first. These items are part of the 2.3 work in progress.
  Revisit custom shell prompt separators after the literal characters are verified.
  Optimise vertical space when in landscape mode - put stuff in the same line, reduce padding, 
  Make landscape mode keyboard be able to use the regular composer, inform that floating keyboard is preferred
  Make quick shortcuts split into multiple lines in portrait mode (still scrolled in landscape)
  Add preview mode to the editor, currently only for md (using the markdown.rs already present for agent text), maybe .svg in the future, make those files automatically previewable from the main screen.
  Don't make term editor a seperate button in agents dir
  Make vis/term switcher smaller
  Add a customisable icon per agent color, the default should be the claude one used currently. Reuse the html icon as agy.
  Make the cursor glow actually follow the cursor instead of being centered but don't push it away from that cursor
# 2.4
  Add arrows and modifier keys (ctrl, shift and alt) to the terminal composer
  Add terminal syntax highlighting and completion
  Add replace and micro commands for editor
  Add spacing for find dialog
  Add a customisable icon per agent color, the default should be the claude one used currently. Reuse the html icon as agy.
  Try to set up tts if fine enough TTS can run locally, make it opt-in, same with STT.
  Improve animations, particularly fading ones
  Add a simple way to compile or run tests without invoking the agent (per project, modified automatically by the agent)
  Add a way to link certain lines of code to the agent from the editor    
