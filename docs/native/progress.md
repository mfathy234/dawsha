# Native port progress

Where Dawsha 2.0.0, the app in Rust, stands against Dawsha 1.16.6. Row by row: [feature-ledger.md](feature-ledger.md), made from `ledger-status.json` by `node scripts/native-ledger.cjs`.

Of 468 calls, commands, tools and routes: 452 done, 3 partly, 0 missing, 13 not needed (plumbing of the released app). These come from reading the code and finding how a person reaches each one, not from using the app.

## Milestones

| Milestone | What it covers | State |
|---|---|---|
| 0. Reference | the released build, the feature ledger | ledger checked against 1.16.6 |
| 1. Risk prototypes | terminal and reconnect, editor and text input, packaging, companion | built |
| 2. Daily driver | terminals and sessions, resume, recordings, accounts, usage, status, notifications, layouts, chat and relay, Mini window, tray, Pip, settings | features in |
| 3. Workspace | Git, worktrees, checkpoints, pull requests and work items, Missions, services, schedules, Docker, logs, Home | features in |
| 4. Files and IDE | explorer, editor, search, local history, navigation, language servers, debugger, tests, profiler | features in |
| 5. Connected tools | HTTP, databases, MCP servers, crypto and developer tools, browser, previews, diagrams, remote access, CLI | features in |
| 6. Release parity | packaging, portable mode, update channels, accessibility, data import and going back, removing Dawsha 1, measurements | built; waits for the owner's test and the release |
| 7. Other platforms | macOS and Linux | optional, not started |

"Features in" does not mean the milestone's exit condition is met: a week of real use, long soak runs and the planned measurements have no recorded result.

## What is left

Partly:
- A terminal path outside the project folder is not a link.
- Process memory shows in the pane footer only: no details on hover, and reading does not pause while the window is minimised.
- The notice "the agent did not start" has no switch in Settings.

Also left for milestone 6, outside the ledger:
- Trials with real agents, a phone, database servers and the installer.
- Measurements not taken yet: a hidden window and the hardware matrix.
- A code-signing certificate: the installer is not signed.

## Measured

Release build of 2026-12-23 on one PC, with a stand-in agent, over 60 seconds. Memory is private memory; processor use is of one core.

| | Window | Supervisor |
|---|---|---|
| One agent working | 182 MiB, 8 % | 6 MiB, 1 % |
| Nine agents printing | 203 MiB, 18 % | 109 MiB, 4 % |

The released app, 1.16.6, took about 1,040 MiB and 78 % with nine agents printing on the same PC. Most of the window's memory belongs to the graphics driver: drawn in software it takes about 20 MiB.

## Checked only in pictures, or only by tests

Screens were compared with the released design as pictures drawn without a window. Tests run on GitHub. There is no record of a person confirming these in the running app, so try them before relying on them:
- terminals with real Claude Code, Codex and Antigravity sessions over a working day, and a relay across all three
- toasts and their Allow and Deny buttons, tray, taskbar badge, jump list, Mini window
- file drop, clipboard, Arabic text in the terminal, chat and editor, keyboard only use, screen scaling
- the built-in browser and HTML previews, PlantUML, debugger, language servers, profiler
- database servers, remote access from a phone over the tunnel
- the installer, the uninstaller and an in-app update

## Different on purpose

- It installs beside Dawsha 1, in `%LOCALAPPDATA%\Programs\NativeDawsha`, with its own data folder, startup entry and command pipe. It is called "Dawsha 2" until Dawsha 1 is removed.
- Updates come only from releases of version 2 and later.
- Terminals run in a separate supervisor program; the window talks to it.
- The interface is drawn natively, so it can differ in small ways from the released screens.
- The resume list covers the released list calls; the unused ones were not ported.
- A phone's terminal size is accepted and the desktop size is kept, as in the released app.

## Design system

Screens are built from one component library, `native/crates/desktop/src/ui/` (spec: [design-system.md](design-system.md)). `DAWSHA_NATIVE_LAYOUT=gallery` shows every component, and `tests/design_system.rs` stops a rebuilt screen from styling widgets itself.
