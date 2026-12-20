# Native port progress

What Dawsha Native covers so far, against [feature-ledger.md](feature-ledger.md) (generated, not edited by hand). `wip` means the native app has it but not yet everything the Electron call does; `parity` means an equivalent acceptance test passes on native.

## Milestone 1: terminal core (done)

| Ledger feature | Status | Native code | Test |
|---|---|---|---|
| `spawn` | wip | supervisor `Spawn` message, `session.rs` | supervisor `tests/agents.rs` (real shell, Claude Code, Codex, Antigravity) |
| `write` | wip | `Input` message | `tests/server.rs`, `tests/agents.rs` |
| `resize` | wip | `Resize` message, `layout.rs` | `tests/layout.rs` |
| `onData` | wip | `Snapshot` and `Delta` messages | `core/tests/diff.rs`, terminal `tests/parity.rs` |
| `onExit` | wip | `Exit` message; ended panes stay until dismissed | `tests/session.rs` |
| `listSessions` | wip | snapshots of every session on attach | `tests/server.rs` (reconnect) |

## Milestone 2: daily driver (in progress)

| Ledger feature | Status | Native code | Test |
|---|---|---|---|
| `kill` | wip | `Kill` message; close asks first, naming the session on the message and the button | desktop `tests/app.rs` |
| `onCloseCheck` | wip | the same confirmation, turned off in Settings | desktop `tests/app.rs` |
| `writeClipboard` | wip | selection copy (Ctrl+Shift+C, or Ctrl+C while text is selected), Claude rows copied in reading order | desktop `tests/selection.rs`, `tests/app.rs` |
| `getSettings` / `updateSettings` | wip | `settings.json` in the data folder: theme, font size, shell, close confirmation | desktop `tests/settings.rs`, `tests/app.rs` |
| scrollback (no ledger row: inside xterm) | wip | `Scroll` / `Scrolled` messages, mouse wheel, Shift+PageUp/PageDown | terminal `tests/screen.rs`, desktop `tests/app.rs` |
| programs end with the supervisor (no ledger row) | done | kill-on-close job object | supervisor `tests/jobs.rs` |
| colours and attributes (no ledger row: inside xterm) | wip | style runs in snapshots and deltas; 16-colour theme, xterm 256, true colour | core `tests/style.rs`, terminal `tests/screen.rs`, desktop `tests/paint.rs` |
| `pickFolder` / `checkFolder` | wip | folder button: recent folders and the Windows picker; the supervisor refuses a missing folder | desktop `tests/recent.rs`, `tests/app.rs`, supervisor `tests/server.rs` |
| layouts (Grid / Focus) | wip | Focus shows one session; Ctrl+Tab cycles | desktop `tests/app.rs` |
| `listResumable` | wip | Resume menu: Claude Code and Codex sessions saved for the current folder, newest first, titles read the same way as the Electron app; a click resumes it in a new pane | agents `tests/claude.rs`, `tests/codex.rs`, `tests/scan.rs` |
| `listAgySessions` | wip | Antigravity sessions in the Resume menu | agents `tests/agy.rs`, `tests/scan.rs` |
| tray (no ledger row: inside miniWindow) | wip | tray icon: Show Dawsha, Quit; tooltip counts waiting sessions | desktop `tests/tray.rs` |
| `bridgeInstall` / `bridgeStatus` / `bridgeUninstall` | wip | Settings row; same files as the Electron app; asks before editing settings.json | status `tests/bridge.rs`, desktop `tests/app.rs` |
| Shell default (no ledger row) | done | PowerShell 7 only when a real `pwsh.exe` exists; the Microsoft Store placeholder is skipped | desktop `tests/app.rs` |

Ported as library crates, not yet in the window (each has tests ported from the Electron ones):

| Crate | Covers |
|---|---|
| `dawsha-store` | `shellHistory` / `addShellHistory`, `exportSettings` / `readSettingsImport`, `listLayoutSnapshots` |
| `dawsha-recordings` | `listRecordings`, `readRecording`, `recordingStats`, `deleteAllRecordings`, `setRecordingPaused`, `setRecordingTitle` |
| `dawsha-skills` | `listSkills`, `exportSkill(s)`, `openSkill`, `agentSkillInstall` / `Remove` / `Status` |
| `dawsha-status` | status files, attention, `waitingSessionIds`, permission and menu prompts, busy/idle |
| `dawsha-usage` | `usageReport`, `usageSnapshot`, `usageExport`, `usageExportReveal` |
| `dawsha-chat` | `chatCommands`, `chat.read`, `chat.preview`, `chat.image*`, `todoFeed.*` |
| `dawsha-accounts` (partial) | credential switching, limit warnings, the encrypted account vault |
| desktop `updates` | update pill and status text |

Not started in milestone 2: companion, Mini window, update download, notifications, start with Windows, git status, turn checks.
