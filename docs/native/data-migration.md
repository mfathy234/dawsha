# Moving from Dawsha to Dawsha Native

Reference: released app 1.16.6. Released profile: `%APPDATA%\Dawsha` (`DAWSHA_USER_DATA` overrides it). Native folder: `%LOCALAPPDATA%\DawshaNative` (`DAWSHA_NATIVE_HOME`).

Entry: Settings > Import > "Bring everything over from Dawsha", and the same button in the setup guide. The logic is in `native/crates/migrate`.

## Inventory

### Copied by the import

| Released store | Format | Native | Rule |
| --- | --- | --- | --- |
| `settings.json`: projects, names, saved layouts, saved prompts, highlight rules, preferences, companion and its counters, Home layout, Mini settings, reviewed comments (`reviewDrafts`), tasks, Home to-dos and notes, ticket notes, kept sessions, spending limits | JSON, `version` 2 | `settings.json` | A value already changed here stays. Lists gain what they lack. |
| `settings.json`: open panes (`workspace`) | same | named layout "Open in Dawsha" | Nothing starts until the layout is opened. |
| `settings.json`: `scheduledRuns`, `queuedPrompts` | same | same keys | Schedules arrive switched off. Unfinished queued prompts arrive as failed, to be retried by hand. |
| `layout-snapshots.json` | array, no version | same | Added by time. 48 are kept; native ones are never dropped. |
| `notification-history.json` | array | same | Added and renumbered. 200 are kept. |
| `shell-history.json` | object by project id | object by project folder | Added. 500 per project. |
| `db-connections.json` | `version` 1, secrets encrypted | same | Added by id without the secret. Passwords are entered again. |
| `debug-breakpoints.json`, `debug-selected.json` | JSON | same | Added per project and file. |
| `missions/missions.sqlite` | SQLite | same | Missions not here yet are added, paused, with no worker holding a task. Reservations and provider limits stay behind. |
| `local-history/<folder>/<file>.json` | `{entries}` | same | Versions added by id. Native age and size limits apply at the next save. |

### Already shared, nothing to copy

Native reads and writes these in the released profile today: recordings and their titles, saved accounts, usage history, the personal HTTP workspace, agent rules, the TypeScript server approval, the status bridge, the PlantUML file. Project HTTP collections and environments live in the project's `.dawsha` folder. Agent sessions, including Antigravity, live in each agent's own folder.

### Cannot come over

| Released store | Why |
| --- | --- |
| Database passwords and connection strings, saved queries, query history | Encrypted with the released app's key |
| DevOps tokens (`devops-tokens/`), saved encryption keys (`crypto-keys.json`), clipboard history (`clipboard-history.bin`) | Encrypted |
| HTTP history, tabs, cookies, local variable values, responses (`http/<key>/`) | Encrypted |
| Browser storage: chat input history, effort per session, reviewed comment counts, board filters, recent commands, diff layout | Chromium's LevelDB; needs an exporter in the released app |
| Relay chats (`settings.relays`) and handover files (`relay/`, `handoffs/`) | Native has no store for relays |
| Trusted run configurations (`debug-trust.json`), trusted HTTP environments, paired devices (`remote-devices.json`) | Trust is given again here, on purpose |
| Full access, agent control, agent HTTP and mission access, remote access, startup, presets, shell and program paths, run commands, worktree setup, checks, pull request merging, clipboard capture | An import never turns on something that acts or starts programs. Automatic account switching arrives as "suggest", restarting tabs as "ask". |
| Recording limits, window and pane sizes, profiler traces, test results, pasted images, logs, downloaded tools | Specific to the machine or rebuilt |

## How it stays safe

1. The released profile is only read. Nothing in it is written, renamed or locked. SQLite is only opened on a copy.
2. Ticked stores are copied to `import/staging/` with `manifest.json` (source, counts, sizes, SHA-256) and each copy is read back.
3. Native files that will change are copied to `backups/<date>/`, then each is replaced by a temporary file and a rename. Mission rows are added in one transaction.
4. `import/journal.json` lets the next start finish a stopped import, or take it back. A failed write takes the earlier ones back at once.
5. "Undo import" names what goes back. A file changed since the import is first copied to `backups/<date>/after-import/`. Undo covers the last import that changed something; older backups stay on disk.

A damaged, too large or newer store is skipped with a sentence and the others are brought.

## Going back to Dawsha

The import leaves the released profile untouched, so opening Dawsha again works.

Using Dawsha Native at all does write to the shared stores listed above. In particular, sessions recorded in native go into Dawsha's recordings folder, and native's recording limits delete old recordings there. Personal HTTP requests edited in native are edited for both.

Made only in native, and how to take it along:

| What | How |
| --- | --- |
| Projects, layouts, prompts, highlight rules, preferences | Settings > Import > Export settings, then import that file in Dawsha |
| Recordings, personal HTTP workspace | Already in Dawsha's folder |
| Project HTTP collections | In the project folder |
| Mission plans | Branches and merged work are in the repository; the mission list itself does not travel back |
| Connections, passwords, history, snapshots, notifications, file versions | Stay in the native folder; enter or recreate in Dawsha |

Do not run both apps on the same project's schedules or worktrees at once.
