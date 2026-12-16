<p align="center">
  <img src="src/renderer/assets/logo.svg" width="96" height="96" alt="Dawsha logo: a terminal inside a speech bubble">
</p>

<h1 align="center">Dawsha</h1>

<p align="center"><strong>One window for all your AI coding agents.</strong></p>

<p align="center"><a href="https://dawsha.pages.dev/">Website</a> · <a href="https://github.com/mfathy234/dawsha">GitHub repository</a></p>

<p align="center">
  A desktop app for Windows and Apple Silicon Mac that puts Claude Code and OpenAI Codex CLI side by side in a grid of
  large, readable terminals, one per task, with live status, plan progress and needs-you alerts.
</p>

<p align="center">
  <img src="docs/screenshots/grid.png" alt="Dawsha showing four sessions in a 2 by 2 grid: Claude Code and Codex CLI on four demo projects">
</p>

## Features

- **[Missions](docs/missions.md)** in Agents turns a document, issue, or goal into editable tasks. Select a crew, approve the scope and follow the work through independent review on local branches.
- **Tools** opens the JWT decoder, JSON formatter and comparison, and encryption utilities directly from the main navigation. The command palette can open each tool by name.

- **A grid of real terminals.** 1 to 6+ panes laid out automatically, each a full terminal (xterm.js on `node-pty`) with tabs for more agent sessions or a shell. Maximize any pane, zoom text per project.
- **Two agents, one workflow.** Pick a project and its default agent starts in that folder without a prompt. Switch agent per session with the split **New session** button (Claude / Codex) or Tab in the quick-pick.
- **Agents you keep.** The **Agents** tab is your crew. Each agent has a name, a role, a colour, its own instructions, prompt fields, a model, permissions and the projects it may work in. Eight ship built in (Maya the Lead, Sami, Tarek, Omar, Hana, Lina, Nour and Yara); duplicate one to change it or make your own. Run an agent in any project and pick the model for that run (Claude Fable, Opus, Sonnet or Haiku). Each agent opens as its own page with its purpose, model, last run and a Run button, plus a Live tab while it runs. Each run opens as a normal session titled with the agent's name, like "Sami · PR 8841", and starts lean, without your MCP servers, which was about 40% cheaper in our tests than the same instructions as a skill.
- **Live state on every agent.** An agent's avatar breathes while it works, flashes when it needs you, flashes once when it is done and shows ✕ when it fails, always with a word too. The top bar shows who is on a job, and sessions, the sidebar, Waiting on you and notifications carry the agent's name and avatar.
- **Maya, the Lead.** Give Maya a goal and a project. She proposes a plan (who does what, on which model, at what estimated cost), you approve it, and she runs the agents as normal sessions shown as lanes on a board. She asks you before pushing, merging, posting comments or deleting. Dawsha itself enforces her limits: how many agents run at once (2 by default), a budget per goal ($3 by default) and which agents she may use.
- **Import, convert, hand over.** Import `~/.claude/agents`, your skills and your Codex prompts. In Skills, **Make an agent** turns a skill into an agent and says why for every choice. From **New session**, paste a correlation id with "on dev", a pull request link or a build link, and Dawsha suggests the agent with its fields filled in.
- **A new look, one style.** Dawsha has a new type, colour and spacing system, with Geist and JetBrains Mono bundled so text looks the same on every computer. Buttons, tabs, menus, dialogs, toggles and dropdowns share one style, and the light theme keeps terminal text at least 4.5:1 against its background.
- **Top bar with the pages in it.** Sessions, Agents, Files, Work and Skills sit in the top bar with the page you are on highlighted, next to one usage strip. **New session** sits at the right end with its agent menu and its Ctrl+N hint. The secondary pages are in the **Dawsha** menu.
- **Two session grids.** **Calm focus** (the default) shows one large focused session with the rest beside it. **Mission control** shows equal tiles. Switch in **Settings > Appearance** or from the **Layouts** button beside Grid and Board.
- **An approval card that says what it wants.** A session waiting on you has an orange edge and a card showing the tool, the command and the project, with **Allow**, **Allow always** (when the agent offers it) and **Deny**. Each pane's menu is grouped into 13 items, and the other actions are in the command palette.
- **Arabic in every session.** Replies and prompts in Arabic show joined letters in right-to-left order in Claude Code, Codex and shell sessions and in Replay, with numbers and English words kept in place. Copy, transcripts and find use normal reading order, and the terminal text itself is never changed. A bundled Arabic font and right-to-left text boxes make Arabic look the same on every computer.
- **Know what each session is doing.** Busy and idle state, session names, model, context gauge, cost and git changes in a one-line strip under every pane header. A pane that finishes or waits on a permission prompt gets an amber border, a taskbar flash and a Windows notification.
- **Activity per pane.** Native child-process activity works for Claude and Codex without a mod. An optional Claude ops feed adds plan progress, files and checks. Context and any available 5-hour/weekly limits stay with their own pane.
- **Files view.** A light editor beside your sessions (Ctrl+Shift+E). One button at the top shows the project, branch and worktree. The explorer has Files, Search and Review modes with foldable Changes and Open in sessions sections, read-only files with a Changes toggle, small edits saved with Ctrl+S, and an inspector with the outline and the agents and commits that touched the file. Added lines carry a mark for the session that wrote them. **Send to agent** lists the project's live sessions, or starts a new one with the file, or copies an `@mention`. Markdown and HTML open as previews, images get Compare with main.
- **Search in Files.** Ctrl+Shift+F searches the selected checkout, skips files Git ignores, and supports match case, whole word, regular expression and an include pattern. Results are grouped by file and open at the line.
- **Review agent changes.** Step through the changed files, click a `+` line to comment, and **Send to agent** types every comment, with file and line, into that session's prompt without sending it. Commit… drafts a message with file selection, and Discard file… asks first.
- **Browse worktrees.** Choose a branch and checkout from the Files dropdown. Each checkout keeps its own open files and unsaved edits. Delete files or folders through the system Recycle Bin or Trash with confirmation.
- **Clean up worktrees.** **Clean up worktrees...** in a project's menu or the command palette lists every linked worktree of the project with badges (Merged, Never pushed, uncommitted files, unpushed commits, Locked, In use) and the filters All, Merged & clean and Risky. Merged and clean ones are ticked, risky ones never are and ask once more, and a worktree a session is using cannot be removed. Removal never follows a `node_modules` junction into another checkout, and merged branches can be deleted too.
- **Run your project.** Files detects .NET solutions, startup projects and launch profiles, and Node scripts. Review and start a command in the selected checkout, follow its own output, stop it, or save a custom command when detection needs help.
- **Problems tab.** Errors and warnings from your runs (TypeScript, ESLint, `dotnet build`, Vitest and Jest) show as clickable `file:line` rows grouped by file. Send one, or all of them, to an agent's prompt without sending it.
- **Quick open.** Ctrl+P finds a file from anywhere, terminals included, with a preview: Enter opens it in Files, Alt+Enter adds it to the prompt, Ctrl+Enter opens it in VS Code.
- **Arrange panes your way.** Drag the borders between panes to resize them, drag a pane by its header or a tab along its strip to reorder, or use the **Move pane** button and the keyboard. Pin a pane so it stays beside whichever pane you maximize. Switch panes with **Ctrl+Tab**, jump to one with **Ctrl+1** to **Ctrl+9**, or to the next one waiting on you with **Ctrl+Shift+J**.
- **Resume where you left off.** Open panes come back on the next start, each agent resumes its own session id. The **Resume** picker (Ctrl+Shift+R) lists earlier sessions of all three agents across your projects, newest first, with search, an agent filter, a project filter and a preview of the first prompt and the last reply.
- **Find work across sessions.** Search prompts and replies in the Resume picker. Leave **Search all projects** unchecked to search one project, or check it to search every project.
- **Keep closed sessions in Projects.** Closing a pane keeps its resumable sessions under that project in the left sidebar. Resume one there or use its Remove button to clear it from Dawsha's list; the agent transcript stays on disk. Open sessions also have a Close button in the sidebar.
- **Work dashboard.** See the tickets and sessions you worked on today, this week or this month, per project, typed Feature, Bug, Other or Conversation, with exact active time, your own ticket names and links, and a Copy summary for standups.
- **Remote Control (Beta).** Enable Remote Access in Settings to pair your own browser with this running Dawsha installation. The app creates a temporary Cloudflare Quick Tunnel; what a phone can do is a set of separate opt-in permissions, enforced on the PC, and paired phones can be removed at any time (the page asks first and names the phone).
- **Remote Access you can read.** The page says plainly whether your phone can reach this PC, notices a dropped tunnel in about ten seconds, offers **Reconnect** and can reconnect on its own and tell you when the link changes. It also shows how to connect a phone, your phones, what a phone can do and a log of recent activity.
- **Agents on your phone.** The phone app has an Agents tab: run one of your agents on your PC, and follow who is on a job and the goal Maya is working on. It sits behind a **Run agents** permission that is off by default. The phone app has real agent logos, filled cards, big buttons and a light theme.
- **A project-tree sidebar.** Projects list their sessions by task name, with a Waiting on you block at the top that lists sessions blocked on you across projects. Projects with open sessions sit on their own cards, pinned projects come next, and projects without sessions fold into a quiet "No sessions · N" list with their branch. A project whose folder moved offers **Locate** instead of breaking. Drag a project to reorder, sort, filter (Ctrl+Shift+O), or use the narrow rail with its flyout.
- **Limits and accounts.** The usage meter names its agent. Its popover lists Claude and Codex limits with how old each reading is, including Codex's 5-hour and weekly limits, and the signed-in email and plan under each agent (read from local files).
- **Switch Claude accounts.** Save each Claude login once, then switch from the limits popover, Settings > Accounts or the command palette. Dawsha suggests a switch when the active account nears its limit (or switches by itself, if you choose), shows each account's last 5-hour and weekly readings, and can resume open Claude tabs on the new account. See [Claude accounts](#claude-accounts).
- **Resize the Projects panel.** Drag its edge or focus the divider and use the arrow keys; Dawsha remembers the width between launches.
- **Task history.** The Projects > Tasks tab groups related sessions, a task goal, notes and commit references in a dated history that remains after sessions close.
- **Keyboard shortcuts sheet.** **Ctrl+/** lists every shortcut, grouped and searchable.
- **A command palette.** **Ctrl+K** searches your open sessions, actions, projects and layouts in one list and runs what you pick from the keyboard.
- **Saved layouts.** Save the current panes under a name and bring the same setup back later, resuming each agent's session, from the **Layouts** menu, the palette or `dawsha open <layout>`.
- **Ask two agents.** Send one prompt to two agents at once, each optionally in its own git worktree, watch them side by side and keep one, keep both or diff them.
- **Continue in another agent.** Hand a session over to Codex or Claude with an editable summary of the goal, the files touched, what is done and left, the last error and the recent output.
- **Cost and time at a glance.** Every pane shows how long its session has run and its tokens (and cost for Claude Code), and each project in the sidebar shows today's total.
- **Export a transcript.** Save a session as Markdown or HTML with its prompts, replies, tool calls and the files it changed.
- **Paste screenshots.** Ctrl+V with an image on the clipboard hands it to the agent in the focused tab.
- **Commit and push from the pane.** Review a session's changed files with their diffs, then **Commit** the ones you check or **Commit and push** in one step, or discard them after a confirmation that names each file (Ctrl+Shift+G).
- **Git at hand.** Pull, fetch, switch or create a branch, stash and apply a stash from the palette or by clicking the branch in a pane header, which also shows how far ahead or behind it is.
- **Project instructions.** Edit a project's `CLAUDE.md` and `AGENTS.md` in the Projects view, and keep one shared block of instructions in sync across all three.
- **Context warnings.** The context gauge turns amber at 80% and red at 90%, and a full session offers **Compact** before it runs out.
- **Drop files into a terminal.** Drag files from Explorer onto a pane to type their paths for the agent.
- **Find in the terminal.** **Ctrl+Shift+F** searches a pane's output with match case, whole word and regex, and steps through the matches.
- **Work with the output.** Ctrl+click a file reference to open it with its matching app (images in Photos, HTML in your browser); scripts and executables are revealed in Explorer. Jump between prompts with **Ctrl+Up** and **Ctrl+Down**, copy the last reply (**Ctrl+Alt+C**) or the prompt you are typing (**Ctrl+Alt+P**), and clear the scrollback.
- **Highlight rules.** Lines with errors, warnings or passing tests are tinted in every pane; change the words and colors in Settings.
- **Open in your editor.** Every pane header has an **Open in VS Code** button, and the pane menu opens the folder's `.sln` in **Visual Studio** when there is one. The menu shows each action's icon and shortcut.
- **Usage.** Tokens per day by agent, tokens and Claude Code cost by project and agent, and a history of your 5 hour and weekly limits, read from the agents' own folders.
- **A `dawsha` command.** Run `dawsha .` in any folder to add it as a project and start its agent, `dawsha resume --last` to pick up the newest session, `dawsha open <layout>` to bring a saved layout back, or `dawsha ls` to list your projects, all from the terminal you already have open.
- **A short first run.** On a fresh install a two-step setup adds your first project and shows which agent CLIs are installed. It stays closed once you dismiss it and can be reopened from the Theme popover.
- **Install and update the agents.** **Agent tools** (in the **Dawsha** menu) shows the installed and latest version of each CLI and runs the install or update in a visible shell tab. Choose per agent whether sessions start with full access, on by default for Claude Code and Codex.
- **Skills and agents inventory.** The **Skills** tab separates installed skills from agent definitions across user, plugin and project locations. Filter by AI provider, then open, copy a path or export an item to a folder you choose.
- **Sessions board.** Switch the Sessions view from Grid to Board (Ctrl+Shift+B) for four columns: Needs you, Working, Done to review and Reviewed. Cards move by themselves as sessions change. Allow or Deny a permission prompt on the card, drag a finished session to Reviewed, click a card to peek at its live terminal and send a reply, and filter by project and agent.
- **What this chat used.** **Ctrl+Alt+I** opens the **In this chat** tab of the Side panel for the focused Claude or Codex session: its to-do list, the connectors (MCP servers) it called with every call, the files it read, edited or created as a tree marked **C**, **E** and **R**, and the skills it ran. It updates while the session works. See [What this chat used](#what-this-chat-used).
- **Session timeline.** Ctrl+Shift+T lists every prompt, edit, command, test run and approval of a session, with filters, search, insights (files touched most, commands run, test runs) and a Markdown export. **Ctrl+Alt+F** searches the timelines of all your sessions, including closed ones, and opens a match read only at the exact point.
- **Replay.** Recorded terminals play back like a video, with markers for prompts and permission requests, search inside the recording, 4x and 16x speed and skipping of idle time. **Recording is opt-in**: it is off until you turn it on in Settings, recordings stay on your computer, you choose how many days and how many megabytes to keep, and you can pause recording per pane. Open Replay from the pane header, the timeline, the board or the palette.
- **Phone approvals (beta).** The Remote Control page has an Approvals tab that lists the sessions waiting on you. Allow once, or Deny with a reason the agent reads. Notifications arrive while the page is open. Only a plain "Yes" can be allowed from the phone; edits to CI, config, `.git` and `.claude` files can only be denied by default.
- **Back up and move.** Settings > Back up and move exports your settings to one JSON file, without remote-access secrets, and imports it on another computer with Merge or Replace.
- **Settings in one place.** A Settings view (Ctrl+,) for the palette shortcut, notifications and live session info, full access per agent, updates, the full changelog and where your data lives.
- **Themes.** Seven themes (Dawsha, Dawsha Cards, Graphite Cards, Dawsha Daylight, Nord, Catppuccin Mocha, GitHub Light) with contrast checks, plus an optional background image. The Cards and Daylight themes draw each pane as a card. In Dawsha Cards the terminal sits flush, the focused session has a soft neutral ring and a session that needs you an orange one.
- **Local only.** No account, no telemetry, nothing leaves your machine.

| Calm focus, the default: one large session and the rest beside it | Mission control: equal tiles |
|---|---|
| ![Calm focus with one large Claude Code session, an approval card on the session that needs you and three smaller sessions](docs/screenshots/calm-focus.png) | ![Mission control with four equal session tiles and an approval card on one that needs you](docs/screenshots/mission-control.png) |

| Agents, each on its own page | Settings in sections |
|---|---|
| ![The Agents page with Maya's goal box on top and the built-in agent cards, each with its purpose, model, last run and a Run button](docs/screenshots/agents-roster.png) | ![Settings open on Appearance with the sessions grid style and a search box](docs/screenshots/settings-appearance.png) |

| Arabic in a Claude Code pane |
|---|
| ![A Claude Code pane with an Arabic prompt and reply, joined and right to left, with a file name and a number in place](docs/screenshots/arabic.png) |

| Sessions board | Peek at a card |
|---|---|
| ![The sessions board with Needs you, Working, Done to review and Reviewed columns](docs/screenshots/board.png) | ![A board card peeked open beside the board with a reply box](docs/screenshots/board-peek.png) |

| Session timeline | Search all sessions |
|---|---|
| ![A session timeline with filters, insights and events](docs/screenshots/timeline.png) | ![Searching all sessions for rate limit, with matches grouped by session](docs/screenshots/timeline-search.png) |

| Replay | Phone approvals |
|---|---|
| ![A recorded session in Replay stopped at a permission prompt](docs/screenshots/replay.png) | ![The Remote Control Approvals tab on a phone](docs/screenshots/remote-approvals.png) |

| Focus a pane and open its details |
|---|
| ![A maximized pane with the details panel open](docs/screenshots/focus-details.png) |

| Agents | Maya's board |
|---|---|
| ![The Agents tab with the built-in agents, one of your own and a setup form](docs/screenshots/agents.png) | ![Maya's board with three lanes in different states and a question waiting for your answer](docs/screenshots/lead-board.png) |

| Agents in the grid |
|---|
| ![Four sessions titled with agent names, each with its avatar, and a strip in the top bar showing who is working](docs/screenshots/agent-panes.png) |

| Remote Access | Agents on the phone |
|---|---|
| ![The Remote Access page, connected, with a pairing code and the phones that can reach this PC](docs/screenshots/remote-access.png) | ![The Agents tab on a phone with eight agents and the jobs running now](docs/screenshots/phone-agents.png) |

| The projects view |
|---|
| ![The projects view](docs/screenshots/projects.png) |

| Sidebar zones | Problems in Files |
|---|---|
| ![The sidebar with active project cards and a quiet No sessions list](docs/screenshots/sidebar-zones.png) | ![Files with the Problems tab listing TypeScript errors by file](docs/screenshots/files-problems.png) |

| Files with agent marks | Review with a comment |
|---|---|
| ![Files in Changes mode with agent marks on added lines and the inspector on the right](docs/screenshots/files.png) | ![Review mode with a comment on an added line](docs/screenshots/files-review.png) |

| Search in Files |
|---|
| ![Search mode with results grouped by file](docs/screenshots/files-search.png) |

| Projects sidebar |
|---|
| ![The grid with the Projects sidebar showing Waiting on you](docs/screenshots/projects-sidebar.png) |

| Files and run commands |
|---|
| ![Files showing a checkout selector, C# file, and a detected startup command](docs/screenshots/run-commands.png) |

In **Files**, choose the checkout, then select **Run commands**. Review the detected command and working directory before selecting **Run**. Use **Edit command** to save a local correction, **Add command** when nothing is detected, or **Choose solution/project** to point discovery at a nested app. **Stop** affects the selected run; its output stays available. Detection does not start applications or install missing tools.

![The Skills tab showing installed skills and their locations](docs/screenshots/skills.png)

![The Skills tab showing installed agent definitions](docs/screenshots/installed-agents.png)

![The theme picker open over the grid](docs/screenshots/themes.png)

| Resume picker | First run |
|---|---|
| ![The resume picker listing sessions of all three agents with a preview of the selected one](docs/screenshots/resume-picker.png) | ![The Set up Dawsha dialog with two steps, add a project and install your agents](docs/screenshots/onboarding.png) |

![A PowerShell window running dawsha ls, dawsha start and dawsha sessions next to the Dawsha grid. The image is a composite of a real app screenshot and the real output of those commands.](docs/screenshots/cli.png)

| Update available | What's new after an update |
|---|---|
| ![The Update 0.1.1 pill in the top bar with its popover: release notes, Update now and Later](docs/screenshots/update.png) | ![The What's new dialog listing the changes since the previous version](docs/screenshots/whats-new.png) |

| Command palette | Saved layouts |
|---|---|
| ![The command palette filtered by "re", with sessions, actions and projects](docs/screenshots/palette.png) | ![The Layouts menu with two saved layouts, each with Open, Rename and Delete](docs/screenshots/layouts.png) |

| Ask two agents | Continue in another agent |
|---|---|
| ![Two agents answering the same prompt side by side under a Compare header, each in its own worktree, with Keep A, Keep B, Keep both and Diff A vs B](docs/screenshots/compare.png) | ![The Continue in Codex dialog with an editable summary of the session](docs/screenshots/handoff.png) |

| Usage |
|---|
| ![The Usage view with tokens per day by agent, limit history and tables by project and by agent](docs/screenshots/usage.png) |

## Supported agents

| Agent | Command | Install | Resume | Session titles and status |
|---|---|---|---|---|
| Claude Code | `claude` (`claude.exe` on Windows) | Native installer or npm | `claude -r <id>` | From Claude's session registry in `~/.claude/sessions` |
| Codex CLI | `codex` | `npm i -g @openai/codex` | `codex resume <id>` | From rollout files in `~/.codex/sessions` |

Dawsha only reads the agents' own folders and never writes to them.

## Install

1. Choose your platform from the [website's Download menu](https://dawsha.pages.dev/): Windows installer or portable executable, Apple Silicon `.dmg`, or Linux x64 `.AppImage` / `.deb`. Linux packages will be available after the first release built with Linux support; unavailable downloads open the [latest release](https://github.com/mfathy234/dawsha/releases/latest).
2. On Windows, run the installer. The builds are not code signed, so SmartScreen may show "Windows protected your PC": choose **More info**, then **Run anyway**.
3. On an Apple Silicon Mac, open the `.dmg` and drag Dawsha to Applications. macOS builds are not signed unless the release workflow has Apple signing credentials configured; Gatekeeper may require you to approve the app in Privacy & Security.

Requirements: Windows 10 or 11 (x64), or Apple Silicon Mac running macOS 13 Ventura or newer. Node.js 20+ is only needed to install Codex through the Agents view.

The Windows installer also puts the `dawsha` command on your user PATH and removes it again on uninstall. The portable build does not touch your PATH. The Mac `.dmg` installs the app bundle in Applications.
On macOS and Linux, link the bundled `dawsha` command onto your PATH once: `ln -s /Applications/Dawsha.app/Contents/Resources/dawsha /usr/local/bin/dawsha` on a Mac, or `ln -s /opt/Dawsha/resources/dawsha ~/.local/bin/dawsha` for the Linux `.deb`.

## Updates

The installed build (`Dawsha-Setup-<version>.exe`) updates itself from GitHub Releases:

- 10 seconds after start and every 6 hours it checks for a newer release. An **Update 0.1.1** pill appears in the top bar, right of the session counts when that version is available.
- **Update now** downloads in the background (the pill shows the progress) while your sessions keep running. When it is ready the pill says **Restart to update**: **Restart now** installs it and your open sessions reopen, or choose **When I quit** and it installs the next time you close Dawsha.
- **Later** hides the pill until a newer version than the one you dismissed is found. A failed download shows **Update failed** with **Try again** and **Open GitHub**.
- The Theme popover has an **Updates** section: turn automatic checks off, see when Dawsha last checked, **Check now** and **What's new**.
- After an update Dawsha shows **What's new** once, with the changes of every version since the one you had (read from the bundled `CHANGELOG.md`). A fresh install shows the setup instead.

The portable build (`Dawsha-Portable-<version>.exe`) cannot replace itself: it tells you a new version exists and opens the release page. macOS in-app updates work for signed and notarized releases; unsigned builds must be replaced manually from the release page. Development runs never check.

Updates are not code signed, like the installer itself. Dawsha verifies the downloaded file against the SHA-512 in the release's `latest.yml` and does not require a publisher signature.

Version 0.3.0 and older have no updater: install 0.4.0 manually once, later versions arrive in the app.

## First run

On a fresh install Dawsha opens **Set up Dawsha** with two steps: add a project (a folder picker) and install your agents (it shows which CLIs it found and has an **Open Agents** button). **Skip** or **Done** closes it for good; **Getting started** in the Theme popover reopens it. You can also do the steps by hand:

1. Open **Projects** (top bar) and add a project: a name and a folder. Choose each project's default agent.
2. Sign in once to each agent you use, in any terminal: `claude` and `codex`. Dawsha only touches a login when you save Claude accounts to switch between (see [Claude accounts](#claude-accounts)).
3. Press **Ctrl+N** (or click a project) to start a session. If an agent is not installed, open **Agents** and click **Install**.

Tip: run `dawsha .` in any folder to open it in Dawsha.

## Using it

### Services and command output

Open **Services** beside HTTP. Overview shows local listening processes across the computer. Select a row for its process ID, uptime and actions. A listening port does not guarantee that the application is healthy. **Ports** includes conflict details and the existing port visibility controls. **Containers** lists running containers on the local Docker engine. Refresh updates the resource snapshot.

The project picker controls **Run commands**, **Logs** and **Environments**. Logs shows up to 400 matching lines of captured command output, grouped by run. Use the run selector to isolate one command. Environments compares variable names in project-root `.env` files without displaying values.

In the **Sessions** shell drawer, **Commands** searches the last 200 completed PowerShell, Bash or Zsh commands and their captured output. Choose **Live shell** to return to the same prompt.

To add a frontend, choose **Services → Add project** and pick the folder containing its package.json, solution or project file. Review the detected command and click **Run**. Frontends can use any port. Select a listening service and choose **View logs** for its captured output. For a server launched in a Dawsha terminal, **Open session** returns to that terminal. A server started elsewhere must be started through Dawsha to capture its output.

Selecting a service row updates the log pane below the list. Runs started in Dawsha show command output. Terminal-backed rows show recent terminal lines, which can include other commands. For an external process, choose **Attach log file** and select a local text log such as SQL Server's ERRORLOG. Dawsha follows the newest 128 KiB, including after log rotation. Pause to read, resume to catch up, or detach to return to the original source. Attachments last for the current window.

Under **Services → Containers**, select a running container to follow its standard output and error streams. The pane refreshes every three seconds while visible and displays up to 250 lines (128 KiB). Pause to inspect a line or use **Project output** to return to your commands. For external .NET apps, **Attach log file** can suggest the newest log in a conventional logs folder. Confirm the file in the picker to start following it.

For external ASP.NET development servers, select a service in Overview to see **Live HTTP**. The local .NET diagnostics feed shows new request times, methods, paths and statuses for the selected port while visible. It has no historical backfill and excludes headers, bodies and query strings. Refresh polls immediately and retries a disconnected feed. The monitor requires enabled .NET diagnostics and a compatible local runtime (.NET 8 or newer). Developers building from source should run `npm run build:requests` with a .NET 8+ SDK before launching. Packaging publishes the helper automatically.

### Schedules and Monitor

In **Agents → Schedules**, choose a saved project, local time and repeat interval. Prompts are stored locally. Leave secrets out of them. Scheduled reviews use Claude in plan mode and run only while Dawsha is open. Missed times are skipped. Pause a schedule to prevent future starts. **Monitor** shows active runs and history across projects.

### Shortcuts

| Keys | Action |
|---|---|
| Ctrl+K, Ctrl+Shift+P | Command palette: type to filter, Up and Down, **Tab** next group, Enter runs, Esc closes |
| Ctrl+Shift+A | Ask two agents |
| Ctrl+N | New session. Quick-pick: type to filter, arrows, Enter, Esc; **Tab** cycles Claude and Codex for the highlighted project |
| Ctrl+Shift+N | Same quick-pick, preset to the agent after each project's default |
| Ctrl+Shift+R | Open the picker in **Resume** mode. Inside the picker, **Ctrl+R** toggles New / Resume, **Tab** cycles the agent filter, Enter resumes in a new pane, Shift+Enter resumes in the focused pane (after a confirmation if that tab is a running agent) |
| Ctrl+Enter, double-click header | Maximize or restore the focused pane |
| Esc | Restore the grid (while a Claude pane is busy, Esc goes to Claude instead) |
| Ctrl+Tab, Ctrl+Shift+Tab | Focus the next / previous pane (also Ctrl+Alt+Right / Left) |
| Ctrl+1 to Ctrl+9 | Focus pane 1 to 9 |
| Ctrl+Shift+Alt+Left / Right | Move the focused pane one position earlier / later |
| Ctrl+Shift+Alt+Home / End | Move the focused pane to the first / last position |
| Ctrl+Shift+J | Go to the next pane that needs you (a permission prompt first, then a finished session) |
| Ctrl+Shift+B | Switch the Sessions view between Grid and Board |
| Ctrl+Shift+T | Show or hide the focused session's timeline |
| Ctrl+Alt+I | Show what the focused session used: the In this chat tab of the Side panel |
| Ctrl+Alt+F | Search the timelines of all sessions, including closed ones |
| Ctrl+, | Open Settings |
| Ctrl+Shift+F | Find in the focused terminal: Enter next, Shift+Enter previous, Esc closes |
| Ctrl+Shift+G | Changes: review, commit, commit and push, or discard the pane's changed files |
| Ctrl+Up / Ctrl+Down | Jump to your previous / next prompt in the focused terminal (passed to the agent when there is none) |
| Ctrl+Alt+C | Copy the last reply |
| Ctrl+Alt+P | Copy the prompt you are typing, without sending it |
| Ctrl+click on a file path | Open with the matching default app; HTML in a browser; scripts in Explorer |
| Ctrl+wheel, Ctrl+=, Ctrl+-, Ctrl+0 | Zoom the focused pane (10-28, default 15), remembered per project |
| Ctrl+click on a link | Open it in the browser |
| Ctrl+C with a selection, Ctrl+V | Copy and paste. With an image on the clipboard, Ctrl+V saves it as a PNG and pastes its path |
| Shift+Enter | Newline in the Claude prompt |

### Layout

| Sessions | Layout |
|---|---|
| 1 | one full pane |
| 2 | side by side |
| 3 | 2 on top, 1 wide pane below |
| 4 | 2 x 2 |
| 5-6 | 3 x 2 |
| 7+ | 3 columns, the grid scrolls |

Panes fill the layout in order. To change which session sits where, drag a pane by its header onto another pane, click **Move pane** in its header and pick a position, or use Ctrl+Shift+Alt+Left / Right. Tabs reorder by dragging them along the tab strip. Esc cancels a drag, and the order is saved with the workspace.

Drag the border between two columns or rows to resize them; panes stop at about 260 x 140 pixels. A border also takes keyboard focus: the arrow keys move it, Shift moves it further, and a double-click resets that direction to equal sizes. Sizes are remembered for each arrangement (2 side by side, 2 x 2 and so on), kept across restarts and saved with layouts. There are no borders to drag while a pane is maximized or when the grid scrolls.

**Pin pane** in a pane's ⋯ menu (or the palette) keeps it on screen: when you maximize another pane, the pinned one stays beside it as a narrow column. One pane can be pinned at a time, and the pin is remembered.

### Resuming a session

Press **Ctrl+Shift+R**, choose **Resume a session...** in the split-button menu, or choose **Resume in <project>...** in a project's menu in the sidebar. The list shows up to 50 sessions from Claude Code and Codex CLI for your projects, newest first, grouped as Today, Yesterday, This week and Older. Each row shows the agent, title, project, age and message count, and **open in pane N** when the session is already running (Enter then focuses that pane instead of starting a second copy). The right side previews the selected session: agent and model, folder, start and last activity, the first prompt and the last assistant message. A resumed pane carries a muted **resumed** chip for its first minute or until you type into it. Sessions are read from the agents' own folders, are loaded in the background and cached by file size and modification time.

### Command palette

Press **Ctrl+K** (or Ctrl+Shift+P) anywhere in the window, also while a terminal has focus. Dawsha takes Ctrl+K before the terminal sees it, because agents rarely use it on Windows; set `"paletteShortcut": "Ctrl+Alt+P"` in `settings.json` to use another key (Ctrl or Alt plus one key, and Ctrl+Shift+P keeps working). The list has five groups: **Sessions** (switch to an open pane), **Actions**, **Projects** (`Start Codex in billing-api`) and **Layouts**. The filter is fuzzy and also matches session titles. Up and Down move through every row, **Tab** jumps to the next group, **Enter** runs the row and **Esc** closes. With an empty filter the commands you ran last come first under **Recent**. The palette, the menus and the keyboard shortcuts read one command list, so a new action shows up in all three.

### Saved layouts

The **Layouts** button beside Grid and Board lists your saved layouts. **Save current layout...** asks for a name and stores, for every pane in order, its project, its tabs (agent, label and session id), the active tab and the text size. **Open** adds the layout's panes. When panes are already open Dawsha asks first: **Replace with <name>** stops the open sessions (their files stay on disk), **Add alongside** keeps them running, **Cancel** does nothing. Tabs that have a session id resume it (`claude -r <id>` or `codex resume <id>`), the others start fresh, and a session that is already open in the grid starts fresh instead of running twice. Panes whose project was removed are skipped and reported. **Rename** and **Delete** are in the same list, and Delete names the layout in its confirmation. The two panes of an **Ask two agents** comparison are saved as plain panes without session ids, because their worktrees are temporary. From a terminal, `dawsha layouts` lists them and `dawsha open <layout>` opens one (see below).

### Ask two agents

**Ask two agents...** (Ctrl+Shift+A, the split-button menu or the palette) opens a dialog with a project, an agent for **A** and one for **B** (default Claude and Codex), a prompt and the option **Start each in its own git worktree**, which is on when the project is a git repository with at least one commit. With it on, Dawsha runs `git worktree add -b compare/<id>-a ../<repo>-compare-<id>-a HEAD` (and the same for `b`) so the two agents cannot overwrite each other; git errors show in the dialog and nothing is left behind. Both agents start with the prompt as their first message: `claude "<prompt>"` and `codex "<prompt>"`, passed as one argument without a shell. A Codex that is installed only as an npm `.cmd` shim cannot take a prompt safely and reports that instead.

The two panes sit side by side under a shared **Compare** header with the prompt, marked **A** and **B**, with these buttons below:

- **Keep A** and **Keep B** close the other pane after a confirmation that names it, then offer to remove its worktree and branch. If that worktree has uncommitted files or commits of its own Dawsha says so and keeps it unless you confirm.
- **Keep both** unlinks the two panes and leaves the worktrees alone.
- **Diff A vs B** opens a shell tab with `git diff compare/<id>-a compare/<id>-b`, or `git diff --no-index` between the two folders when either has uncommitted files (that diff also lists the worktrees' `.git` pointer files).

A comparison survives a restart: the pair, the prompt and the worktree folders are saved with the open panes.

### Continue in another agent

The pane menu (the three dots) and the palette offer **Continue in Codex** or **Claude**, whichever the pane is not. Dawsha builds a summary from what it knows: the session title as **Goal**, **Files touched** from `git diff HEAD --numstat` and untracked files, **What's done** and **What's left** from the ops feed's plan and last build or test result, **Last error** (a failed check, else the last line of the terminal that looks like an error) and the last 40 lines of terminal output without colours. You can edit all of it before **Start <agent> with this** opens a new pane in the same folder with the text as the first message. The pane you continued from keeps running, and the new one shows a muted **from <agent>** chip. The summary is limited to 6000 characters.

### Cost and time per pane

The strip under each agent pane's header shows how long the session has run and its tokens, read from the agents' own history files, plus the cost of Claude Code sessions, which comes from live session info (Settings > Notifications & session info). Codex CLI show tokens only. Each project in the sidebar shows today's total under its name, with a breakdown by agent on hover; it is hidden when the project has no usage today. The numbers refresh every minute and when a session finishes.

### Changes: commit and push

**Ctrl+Shift+G**, **Changes...** in a pane's ⋯ menu, or a click on the git changes in the strip under the header opens the pane folder's changed files: staged, unstaged and untracked, each with its status, +/- counts, a checkbox and **Show diff**. The header shows the branch, its upstream and how far ahead or behind it is. Write a message (the first line shows a 72 character hint) and press **Commit** to commit only the checked files, or **Commit and push** when the branch has an upstream. **Discard...** asks first and names the files on the message and the button; tracked files go back to the last commit and untracked files are deleted. Git's own message shows in the panel when a hook fails, the message is empty or the push is rejected. Hooks always run.

### Git quick actions

Click the branch in a pane header, or search the palette, for **Pull**, **Fetch**, **Switch branch...**, **Stash changes** and **Apply last stash**. They act on the pane folder. The branch shows `↑2 ↓1` when it has an upstream that is ahead or behind.

- **Pull** only fast-forwards. When the branches have diverged it shows git's message and changes nothing.
- **Switch branch...** lists local branches, newest first, then remote branches (picking one creates a tracking branch). Type a new name to create a branch from the current one; invalid names are refused with the reason. When uncommitted changes block the switch, **Stash and switch** stashes them first and **Apply last stash** brings them back.
- **Apply last stash** keeps the stash when applying it conflicts.

### Project instructions

Projects > **Instructions** lists a project's `CLAUDE.md` (Claude Code), `AGENTS.md` (Codex CLI)  with their size and last change. **Edit** opens a file in an editor with Save (Ctrl+S) and Revert; line endings are kept. When the file changed on disk since you opened it, Save stops and offers Reload, or Overwrite after a confirmation that names the file.

**Shared instructions** are written once and kept between `<!-- dawsha:shared:start -->` and `<!-- dawsha:shared:end -->` in every file that exists; tick a missing file to create it. A preview lists what will change before **Apply to all files**. Text outside the markers is never touched. **Edit project instructions** in the palette opens the tab for the focused pane's project.

### Context warnings

When a session reports its context use (Claude Code with live session info, Codex CLI from its own files), the gauge in the strip turns amber at 80% and red at 90%. At 90% a line under the header offers **Compact**, which types `/compact` for you to send, and **Dismiss**, which hides it until 95%. A notification arrives once per session when it crosses 90% and the window is not in front.

### Dropping files into a terminal

Drag files or folders from Explorer onto a pane: their paths are typed into the tab under the drop, separated by spaces, quoted when they contain spaces . Nothing is sent until you press Enter. Up to 20 files per drop.

### What this chat used

Press **Ctrl+Alt+I**, or pick **Show what this chat used** in the command palette (Ctrl+K). In Desktop app style the Side panel docks beside the sessions; otherwise the Side panel layout opens on that session. The **In this chat** tab opens with seven summary tiles (steps done, connector calls, files, commands, skills, artifacts, helpers running) that jump to their card. Each card folds with its header and stays folded:

- **To-do**: the session's latest list, from TodoWrite, the task tools, Codex `update_plan` or an MCP `plan` tool, with how many steps are done.
- **Connectors**: one row per MCP server, plus **Web** for the agent's own web fetches and searches, most recently used first, with its call count and failures. Click a row for its calls, newest first: the tool, its main argument and the time. Calls a sub-agent made are marked **helper**.
- **Files**: the files the session read, edited or created, as a tree relative to the session's folder. **C**, **E** and **R** mark created, edited and read files, with lines added and removed. **All**, **Changed** and **Read only** filter it. Enter or a click opens a file in Files; the menu key or a right-click offers **Add to prompt** and **Copy path**. Arrow keys move through the tree and open and close folders. Files the agent only reached through shell commands (`cat`, `sed -n`, `sed -i`, `tee`, `>` redirects, `Get-Content`, `Set-Content`, `Out-File`, `New-Item`) are included and tagged **shell**. Files a script, a generator (`dotnet ef`, `npm init`) or inline code changed come from git and are tagged **git**: the files of each commit the session made, and uncommitted changes written while one of its commands ran, in the repos it worked in. Files the agent writes in its session scratchpad sit under **Session scratchpad**; a command Dawsha cannot read for certain (variables, globs, scripts) adds no file rather than a guess.
- **Commands**: every shell command the session ran, newest first, with what the agent said it was for, the time and a **failed** tag when it exited with an error. Click one to copy it.
- **Skills**: skills run with the Skill tool, read from their `SKILL.md`, or typed as a slash command (only commands that actually ran a skill count, so `/model` never shows). Click one to copy its name or the path of its `SKILL.md`, or open it in Files when it lives in the project.

While the session works the tab shows it live: new files, connectors, calls and skills slide in, a row the agent reads, edits or calls again glows, both keep a fading dot for a few seconds, and the summary numbers bump when they change. Turn this off in **Settings > General > Live activity**; Windows' reduced motion turns it off too.


### Finding text in a terminal

**Ctrl+Shift+F** (or **Find in the terminal** in the palette) opens a find bar over the focused pane. It counts the matches ("2 of 3"), and has switches for match case, whole word and regular expressions. Enter or F3 goes to the next match, Shift+Enter to the previous one, and Esc closes the bar and returns to the terminal. Selected text fills the box when the bar opens.

### Working with terminal output

- **File paths** such as `src/invoices/totals.ts:42:7`, `src\app\main.ts(10,5)` or an absolute path become links when the file exists. Ctrl+click opens images and ordinary files with their default app, HTML in the default browser, and only reveals programs and scripts in Explorer rather than running them.
- **Prompts**: each prompt you send is marked. **Ctrl+Up** and **Ctrl+Down** scroll to the previous or next one; when there is none in that direction the keys go to the agent as usual.
- **Copy last reply** (**Ctrl+Alt+C**, the ⋯ menu or the palette) copies everything after your last prompt, with wrapped lines joined.
- **Copy current prompt** (**Ctrl+Alt+P**) copies what is in the agent's input box before you send it, read from the screen; when no input box is found it copies what you typed since your last Enter. Nothing is sent or cleared.
- **Clear scrollback** empties the pane's history without restarting the agent.

### Highlight rules

Lines that contain `error`, `failed`, `exception` (red), `warning` (amber) or `passed`, `✓`, `success` (green) get a tint and a bar on the left as output arrives. Settings > Highlights turns this off and edits the rules: a word or a regular expression and a color, up to 30 rules. **Reset to defaults** asks first and names the rules it replaces.

### Exporting a transcript

**Export transcript...** in a pane's ⋯ menu or the palette saves the active tab's session. Pick Markdown or HTML in the save dialog. The file starts with the title, agent, model, project, folder, times and session id, then lists the prompts and replies in order, with each tool call on one line. If the folder is a git repository, a **Changes** section with `git diff --stat` follows. The HTML file is a single page that works offline. A tab without a session file exports the visible terminal text instead and says so.

### Settings

Open **Settings** in the top bar or press **Ctrl+,**. A search box at the top finds any setting. Its sections are **General** (the palette shortcut, the sidebar, Getting started), **Appearance** (the theme, the background image and the sessions grid style), **Notifications**, **Agents** (full access per agent, the same switches as in the Agents view), **Import** (a file picker that opens at your Desktop, with a preview before anything changes), **Remote access** (in builds that include it), **Updates** (version, automatic checks, Check now, and Download / Install when available) and **About** (version, links, the data folder and the files Dawsha keeps there, and What's new).

### Work

**Work** in the top bar shows what you worked on **Today**, **This week** or **This month**, with ‹ and › to step back. Each session is a **Feature**, **Bug**, **Other** change or **Conversation**, worked out from its branch and your own commits (by your git `user.email`). Time spent is active time from the full transcripts, leaving out breaks longer than 5 minutes. **Tickets** groups the sessions of one branch; give a ticket a name and a link, kept on this computer. Search, a project filter and **Copy summary** (standup text for what is shown) sit above the list.

### Usage

**Usage** in the top bar shows what your agents used over **Today** (per hour), **7 days** or **30 days** (per day). Everything is read from the agents' own folders, off the interface thread and cached by file size and modification time:

- Claude Code: `~/.claude/projects`, the `usage` of each assistant message (streamed messages count once). Tokens are input, output and cache writes; cache reads are listed apart.
- Codex CLI: `~/.codex/sessions`, the running `token_count` totals turned into amounts per hour. Tokens are uncached input plus output; cached input is listed apart.

The chart stacks both agents and switches between **Tokens** and **Cost**. **By project** assigns each session to the project whose folder contains its working folder (anything else is **Other**) and shows sessions, tokens, cost and the busiest agent; **By agent** shows sessions, tokens, cache reads and cost. Dawsha never invents a price: cost is shown only for Claude Code sessions that reported one through **Show live session info**, which Dawsha keeps per session in `usage-history.json` so it stays after the status files are cleaned up (it is counted on the day the cost last changed). Codex shows `n/a`. The same file keeps a history of the 5 hour and weekly limit readings (a new one when a percentage changes or after 15 minutes, newest 3000 kept), drawn as **Limit usage**; it starts on the day you turn the live info on. When a folder is missing, a range is empty or no cost was reported, the view says so instead of showing a blank chart.

### The dawsha command

`dawsha` talks to the running app over a local named pipe (`\\.\pipe\dawsha-<user>`) and starts Dawsha first if it is not running. Nothing stays in the background when Dawsha is closed. It prints to the terminal you ran it in and exits non-zero on errors.

| Command | What it does |
|---|---|
| `dawsha` or `dawsha open` | Open Dawsha, or bring it to the front |
| `dawsha open <layout> [--replace\|--alongside]` | Open a saved layout (a name, in any case, or with dashes for spaces). When panes are open it asks in the app unless you give `--replace` (stop them first) or `--alongside` (keep them) |
| `dawsha layouts` | List saved layouts with their pane counts and projects |
| `dawsha .` | Add the current folder as a project if it is new (name = folder name, default agent Claude) and start its default agent in a new pane |
| `dawsha start <project\|path> [--agent claude\|codex] [--here]` | Start a session; a path is added as a project if it is new. `--here` opens it as a tab in the focused pane when that pane belongs to the project |
| `dawsha resume [project] [--last] [--agent <agent>]` | Open the resume picker for a project (default: the project of the current folder), or with `--last` resume the newest matching session |
| `dawsha ls` | List projects with their default agent, folder and open session count |
| `dawsha sessions [project]` | List earlier sessions: agent, title, last activity, short id |
| `dawsha add <path> [--name <name>]` | Add a project |
| `dawsha crew list` | List your agents and the fields each one asks for |
| `dawsha crew run <agent> --project <name\|path> [--model <model>] [--field key=value]` | Run an agent in a new pane and print the run id (`--background` keeps the focus where it is) |
| `dawsha crew status [run]` and `dawsha crew result <run>` | Print a run's state, and what it last said |
| `dawsha agent list|start|prompt|wait|read|close|skill` | Let an agent in a Dawsha pane drive other panes; see [Agents controlling Dawsha](#agents-controlling-dawsha) |
| `dawsha update-agents` | Update the installed agents in a visible shell tab |
| `dawsha --help`, `dawsha --version` | Usage and version |

```
PS C:\work\acme-web> dawsha start billing-api --agent codex
billing-api: started Codex in pane 3
PS C:\work\acme-web> dawsha resume --last --agent claude
Resumed 'Add dark mode toggle' (Claude Code) in pane 4
```

### Agents controlling Dawsha

Agents can use `dawsha agent` from their own pane to list sessions, open a pane beside theirs, send a prompt to another agent and wait for it. It is **off** until you turn on **Settings > Agent status > Agents controlling Dawsha**, which asks first.

Every pane Dawsha starts gets `DAWSHA_ENV=1`, `DAWSHA_PANE_ID`, a random per-pane `DAWSHA_PANE_TOKEN` (kept in the main process and checked on every request) and, when the installer shipped it, `DAWSHA_CLI`, the path of the command. Output is JSON, `{"ok":true,"result":...}` or `{"ok":false,"error":{"code","message"}}`, and a table when stdout is a terminal.

| Command | What it does |
|---|---|
| `dawsha agent list` | Sessions with id, name, agent, state (working, needs, done, idle, exited), folder and who opened them |
| `dawsha agent start <claude|codex> [--cwd DIR] [--name N] [--prompt TEXT] [--no-focus]` | Open a pane beside the caller and wait up to 30 s until the agent is ready; `agent_not_ready` if it is blocked at startup |
| `dawsha agent prompt <id> "text" [--wait] [--timeout ms]` | Type into another agent through the same guard as saved prompts. `agent_blocked` if it waits for approval, `agent_prompt_stalled` if nothing starts within 5 s; `--wait` returns when it is idle, done or blocked |
| `dawsha agent wait <id> --until idle|blocked|done [--timeout ms]` | Wait for a state |
| `dawsha agent read <id> [--lines N]` | The recent screen text (40 lines by default, 500 at most) |
| `dawsha agent close <id>` | Close a pane the caller opened; any other pane is refused |
| `dawsha agent skill` | Print the skill text |

Safeguards: only the agents you allow (Claude and Codex) can use it; a command can never answer a permission prompt or close a pane it did not open; the folder of a started agent must exist and sit in a project folder or the caller's own folder; prompts are limited to 16 KB; each pane gets 5 starts and 30 prompts a minute; every action is listed in the notification history. With **Ask me before an agent opens a pane** and **Ask me before an agent types into another agent** on (the default), a card in the asking pane names both sessions and the full text with **Allow once**, **Always** (for that pair, until Dawsha restarts) and **Deny** (Esc). The command waits up to 2 minutes (`approval_timeout`). A pane an agent opened shows an "opened by Claude" chip and a toast. **Install skill** writes `skills/dawsha/SKILL.md` for Claude and Codex so agents know the commands; it is gated on `DAWSHA_ENV=1`.

### HTTP

The **HTTP** tab, after Skills, is a request workspace that needs no agent: collections with folders, request tabs, environments, a runner, local mock servers and a console. Paste a curl command into the bar and press Send. Collections are plain files under `<project>/.dawsha/http/`, so a team can commit them; secret values and current values stay on this machine in encrypted app data and never reach the project folder.

![The HTTP workspace](docs/screenshots/http-workspace-dark.png)

- **Request:** params, headers, body (JSON, form, GraphQL, binary), auth (bearer, basic, API key, OAuth 2.0, digest, AWS SigV4), pre-request and post-response scripts with the `pm.*` API, WebSocket requests, and code snippets in five languages.
- **Environments:** globals, environments and collection variables. Each variable has a shared value (in git) and a current value (this machine), and secrets are marked as such.
- **Runner and mocks:** run a folder or collection with iterations and a CSV or JSON data file, or serve saved examples from a local port.
- **Agents:** every session's side panel has an **HTTP** tab with the calls that pane made, a quick request bar and approval cards. Agents use `dawsha http` or the `dawsha-http` MCP tools; writes ask first by default (Allow, Deny, or Always on one environment), and an agent can never read a secret. Set the policy in **Settings > HTTP**.
- **Import:** Postman collections (v2.0 and v2.1) and environments, curl, OpenAPI 3 and Swagger 2, `.http` and `.rest` files, Insomnia, Bruno and HAR. Export a collection as Postman v2.1.

### Closing

Removing a project always asks for confirmation. Closing a pane asks only while its session is working; idle, done and exited sessions close straight away. Both name the session or project, then stop the whole process tree. Quitting stops all terminals but remembers which panes were open.

### Agent tools

Open **Agent tools** from the **Dawsha** menu in the top bar. Each row shows the installed version (`<cli> --version`), the latest version (`npm view`, cached for 30 minutes, checked in the background at start) and a state: not installed, update available or up to date. **Install** and **Update** run the exact command, shown by **Show command**, in a new visible shell tab named like `update codex`, in the focused pane (or a new pane titled Agents). When the tab's process exits the versions are re-checked and a toast reports the result. **Update all** runs the updates one after another in one tab.

| Agent | Install | Update |
|---|---|---|
| Claude Code | `irm https://claude.ai/install.ps1 \| iex` | `claude update` (native install) or `npm install -g @anthropic-ai/claude-code@latest` (npm install) |
| Codex CLI | `npm install -g @openai/codex@latest` | same |

npm-based commands need Node.js 20+; without it the row shows "Needs Node.js 20+" with a link instead of a button. Nothing runs until you click.

**Start with full access** under each agent decides whether new sessions skip the agent's approval prompts. It is on for Claude Code and Codex CLI, and applies to sessions started after the change. Dawsha passes the agent's own flag:

| Agent | Flag |
|---|---|
| Claude Code | `--dangerously-skip-permissions` |
| Codex CLI | `--dangerously-bypass-approvals-and-sandbox` (no sandbox either) |

With it on the agent edits files and runs commands without asking, so turn it off for folders you do not trust.

## Claude accounts

Settings > **Accounts** keeps several Claude logins so you can move between them without signing out and in again.

- **Saving.** *Save current login* stores the login Claude Code uses now. *Add account* keeps that login, signs Claude Code out on this computer (nothing is revoked) and opens a Claude tab where you sign in with the other account; Dawsha saves it as soon as the login completes. Cancel, or 15 minutes without a login, puts the previous login back.
- **Switching.** A switch first stores the live login under its own account (Claude refreshes tokens as it runs), then writes the other account's credential and replaces only the `oauthAccount` key of `~/.claude.json`. If any step fails the previous login is put back. Open Claude tabs can be resumed on the new account or left to pick it up with their next message (**Ask**, **Resume them** or **Leave running**).
- **Limits for every account.** Every few minutes, and when you open the switcher, Dawsha asks Anthropic's usage endpoint (`api.anthropic.com/api/oauth/usage`, the one Claude Code's `/usage` reads) for each saved account's 5-hour and weekly usage, using that account's own login. Limits then show without Claude running and without the status-line bridge. The active account's login belongs to Claude Code and is only read, never renewed. A saved account whose access token has expired is renewed at `platform.claude.com` and the new login stored at once. A login Anthropic refuses is marked **Sign in again** and no more requests are sent for it. Turn it off with *Fetch limits for every account*.
- **Near a limit.** Dawsha can do nothing, suggest a switch (the default) or switch automatically when the active account reaches 70, 80, 90 or 95% of its 5-hour or weekly limit, moving to the account with the most room or the next one in your list. Paused accounts are never picked.
- **Where it is stored.** Logins are encrypted with your system keystore (Windows DPAPI, macOS Keychain, libsecret on Linux) in `accounts/` inside Dawsha's user-data folder. A login only ever goes to Anthropic, to read that account's usage (see above). Where no keystore is available Dawsha does not store logins. Settings export never includes them.
- **Files it touches.** `~/.claude/.credentials.json` (or the `Claude Code-credentials` Keychain item on macOS) and the `oauthAccount` key of `~/.claude.json`; with `CLAUDE_CONFIG_DIR` set, both live in that folder. Never run `/logout` to change accounts: it can revoke the login you are leaving.

## Status-line bridge and ops feed (opt-in)

Both are optional and off until you turn them on.

**Live session info (status-line bridge).** Claude Code runs a status-line command with the session as JSON on stdin. The Theme popover toggle **Show live session info** installs a small script (`bin/statusline-bridge.js` inside Dawsha's user-data folder, run with `node`) as `statusLine` in `~/.claude/settings.json`. It first shows a confirmation naming that file and your current status line. The previous value is kept in `bin/bridge-state.json` and a full copy in `settings.json.dawsha-backup`; turning the toggle off restores it (a status line you changed after install is left alone). The script saves each payload to `status/<session_id>.json` and then runs your previous status line with the same input, so it keeps working. A settings file that is not valid JSON is reported and never touched. Besides this file, Dawsha edits `~/.claude.json` when you switch an MCP server on or off, and Claude's login when you switch accounts.

**Activity and optional ops feed.** Each live pane discovers activity from its own app-launched process tree, so pane activity works for Claude and Codex without a mod. A Claude Code mod can additionally write a snapshot to `ops/<sessionId>.json` inside Dawsha's user-data folder (the legacy Claude Grid ops folder is read too). Dawsha only reads these files: it polls every second, keeps the last good parse of a file that is mid-write, ignores unknown fields and needs only `v`, `sessionId` and `updatedAt`. A snapshot belongs only to the pane whose Claude session ID matches and adds plan progress, files and checks. Context and available rate limits are displayed per pane; unavailable limits are not borrowed from another agent.

### Recording and Replay

Recording is **opt-in** and off by default. Turn it on in Settings, in the recording section, to save what each terminal prints as an asciicast file under `recordings\<date>\` in the user-data folder. Recordings never leave your computer. Choose how many days to keep them and the most disk they may use; Dawsha removes the oldest first. Pause recording for one pane from its menu. Replay (pane header, timeline, board card or the palette) is read only and never changes your files.

## Data and privacy

### Agent status

Settings > **Agent status** groups its preferences into cards by goal, all on by default: what agents are doing (title-spinner activity, expanded approval detection, the reason popover), your prompts (approval send protection, notices for prompts that do not start) and your layout (missing-folder recovery, layout snapshots, the agent peek). A separate **Agents controlling Dawsha** card is off by default and asks before it turns on; its options arrive with the `dawsha agent` command. Turning expanded detection off keeps the legacy numbered Yes/No checks; title-spinner activity has its own switch. Dawsha keeps up to 48 layout snapshots, at most one every 15 minutes. Use **Restore an earlier layout** in the command palette to choose a time. Corrupt snapshot history is kept with a `.corrupt-<time>` suffix.

With **Peek at agents** on, clicking a session in the sidebar, the Board or Waiting on you opens its live terminal in a right drawer (Esc closes it, **Keep as pane** switches to it); a Needs you notification opens a centered sheet. Click or hover a pane's state badge to see why it shows that state, and press **This is wrong** to open `agent-rules.json` in your user-data folder. Lines starting with `//` in that file are ignored, so the template can explain itself.

For local detection customisation, place `agent-rules.json` in Dawsha's user-data folder and restart the app. Rules replace shipped rules with the same agent and id; higher priorities match first. Invalid files are ignored with a logged warning. The built-in data lives in `src/shared/agentRules/`.

```json
{
  "rules": [
    {
      "agent": "claude",
      "id": "local_approval",
      "state": "blocked",
      "priority": 1200,
      "region": "bottomLines(12)",
      "matchers": [{ "contains": "Waiting for your approval" }]
    }
  ]
}
```

Agents are `claude` or `codex`; states are `blocked`, `working` or `idle`. Regions are `title`, `recent`, `bottomLines(n)` (non-empty lines), and `afterLastRule` (after the last horizontal divider, or an optional `anchor` regex). Matchers are combined with AND; each supports `contains` (case-insensitive), `regex` with optional `flags` (`i`, `m`, `s`, `u`), nested `all`/`any` lists, and a `not` matcher. Regex defaults to `im`. `explainDetection(agent, screen, options)` in the shared engine returns the winning rule id, state, region and matching conditions. Local overrides apply while expanded detection is enabled.

Everything is in the Electron user-data folder: `%APPDATA%\Dawsha` on Windows or `~/Library/Application Support/Dawsha` on macOS:

- `settings.json`: projects, theme, notification toggles, sidebar state, the open-panes workspace, saved layouts and the palette key.
- `recordings\`: terminal recordings, only when recording is turned on in Settings.
- `usage-history.json`: the last cost of each Claude Code session that reported one and the 5 hour and weekly limit readings, for the Usage view (written only when the live session info is on).
- `bin\` and `status\`: the status-line script and the saved status payloads (only when the live toggle was used; files older than 7 days are removed).

Dawsha has no telemetry and makes no network calls except the Agents view looking up the latest CLI versions (`npm view`, or the npm registry when npm is missing). Agent session files are only read. Dawsha uses its own `%APPDATA%\Dawsha` folder, separate from Claude Grid. An explicit `DAWSHA_LEGACY_USER_DATA` path can import settings from an earlier installation.

## Build from source

```bash
npm install
npm run dev          # development with hot reload
npm run build        # type-check and build into out/
npm run package      # platform package: Windows exe or macOS dmg/zip in release/
npm run icons        # regenerate build/icon.ico and build/icon.png from src/renderer/assets/logo.svg
npm run screenshots  # regenerate docs/screenshots from fake demo projects
```

Requirements: Windows, macOS or Linux, Node 24. The Electron binary downloads on first use. Windows packaging writes the Setup and Portable executables. macOS packaging writes a DMG and ZIP for the host architecture; unsigned local builds use `-c.mac.identity=null -c.mac.hardenedRuntime=false`. Signed macOS releases require Apple Developer ID certificate and notarization secrets in GitHub Actions. On Linux, `npm run package -- --linux --x64 --publish never` creates AppImage and Debian packages. Linux shells use `$SHELL`, falling back to `/bin/bash`; `DAWSHA_SHELL` overrides this choice. Linux package execution must be verified on a Linux host before release.

## Testing

```bash
npm test             # unit tests (vitest), then the Electron end-to-end tests (Playwright)
npm run test:unit
npm run test:e2e
```

The end-to-end tests launch the built app with a temporary user-data folder and fake agent commands, so they never touch your real settings or agent folders.

After publishing, run `npm run release:check -- 1.7.5` (or omit the version to use `package.json`). With an authenticated `gh` CLI, it checks version agreement, origin's tag and main ancestry, the published release and its nine required assets, the latest release workflow, and the website's status and New in heading. It reports each check and exits non-zero on failure; it does not update local refs or change the release.

| Variable | Effect |
|---|---|
| `DAWSHA_CLAUDE_COMMAND`, `DAWSHA_CODEX_COMMAND` | Replace an agent's command. Resume arguments are not added when set. |
| `DAWSHA_CLAUDE_ARGS`, `DAWSHA_CODEX_ARGS` | Arguments for that command, space separated or a JSON array. |
| `DAWSHA_SHELL` | Replaces the shell used by Shell tabs and Agents-view commands. |
| `DAWSHA_USER_DATA` | Use another user-data folder. |
| `DAWSHA_LEGACY_USER_DATA` | Explicitly import settings from this older user-data folder. |
| `DAWSHA_SESSIONS_DIR` | Read Claude session files from another folder. |
| `DAWSHA_CLAUDE_HOME` | Use another folder instead of `%USERPROFILE%\.claude`. |
| `DAWSHA_OPS_DIR` | Read ops snapshots from this folder only. |
| `DAWSHA_PIPE` | Name of the named pipe the `dawsha` command uses (default `\\.\pipe\dawsha-<user>`); set it to run a second, isolated instance. |
| `DAWSHA_EXE`, `DAWSHA_APP_ARGS` | The `dawsha` command: program and JSON array of arguments used to start the app when no pipe answers (default: the Dawsha exe itself). |
| `DAWSHA_UPDATE_START_DELAY_MS`, `DAWSHA_UPDATE_INTERVAL_MS` | Tests: delay of the first update check and the gap between checks (default 10 s and 6 h). |
| `DAWSHA_TEST_UPDATER`, `DAWSHA_TEST_UPDATER_SCRIPT`, `DAWSHA_TEST_UPDATER_LOG` | Tests: `fake` replaces the GitHub updater with a scripted one (JSON script) and logs `quitAndInstall` calls to the file. |
| `DAWSHA_APP_VERSION` | Tests: the version the app reports (the e2e runs report the package version). |
| `DAWSHA_OPEN_LOG`, `DAWSHA_NOTIFY_LOG` | Tests: append open-in-editor and notification requests to a file instead of acting on them. |

## Project layout

```
src/shared     types, agents, settings schema, layout, session matching, status-line and ops-feed parsing,
               agent install/update logic, needs-you state machine, themes, contrast, resume index and
               session details, command-line parsing and command handling, command palette matching, layouts,
               comparison and handoff helpers, usage parsing and aggregation, the chat inventory parser and file tree
src/main       window, pty manager, agent launch, settings store, user-data migration, watchers, status-line bridge,
               agent version checks, resume lists and the cross-project session index, git, notifications,
               command-line pipe server and runner, git worktrees for comparisons, usage scan and history,
               the session log tail shared by the timeline and the chat inventory, IPC
src/preload    typed bridge exposed as window.gridApi
src/renderer   app shell, sidebar, grid, pane, quick-pick, resume picker, onboarding, projects and agents views,
               command registry and palette, layouts menu, comparison pair, handoff and usage views,
               theme picker, dialogs, command host, the In this chat tab (renderer/inventory)
build          icons, the dawsha launcher (dawsha.cmd, dawsha-cli.cjs) and the installer PATH script
tests/unit     vitest
tests/e2e      Playwright _electron tests (temp user-data, fake agent commands, the dawsha command over a test pipe)
tests/screenshots  the harness behind docs/screenshots
scripts        icon generation
```

## Notes

- `node-pty` is the Microsoft package (1.1.0). Its N-API bindings are built or selected for the host platform during `npm ci`.
- The xterm WebGL renderer is used when available; xterm 6 has no canvas addon, so the fallback is the DOM renderer.
- Releases are built by GitHub Actions from a `v*` tag. The GitHub release body is the matching `CHANGELOG.md` section, and the same text is embedded in `latest.yml` so the in-app notes match.

## Contributing

Issues and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE) © 2026 Mohamed Fathy
