# Native port progress

Where Dawsha Native stands against the released app, version 1.16.6. Row by row: [feature-ledger.md](feature-ledger.md), made from `ledger-status.json` by `node scripts/native-ledger.cjs`.

Of 468 calls, commands, tools and routes: 428 done, 24 partly, 3 missing, 13 not needed (plumbing of the released app). These come from reading the code and finding how a person reaches each one, not from using the app.

## Milestones

| Milestone | What it covers | State |
|---|---|---|
| 0. Reference | the released build, the feature ledger | ledger checked against 1.16.6 |
| 1. Risk prototypes | terminal and reconnect, editor and text input, packaging, companion | built |
| 2. Daily driver | terminals and sessions, resume, recordings, accounts, usage, status, notifications, layouts, chat and relay, Mini window, tray, Pip, settings | features in; ledger gaps below |
| 3. Workspace | Git, worktrees, checkpoints, pull requests and work items, Missions, services, schedules, Docker, logs, Home | features in; ledger gaps below |
| 4. Files and IDE | explorer, editor, search, local history, navigation, language servers, debugger, tests, profiler | features in; ledger gaps below |
| 5. Connected tools | HTTP, databases, MCP servers, crypto and developer tools, browser, previews, diagrams, remote access, CLI | features in; ledger gaps below |
| 6. Release parity | packaging, portable mode, update channels, accessibility, data import and going back, measurements, staged use | not finished |
| 7. Other platforms | macOS and Linux | optional, not started |

"Features in" does not mean the milestone's exit condition is met: a week of real use, long soak runs and the planned measurements have no recorded result.

## What is left

Missing:
- A pane does not show how much memory its session's processes use.
- "Continue in another agent" does not show where the earlier conversation was saved (no Copy path, no Show in folder).
- A debugger download cannot be cancelled.

Partly, in the order a person would meet them:
- `dawsha` is not put on PATH by the installer, so the 11 typed commands work only through the full path of `dawsha.exe`.
- A chat message queued while the agent works gets no checkpoint, so it has no Undo or Rewind.
- A terminal file path opens only in Files: no open in the default app or VS Code, no copy path.
- "Continue in another agent" does not list the changed files.
- The editor has no changes view against main, and a deleted file cannot be opened from it.
- Discard works on one file at a time.
- A commit's details show neither author email nor committer, and only the file you came from can be opened.
- Files move through a dialog, not by dragging.
- Merging an editor conflict does not keep both sides in Local History.
- Worktree clean-up can miss branches that were merged on GitHub.
- Remote access has no field for the email that receives the one-time PIN.
- Turning on live session info does not name the status line command it replaces, or say first that the settings file cannot be read.
- Unsure: CLI and remote notices may not appear as messages in the window.

Also left for milestone 6, outside the ledger:
- Bringing data over from the released app (today: settings only) and going back.
- Installer safety, portable mode, Stable and Preview channels, a release workflow.
- The screen by screen design review, and accessibility.
- Measured size, memory and speed; the hardware matrix; staged use before it becomes the default.

## Checked only in pictures, or only by tests

Screens were compared with the released design as pictures drawn without a window. Tests run on GitHub. There is no record of a person confirming these in the running app, so try them before relying on them:
- terminals with real Claude Code, Codex and Antigravity sessions over a working day, and a relay across all three
- toasts and their Allow and Deny buttons, tray, taskbar badge, jump list, Mini window
- file drop, clipboard, Arabic text in the terminal, chat and editor, keyboard only use, screen scaling
- the built-in browser and HTML previews, PlantUML, debugger, language servers, profiler
- database servers, remote access from a phone over the tunnel
- the installer, the uninstaller and an in-app update

## Different on purpose

- A separate preview app, "Dawsha Native (preview)", installed beside the released one, with its own data folder, startup entry and command pipe.
- Updates come only from `native-v` releases.
- Terminals run in a separate supervisor program; the window talks to it.
- The interface is drawn natively, so it can differ in small ways from the released screens.
- The resume list covers the released list calls; the unused ones were not ported.
- A phone's terminal size is accepted and the desktop size is kept, as in the released app.

## Design system

Screens are built from one component library, `native/crates/desktop/src/ui/` (spec: [design-system.md](design-system.md)). `DAWSHA_NATIVE_LAYOUT=gallery` shows every component, and `tests/design_system.rs` stops a rebuilt screen from styling widgets itself.
