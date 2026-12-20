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

## Milestone 2: daily driver (done, in the window)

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
| status pills, waiting count | wip | each agent pane's last 24 rows read every second with the agent rules: Working, Needs you, Idle; tray tooltip | status `tests/rules.rs`, desktop `tests/pane.rs` |
| pane to agent session | wip | supervisor gives each pane `DAWSHA_PANE_ID` and reports pid, start and folder (`Started`); the window matches Claude Code by `sessions/<pid>.json` (live processes only), Codex and Antigravity by their rollouts | supervisor `tests/pane_env.rs`, desktop `tests/pane_session.rs` |
| side panel: Accounts | wip | saved Claude accounts from the Electron vault; Save current, Switch and Remove (both ask, naming the account) | desktop `tests/panel.rs`, `tests/services.rs` |
| side panel: Usage | wip | today and this week, by agent and by project (recent folders) | desktop `tests/services.rs`, usage tests |
| side panel: Skills | wip | installed skills and agents, filters, search, export, Dawsha skill install / update / remove | desktop `tests/skills_tab.rs` |
| side panel: Session | wip | context and the files the focused session wrote | desktop `tests/session_tab.rs` |
| Relay chat | wip | Chat layout: the session as turns, composer to the active agent, slash suggestions, to-dos, handover with catch-up | desktop `tests/chat*.rs` |
| notifications | wip | a toast per waiting prompt while the window is unfocused; click focuses the pane; history in the native data folder | desktop `tests/notify.rs` |
| start with Windows | wip | own Run value `io.github.mfathy234.dawsha.native`, never the Electron entry | desktop `tests/startup.rs` |
| recordings | wip | supervisor records in the Electron format when on (default off); Recordings tab with confirmed delete | supervisor `tests/recording.rs`, desktop `tests/recordings.rs` |
| Mini window, Pip | wip | always-on-top Mini window from the tray; Pip with moods, 60 fps cap, still under reduced motion | desktop `tests/mini.rs`, `tests/companion.rs` |

| live account limits | wip | one accounts service on its own thread; limits refreshed when the Accounts tab opens and every minute while open | desktop `tests/accounts_worker.rs` |
| update download | wip | `native-v` releases only; installer and `.sha256` verified before the "Restart to update" pill; asks first, naming the version | desktop `tests/update_check.rs`, `tests/updates.rs` |

Milestone 2 is complete in the window; every row above is `wip` until it has an acceptance test matching the Electron one.

## Milestone 3: workspace (library crates in progress)

Ported as library crates, not yet in the window (each has tests ported from the Electron ones):

| Crate | Covers |
|---|---|
| `dawsha-workspace` | project files, safe read and save with conflict check, diffs against base and session baseline, containment, worktree cleanup and safe remove, setup, environment copy, session and delivery worktrees |
| `dawsha-missions` | the mission store (SQLite), planning, worker claims, runner, verification gates, merge-back with refusals, recovery, agent bridge |
| `dawsha-devops` | GitHub and Azure DevOps providers, the PR flow, PR watcher with Fix CI and merge, DevOps tokens, a shell-free CLI runner |
| `dawsha-services` (partial) | run commands, process trees, service resources and logs, Docker behind a trait (dev ports, deps and the live sampler still open) |
| `dawsha-git`, `dawsha-turns`, `dawsha-timeline`, `dawsha-recap`, `dawsha-sessions` | git status, turn checks and checkpoints, the session timeline, transcript export and the work recap, the session index |

Library crates from milestone 2 also used by the window: `dawsha-store`, `dawsha-recordings`, `dawsha-skills`, `dawsha-status`, `dawsha-usage`, `dawsha-chat`, `dawsha-accounts`, `dawsha-system`, `dawsha-agents`.
