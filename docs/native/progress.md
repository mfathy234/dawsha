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

## Audit of 2026-12-21

Milestones 2 to 4 were marked complete too early. Every Electron feature was then compared with the native code. A feature counts as done only when a person can use it in the window.

| Milestone | Done | Partly done | Missing | Not needed | Unsure |
|---|---|---|---|---|---|
| 2: daily driver | 37 | 72 | 25 | 6 | 0 |
| 3: workspace | 51 | 51 | 34 | 1 | 1 |
| 4: Files and IDE | 43 | 23 | 21 | 0 | 0 |

The counts are from the day of the audit; work since then has closed some of the gaps. Milestones 2 to 5 stay open until the rest are closed. A review of every screen's design comes after that, then milestone 6.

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

Every row above is `wip` until it has an acceptance test matching the Electron one. The largest gaps: adding and renaming accounts, account limit warnings, editing instruction files, most notification types, Mini window actions, the full resume list, recording replay, and the "In this chat" tab.

## Milestone 3: workspace (in progress)

| Area | Status | Native code | Test |
|---|---|---|---|
| Home board | wip | Home layout: counts, session cards, Pip, recap, usage, Limits (Claude, Codex, Antigravity), Up next, Day, Needs you with quick replies, pull requests | desktop `tests/home*.rs` |
| Missions | wip | Missions layout: list, board, New mission, Start / Pause / Resume / Stop / Retry / Recover / Handoff / Edit plan / Inspect diff / Merge (each asks first); workers start with quota from all three agents | desktop `tests/missions_*.rs`, missions crate tests |
| Services | wip | Services layout: run commands, Start / Stop / Restart, CPU and memory history, logs, dev ports with Free this port, outdated packages | desktop `tests/services_ui.rs`, services crate tests |
| Delivery | wip | Delivery layout: pull requests and work items, PR details, unread comments, merge when green; PR state and Fix CI on agent panes; Clean up worktrees; sessions in a new worktree | desktop `tests/delivery*.rs`, `tests/pr_watch_ui.rs`, `tests/worktree_launch.rs` |

In progress: branch picker and setup command, start session from a work item, PR notifications, containers / environments / performance pages, run-to-port attribution, Home ports widget.

Library crates behind these screens (each with tests ported from the Electron ones): `dawsha-workspace`, `dawsha-missions`, `dawsha-devops`, `dawsha-services`, `dawsha-git`, `dawsha-turns`, `dawsha-timeline`, `dawsha-recap`, `dawsha-sessions`. From milestone 2: `dawsha-store`, `dawsha-recordings`, `dawsha-skills`, `dawsha-status`, `dawsha-usage`, `dawsha-chat`, `dawsha-accounts`, `dawsha-system`, `dawsha-agents`.

## Design system (in progress)

Every screen is being rebuilt from one component library, `native/crates/desktop/src/ui/` (spec: `docs/native/design-system.md`), so the native app matches the current Electron design. `DAWSHA_NATIVE_LAYOUT=gallery` shows every component.

| Piece | Status | Notes |
|---|---|---|
| Foundations | done | Geist, JetBrains Mono and Arabic fonts bundled; 86 line icons; spacing, radius, size and type tokens; theme colours as the Electron app shows them at run time |
| Components | done | buttons, split button, icon buttons, chips, counters, striped bars, segmented controls, tabs, fields, switch, checkbox, code editor, list rows, settings rows, cards, anchor cards, tiles, menus, toasts, dialogs with named confirmations, empty, loading and error states, page and sidebar layout, terminal pane frame |
| Motion | done | hover and press ease (100 ms); one selection indicator slides for views, segments and tabs (160 ms); menus, dialogs and toasts rise in, dialog scrims fade (160-200 ms); the switch thumb slides; reduced motion makes all of it instant |
| Screens on it | wip | top bar, session list, Home (all cards), terminal panes, Databases; Missions, Services, Work, Settings and the side panel in progress; Files, HTTP, Tools, chat and dialogs next |

`tests/design_system.rs` fails if a rebuilt screen styles iced widgets itself; the list of screens not yet rebuilt may only shrink.
