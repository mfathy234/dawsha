# Changelog

Dawsha 2.0.0 and later, the app rewritten in Rust, have their own notes in [native/CHANGELOG.md](native/CHANGELOG.md).

All notable changes to Dawsha 1 are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and the project uses [Semantic Versioning](https://semver.org/).

## [1.16.6] - 2026-12-20

### Changed

- **Board (pull requests and stories):** one filter row with search (press `/` to jump to it), the switch, and filter pills that read "Author Any". A set pill turns green with an × to reset it, and **Clear all** resets every filter. A new **Build** filter. **Asked to review** shows how many pull requests wait on you. Rows are two lines: the title with the build state as coloured text, then the number, author, project and short review text with first names ("Omar approved", "waiting on Lina"). The only chip is **Your review**. Story rows show the type, sprint and linked pull request, with **Start a session** on hover. Projects that can't be read fold into one line with **Fix in Connected accounts**. Empty sections take one line.
- **Top bar:** Grid, Board and Side panel are pills with an icon and a word, and the word drops on narrow windows. **New session** is one green pill with the ⌄ inside it.
- **Usage numbers:** each limit ring shows its percentage next to it, coloured at 80% and 95%. They stay visible on narrow windows; only the agent marks drop.
- **Pane header:** the focused pane has a flat dark header. "new session" is quiet text instead of a chip, the branch is plain text, and as a pane gets narrower the extras drop in order (new session, tags, branch), so the session name stays readable.
- **Left rail:** the selected project is neutral again, without the green fill.
- **Desktop style:** **New session** in the expanded sidebar is the same green pill, with the ⌄ inside it. The layout switch above the panes matches the top bar's.

### Fixed

- **Desktop style, collapsed sidebar:** the "New session" and "Search Ctrl+K" labels showed next to the icons in the narrow rail.
- **Sidebar rows:** a long session name no longer shows through the ⋯ and × buttons on hover.
- **Pane header:** the agent name now shrinks before the session name does.
- **Terminal links:** Ctrl+click on a link opened it twice in the browser when the agent printed it as a hyperlink.

## [1.16.5] - 2026-12-17

### Added

- **Board look:** the whole app takes a softer design: rounder cards, fixed-height status chips, striped progress bars for plans, limits and missions, and segmented switches. The top bar and the session tab strip stay one compact row; the tab strip is flat, with the state as coloured text, a short striped plan bar and an accent underline on the open tab. Files, HTTP, Databases, Services, Missions, Board, Tools, Settings, Usage, menus, dialogs and toasts follow it, and code and logs stay in a monospace well.
- **Accent:** Settings → Appearance → **Accent** picks **Emerald** (the default) or **Ember**, a warm orange. It applies live on top of any theme, in light and dark.
- **Home Board:** a new default Home for profiles that never customised it. A dark Welcome card with today's progress, limits and the one thing that needs you; a card per agent's limit; **Your day**, a timeline of each session across the hours with a now line and scheduled runs; Needs you with Allow and Deny in place; the pull request steps; Up next; Tokens today; and a Pip card. It reflows to two columns, then one. Customised layouts stay as they are.
- **Pip, more useful:** Pip walks to the pane that needs an answer and shows the question with Allow and Open, sums up what happened while you were away, and has a menu (click or right-click): go to what needs you, start a session, recap my day, a 25-minute focus timer that holds quiet toasts (needs-you, approvals and errors still show), pet, nap, customize and hide. Pip cheers when a pull request merges, a mission finishes or a relay hands over, suggests switching a relay when Claude reaches 80% of its five-hour limit, and naps during quiet hours you choose. **Customize Pip** picks the coat (or **Match accent**), accessory, size and each behaviour.
- **Pip, cuter:** rounder, with bigger shiny eyes, softer ears and paws, and small signs of life (blinking, breathing, ear twitches, a tail wag and a hop). All of it stops with reduced motion.
- **Mini window:** a Pip bar with a one-line summary that opens the session that needs you; sessions grouped into Needs you, Working and Idle (Idle folds and remembers it); a **Compact** mode with one line per session; each agent's own colour; relay chats with **Switch** to the next agent.
- **Tray icon:** while Dawsha is hidden, the tray icon shows Pip's state: needs you, working or quiet.

### Fixed

- **Mini window size:** on smaller screens it opened far too big. It now takes at most about half the screen's height and a third of its width, a size saved on another monitor is fitted to the current one, long content scrolls, and the window is re-fitted when a monitor changes or is removed.

## [1.16.4] - 2026-12-17

### Added

- **Relay chat:** a new kind of session for one chat that you can pass between Claude Code, Codex and Antigravity at any time, to get a different idea or when a quota runs out. Start it from **New session → Relay chat…** (Ctrl+Shift+M) or the command palette. The agent chip in the header switches the active agent. An agent joining for the first time reads the whole conversation (old tool output is trimmed first, never your messages), and an agent you come back to resumes its own session with a catch-up of the turns it missed and the files changed since. Each switch leaves a divider that says what the agent was given, with **see what it got**. Only one agent works in the folder at a time: switching mid-turn asks whether to stop it or switch when it finishes. In Terminal, each agent that joined has its own tab; the inactive ones are read-only with **Make active**. A relay is one entry in Resume, and its tab and sidebar row carry a relay mark plus the agents that joined. A Settings switch hides it from the New session menu.
- **Antigravity (agy):** Antigravity's CLI is a third agent next to Claude Code and Codex. Dawsha finds `agy` on PATH or in its default install folder (or a path you set), starts, resumes and restores its conversations, shows them in Chat view, reads its usage for the limit ring and warnings, turns its quota errors into the limit card, and detects when it is working or waiting for approval. **Antigravity session** is in the New session menus and the palette, Settings → Agents shows whether it is ready, not on PATH, not installed or needs sign-in, and Handoff, Ask two agents, the Mini window, the to-do bar and Missions workers can use it.
- **Limit card:** when a quota runs out, the card offers every other installed agent, not only one.
- **Missions, verification gates:** a task can carry a verification command. After a worker finishes, Dawsha runs it in a throwaway checkout of the worker's result (60 seconds, output capped); a failure goes back to the worker as feedback. The approval dialog lists every command that will run.
- **Missions, merge back:** a reviewed task has **Inspect diff** and **Merge into checkout**. The merge asks first, naming the branch and the target, refuses a checkout with changes in the same files, and undoes itself on a conflict, naming the files.
- **Databases:** **Export…** copies or saves results as CSV, JSON, Markdown or SQL INSERT statements (quoted per engine, with a note or a confirm when the result was clipped). **Explain** shows the query plan for a single read-only statement on PostgreSQL, MySQL, SQLite and SQL Server. **Saved** keeps named queries per connection, encrypted on disk.
- **Ask agent:** send context to a session's agent from Services (a log selection, an error row or a live HTTP request), Databases (the schema of the open table or query) and the Profiler (hot spots and heap diff). Secrets are masked, and the text is typed into the prompt, never sent for you. With no live session it offers to start one.
- **HTTP:** **Pin as baseline** keeps a response, and the **Diff** tab compares the next one with it: status, headers and the body line by line. Environments has a **Matrix** view that lines up every variable across environments and flags missing or differing ones, without showing secret values.
- **Tools:** a **Regex tester** (flags, presets, groups, replace; a pattern that takes too long is stopped), **Text diff**, and a **Dev converter** for timestamps, cron, Base64, Base64URL, URL encoding and hex. All three are in the palette.

### Changed

- **CI:** end-to-end tests run in eight parallel shards, a new push cancels the older run of the same pull request, and a release no longer re-runs the tests that its pull request already passed.

## [1.16.3] - 2026-12-17

### Added

- **Missions flow board:** the Missions workspace now reads as milestones. A progress strip per milestone, tasks grouped under their milestone with what each one is waiting for written out, one callout for the next action, and a details pane for the selected task that also holds the worker timeline and model capacity. Long task titles wrap instead of being cut, and a large plan stays readable at 1024 pixels wide.
- **Companion:** Pip, a rounder chibi puppy with sparkle eyes and blush, is on by default. It never walks after the cursor; its eyes and head follow it anywhere in the window. It squishes and hearts when petted, rolls on a double click, perks up and bounces while you type (Enter is a hop with hearts, repeated Backspace tilts its head), nuzzles when the cursor rests on it, yawns and curls up asleep when you leave it, celebrates when a session finishes and shows a speech bubble when one needs you. Drag and drop has squash, stretch and a soft landing.
- **Companion introduction:** a short first meeting plays once, the first time Pip appears: it peeks in, trots to its spot, waves and shows a four-step card. Esc, Skip or Got it ends it. **Replay introduction** is in Settings and in Pip's right-click menu.
- **Databases, edit in place:** double click a cell (or press Enter or F2) in a table tab to change it where it is. Tab and Shift+Tab move between cells, Esc cancels, Delete or Ctrl+0 sets NULL, and each value is checked against its column type before it is accepted. Changed cells turn amber, a bar counts the pending changes and shows the exact UPDATE, INSERT and DELETE statements, and Save (Ctrl+S) runs them in one transaction on SQL Server, PostgreSQL, MySQL and SQLite with parameters and quoted names; a statement that does not touch exactly one row rolls everything back. Add a row, delete a row (a confirm names it), or Discard (a confirm names the count). A refused save shows the server's own message, highlights the row and keeps your changes. Query results are editable when the driver shows they are one table's rows with its key (PostgreSQL, MySQL, SQLite); anything else, SQL Server results, read only connections, views and tables without a key stay read only and say why.

### Changed

- **Companion:** the Follow cursor mode and its menu item are gone, and the companion is on for existing profiles that never changed it (turn it off from its menu or Settings, and it stays off).
- A double click on a result cell now opens its whole value reliably; the clicked cell is no longer redrawn between the two clicks.
- **Missions:** Missions take documents up to 64,000 characters, enough for a full multi-phase plan. Agent drafts and imports accept 128,000 UTF-8 bytes; constraints and each task's description and checks hold up to 16,000 characters. Markdown table rows now become tasks, and a "What counts as success" section goes to the constraints.

## [1.16.2] - 2026-12-16

### Added

- **Missions agent access:** an opt-in switch in the Missions workspace gives new regular Claude and Codex panes the `dawsha-missions` tools `missions_list`, `missions_status` and `missions_draft`, limited to the same project. Drafts stay unapproved; agents cannot approve, start, run or edit plans. Drafts take up to 12,000 characters and 24,000 UTF-8 bytes. Off by default, and turning it off revokes access immediately.
- **Missions imports:** start from multiple Markdown, text or selectable-text PDF files, a GitHub issue or Azure work item, or the unfinished tasks from another mission. Review and edit the extracted plan before saving a draft.
- **Mission planning:** acceptance criteria in their own section or under a task become editable reviewer checks. File and out-of-scope sections inform ownership and constraints; criteria guide review and are not run as commands.
- **Companion:** drag the puppy anywhere in the window and keep its position across launches, or choose **Follow cursor** from its menu. It turns toward you while you type. Reactions to session activity and short sounds remain optional.
- **Codex helpers:** spawned sub-agents now appear in **In this chat → Helpers** with their state and activity, and in the chat background strip. The view follows their own session logs and the parent session's updates through completion.

### Changed

- **SQL Server databases:** switch the explorer to any online catalog the saved login can access, including catalogs beyond `master`. The selected catalog is a browsing context; it does not change saved connection settings. Existing tabs keep their catalog and show it in the tab name.
- **Tools → Encrypt & decrypt:** setup controls now sit beside the input and output on wide windows and stack on narrower ones. Key actions are grouped beneath their fields, and the input and output panes use the available height.

### Fixed

- Mission planning now keeps prose bullets, nested details and inline acceptance criteria together when extracting tasks from a plan.
- Encryption controls keep keyboard focus when the page redraws after an input change.

## [1.16.1] - 2026-12-16

### Added

- **Companion:** an optional puppy made from the Dawsha bubble sits on the bottom edge. It types while sessions work, waves when one needs you (click it to go there), cheers when one finishes and sleeps when nothing runs. Choose its colour, outfit, size and sound in **Settings → Appearance**, drag it along the edge, or right-click it to change it or turn it off. It is off until you turn it on and stays still with reduced motion.
- **Agents → Missions** lets you import a plan or paste a goal, match tasks to committed files, edit dependencies and acceptance criteria, and save a draft before any worker runs.
- Approved missions use local Git branches, separate implementation and review assignments, quota reserves, manual or automatic handoffs, and persistent checkpoints. Changes stay local for your review. Workers do not run project commands.

### Changed

- **Tools** now has its own place in the main navigation. Open JWT decoder, JSON tools or Encrypt & decrypt directly from Tools or search for them in the command palette. You can still read the current HTTP request or compare the last response.
- **Services → Databases** is now one workspace. The SQL tab is gone. Pick a connection at the top of the table list and unfold a table to see its columns. Click a table to open it in a tab, or open a **New query** tab. The grid fills the page and loads up to 500 rows. Click a header to sort and drag its edge to resize. Click a cell to pick it, Ctrl+C copies it and Enter shows the whole value with JSON indented. Right-click a row to copy it as text or JSON. In a query, Ctrl+Enter runs the selected text, or the statement the cursor is in. A statement that fails shows its error where the results would be. Decimal values show as stored, without float noise such as 526.3199999999999. Drag the bar between the editor and the results to resize them.

### Fixed

- A pane could show another session's conversation. A Codex pane that hadn't sent its first message could take over a background `codex exec` run, or a sibling pane, in the same project, and kept it after a restart. Panes now match a session only when exactly one could fit. Background runs are never matched, and panes already linked to one are released.
- Missions: if a reviewer can't run (missing CLI, timeout or an unreadable reply), the task stays in review and the mission pauses. Before, the task went back to the worker as if the review had failed. An interrupted review stays in review after Recover task.
- Missions: edits to files with Windows line endings keep them. Before, the whitespace check rejected these edits.
- Missions: Stop worker, Retry, Recover and Hand off name the task in their confirm. Remove task now asks first. Saving an edited plan names any finished task it would send back to the queue.
- On narrower windows, the top bar no longer pushes **New session** and Settings off the edge. When it runs out of room it switches to icons, and if it still doesn't fit it hides the limit rings.
- The folders in the Files path above the editor are plain text again, not grey boxes.
- Tools: the Encrypt key and AAD fields have a visible box again. The JWT decoder shows its state, algorithm and dates on one line and decodes as you paste. JSON editors use the height of the window, say when a document is valid, and Format and Minify say they act on both sides.

### Removed

- macOS and Linux builds. Dawsha now ships for Windows only.

## [1.16.0] - 2026-12-15

### Added

- **Files is now a full code editor.** Files open ready to edit. There's a rail for Explorer, Search, Source control, Run & Debug, Tests, History and Profiler; columns you can resize; and a split editor (Ctrl+\). The Explorer can create, rename and move files, select several at once, filter, and show ignored files such as `.env`. Large files and files that aren't UTF-8 open too, with an encoding picker.
- **Language support as you type** for TypeScript and JavaScript (built in), C# (csharp-ls, installed on request) and Python (pyright, if installed):
  - completion with docs, and parameter hints;
  - hover, and errors and warnings in **Problems** without a build;
  - quick fixes (Ctrl+.), rename (F2) and formatting that follows `.editorconfig`.
- **Go to Everything (Ctrl+T)** searches types, files, symbols, members, recent files and commands at once:
  - capital-letter matching, so `OC` finds `OrdersController`;
  - filters: `/` files, `#` symbols, `:` line, `>` commands;
  - Ctrl+Enter opens the result in a split.
  - Related keys: Ctrl+Shift+T searches files only, Ctrl+Shift+O symbols in this file, and Ctrl+G goes to a line.
- **Run bar.** Pick a .NET launch profile or project, a `package.json` script, a Docker Compose service or your own configuration. Then **Run** (Ctrl+F5), **Debug** (F5) or **Run with Hot Reload**.
  - Several apps can run at once, each with its own output tab, its full address and Stop.
  - Build errors are listed in Problems.
  - When a port is already taken, you can stop the process holding it or use the next port.
  - Custom configurations in `.dawsha/run.json` ask before their first run, and again when their command changes.
- **Debugger** for .NET (SharpDbg, falling back to netcoredbg), Node and Python:
  - breakpoints with conditions, hit counts and logpoints;
  - step over, into and out;
  - call stack, variables, watch and a debug console;
  - values shown after each line.
  - Debuggers download the first time they're needed and are checked against pinned checksums.
- **Hot Reload** for .NET runs as its own mode. Saving while you debug shows "Restart to apply".
- **Test explorer** for .NET, Vitest/Jest and pytest:
  - run icons beside each test, and coverage beside each line;
  - failures shown under the line that failed;
  - **Rerun on save**.
- **Local history** keeps every version of a file you or an agent saved, so you can restore any of them. When the file on disk changed under unsaved edits, a **three-way merge** replaces the old choice between "Reload theirs" and "Keep mine".
- **Profiler** for .NET:
  - live CPU, memory and GC counters;
  - a recorded trace as a flame graph and a hot-spot table;
  - a comparison of two heap snapshots.
- **Services** adds:
  - **Performance**: live CPU and memory graphs per service;
  - **Databases**: SQL Server, PostgreSQL, MySQL, SQLite and MongoDB, with **New connection** and **Discover local databases**;
  - **SQL**: a query runner. Read-only connections refuse writes, and a write on any other connection asks first. Passwords are encrypted on this computer.
- **HTTP tools**:
  - **JWT decoder**;
  - **JSON formatter & comparison**;
  - an editor for mock API server routes;
  - **Encrypt & decrypt**: AES-GCM, CBC and CTR, ChaCha20-Poly1305, RSA-OAEP, PBKDF2, scrypt, Fernet, 3DES decrypt, hashes, HMAC and encodings, with keys you can save, encrypted on this computer.
- **Dependency updates** in Files lists outdated npm, .NET and pip packages and updates the ones you pick.
- **Notification center**: one list for every alert, with filters, mark all read, and a jump to what raised it.
- **Keyboard shortcuts** in Settings: record your own keys, with conflicts flagged.
- **Themes and accents**: the Midnight, Graphite and Paper themes and six accent colours.
- **Clipboard history** (Ctrl+Alt+V) for text copied in Dawsha, with search, pin and paste to session. Anything that looks like a secret is never kept, and the history is encrypted on this computer.

### Changed

- Dawsha does less in the background:
  - one shared process sampler replaces three;
  - settings save without pausing the app;
  - background checks slow down while the window is hidden;
  - the Services log only adds new lines;
  - large HTTP responses are stored as files.
- Leaving Files keeps its state, so returning is instant, and hidden Files does no work.
- The slow log no longer reports waking from sleep as a freeze.

### Fixed

- The agent mark in a pane's "from" label is centred.
- Scheduled reviews are kept when Dawsha is closed quickly after a change.
- Quitting stops apps, debug sessions and language servers only after you confirm, and leaves none running.

## [1.15.2] - 2026-12-15

### Added

- **Services** brings local listeners, port conflicts, Docker containers and project commands into one workspace. Select a container to see its logs or a local service to follow its output.
- **Live HTTP requests** show the method, path and response status for new requests to a selected ASP.NET Core service with diagnostics enabled. Refresh checks immediately. No log file is required. This feature needs a local .NET 8 or newer runtime.
- **Schedules and Monitor** let you schedule project reviews and follow active and past runs while Dawsha is open.

### Changed

- Updated the Files workspace, file explorer and inspector, and grouped terminal output by command.
- Improved development server discovery and project selection, with a shortcut to add a project.

## [1.15.1] - 2026-12-14

### Added

- **Dev ports: see which dev servers are running and who started them.** A new **Dev ports** card on Home and a **Ports** card in a session's In this chat panel list the ports in use for development.
  - Each row shows the port, its `localhost` address, the process and its PID, its command, how long it has been running, and the session and project that started it, or "Outside Dawsha".
  - **Open** in your browser or in Dawsha's browser, **Copy** the address, or **Stop** the process. Stop always asks first and names the process and port ("Stop vite on :5173"). Dawsha only stops a process its latest scan found holding that port, refuses system processes and its own, and checks the process hasn't changed since you saw it.
  - When a session's server fails because its port is taken, the card names who wanted the port and who holds it.
  - System and background ports are hidden behind "N hidden · Show". To always list them, turn on **Show system and background ports** in Settings.
  - Ports are only checked, every 5 seconds, while one of these cards is on screen. This works on Windows in any language, and on macOS and Linux.
  - The rows fit any card width. On a narrow card the actions move into a "…" menu and the address shows as `:5173`, so the port is never cut off.

### Changed

- **Home cards are quieter.** Each card is one flat surface with only its title in the header, and every card has the same spacing. Pills, badges and capital-letter labels are plain text now, and the charts are solid bars without glow. Your layout and animations are unchanged.
- **Cards keep their height while they load,** and a card that fails to load shows **Try again**.
- **The Brief card keeps its labels on narrow windows,** with its six tiles in two even rows.

### Fixed

- **Every dropdown uses Dawsha's own menu instead of the system one**, including the Home to-do project, the Mini window's start form, the Files Browser, Config and PR panes, the MCP form, the care checks and the DevOps refresh setting. Menus are placed more precisely near the edges of the window.

## [1.15.0] - 2026-12-14

### Added

- **Home: your day on one page.** Home opens when Dawsha starts and brings together what needs you, what you worked on today, and how the day and week are going. To start on Sessions instead, open Customize and turn off "Open Home at start".
  - **Brief:** counts of sessions that need you, are working or are done, time today against yesterday, spend today and lines committed. Each tile opens its view.
  - **Day summary:** the day in plain sentences, an hour by hour chart, time per project, your daily notes, and **Copy summary** and **Copy standup** (Yesterday, Today, Blockers).
  - **This week:** hours per day, the week total, your day streak, and a trend against last week.
  - **Needs you** with answers right on the card, **Live sessions**, **Projects**, **What I worked on**, **Pull requests**, **Usage**, **Pick up**, **Scheduled** and **Quick actions**.
  - **To-do:** your own to-dos, with an optional project, above the plans your agents are working through. Drag to reorder, or use Alt+Up and Alt+Down.
  - **Focus timer:** 25 minute focus blocks with 5 minute breaks.
- **Arrange Home your way.** Drag a card to move it and drag its corner to resize it; the other cards make room as you go, and Escape puts everything back. From the keyboard, arrows move a card and Shift+arrows resize it. Pick a preset (Overview, Focus, Review, Planning), Comfortable or Compact density, remove cards and add them back from the gallery, or reset with undo.

### Fixed

- **The Board no longer redraws while sessions are working.** It used to rebuild its lists on every bit of session output, which closed menus and lost your hover. Now it redraws only when its own data or filters change.
- **The Board's filters use Dawsha's own dropdown** instead of the system one, like the rest of the app.
- **"Back to" a session stays on one line.** A long session name is cut off with an ellipsis instead of wrapping onto a second line in the HTTP, Files and Board headers.

## [1.14.9] - 2026-12-13

### Added

- **Filter the Board by project.** Both tabs, Pull requests and Stories and tasks, have a Project picker when more than one project is connected. Each tab remembers its own choice; a project you remove or hide falls back to All projects.
- **Stories and pull requests show each other.** A pull request row names the story or issue it belongs to, and a story row names its pull requests with their pipeline status. Open a story to jump straight to its pull requests. Azure DevOps uses the links on the work item and pull request; GitHub uses the issues a pull request closes ("Closes #12"). Search finds a pull request by its story number, and a story by its pull request number.
- **The tab counts follow your filters.** Pull requests shows how many rows your search, Show, Author and Project choices leave, and Stories and tasks now has a count too. Each tab counts with its own filters.

### Fixed

- **Ctrl+click on a link in a terminal opens it once, not twice.**
- **Pull requests opened by a session's sub-agents now show on its Pull requests card too.** They are merged with the session's own, newest first.
- **The Pull requests card in a session now counts every pull request the session opened.** Two cases were missed:
  - A shell call that opened several pull requests at once (one per repository) was read as one, so only the first counted. Each create now gets its own id from the output, in order. When the number of ids doesn't match, Dawsha doesn't guess.
  - A repository given through a variable set earlier in the same call (`ORG=https://dev.azure.com/acme` then `--org $ORG`) was ignored, so the pull request had no link and didn't show as open.

## [1.14.7] - 2026-12-13

### Changed

- **The Morning brief is now the Board.** It has two tabs.
  - **Pull requests** lists your GitHub and Azure DevOps pull requests in full-width rows, grouped by what they need:
    - **Needs you:** reviews waiting on you, your pull requests with a failed pipeline or requested changes, and new comments since your last reply.
    - **Waiting on others:** you had the last word. A pull request moves back to Needs you when someone answers.
    - **Ready to merge:** your pull requests that are approved and passing.
  - **Stories and tasks** lists the user stories, tasks, bugs and issues assigned to you in the current sprint, grouped as In progress, To do and Resolved. Open one to read its description and acceptance criteria, start a session on it, or open it in the browser.
  - Search the Board by title, number, person or branch (press `/` to jump to it).
    - Pull requests can be narrowed to the ones you're asked to review, your own, or one author.
    - Stories can be narrowed to the current sprint or everything open, to you, everyone, nobody yet or one person, and to one type.
    - Dawsha remembers your filters.
  - Story descriptions load when you open one and read as paragraphs, without the large gaps Azure DevOps leaves in pasted text.
  - Pull requests load several at a time, so the Board fills faster. Your own pull request no longer shows as waiting on your review.
  - **Back to …** returns to the session you were in, as in Files and HTTP.
  - Each group folds away. While the Board loads, grey placeholder rows hold the layout. Sessions that are waiting for you are still in the inbox.
- **A calmer pull request review screen.**
  - The header is two compact lines with a back button to the Board.
  - **Start a session on this** opens an agent on the pull request's branch in its own worktree. Once that session exists, the button becomes **Go to session**.
  - **Side by side** shows the old and new file next to each other, with the changed words marked. Dawsha remembers your choice.
  - The file list is one line per file, with added and removed line counts.
  - The diff fills the window.
  - Comments on the whole pull request sit above the diff.
  - While it loads, a placeholder in the shape of the screen shows instead of a line of text.
- **The HTTP workspace matches the rest of Dawsha.**
  - It uses the same buttons and tabs as other pages.
  - **Back to session** is a proper button beside the environment picker, the same one Files uses, instead of sitting in the request tabs.
  - Descriptions in the parameter tables use the normal font.
  - **Bulk edit** sits in the table heading.
  - The timing strip is gone from the response bar.
  - The Environments table no longer scrolls sideways.
  - The Runner command can be copied.

### Removed

- **Gemini CLI.** Google has moved Gemini CLI users to Antigravity CLI, so Dawsha now works with Claude Code and Codex. Saved settings, crews and sessions that mention Gemini still load: the Gemini parts are dropped and everything else is kept.

## [1.14.6] - 2026-12-12

### Fixed

- **1.14.5 did not start after updating.** It failed with "Cannot find module '@codemirror/merge'". The Azure DevOps file diff now uses its own line diff, and a new test makes sure the background process loads only packages the installer ships.

## [1.14.5] - 2026-12-11

### Added

- **Morning brief.** The new Brief view lists what needs you across every session and project, most urgent first:
  - sessions waiting for your permission or answer, with Approve right there;
  - sessions that failed;
  - your pull requests with a failed pipeline or requested changes;
  - reviews waiting on you;
  - work that finished while you were away;
  - your sprint items;
  - which environments have your branch.

  The list is on the left and the selected item's details are on the right. Use the arrow keys to move and Enter to open.
- **GitHub and Azure DevOps.** Dawsha works out each project's service from its git remote. It signs in through the `gh` and `az` command-line tools you are already signed in to, so there is no new login and Dawsha stores no tokens. If you would rather use a personal access token, it goes to the system keychain.
- **Settings > Connected accounts.** It shows:
  - each service's sign-in state, with the exact command to run when a sign-in has expired;
  - a Show in brief switch per project;
  - how often Dawsha refreshes.

  Dawsha only reads, and it asks before it comments, approves, reruns a pipeline or moves a work item.
- **Pull request review inside Dawsha.**
  - The Work tab lists your pull requests from both services.
  - The review screen shows the changed files and the diff, with comment threads on the lines they belong to.
  - You can reply to a thread or resolve it, and comment on any line.
  - You can submit a review as Approve, Request changes or Comment. Comments are kept as drafts until you submit.
  - Outdated threads and comments on the whole pull request can be answered too.
- **Agents from pull requests and sprint items.**
  - Ask an agent to fix this opens a session in a worktree of the pull request, with the comment and its file and line in the prompt.
  - Start session on a sprint item opens a fresh worktree from the remote's main branch, with the item's text and acceptance criteria in the prompt.
  - You see the prompt before the session starts, and text written by other people is marked as untrusted.
- **Pull request status on sessions.** A session whose branch has a pull request shows its pipeline state in the header, for example "PR #1234 / Failed". Click it to open the review.

## [1.14.3] - 2026-12-11

### Fixed

- **The session HTTP tab keeps its calls after a restart.** Dawsha gave every pane a new id on startup, so the tab found none of its earlier calls. Panes now keep their id across restarts. Older calls come back too, where Dawsha can tell which pane they came from.
- **The variable card fits its content.** A long source line, such as a long collection name, wraps inside the card instead of spilling out, and Edit sits on its own row. This applies to both the Classic and Desktop appearance.
- **The Runner uses the width.** The run settings sit beside the run order, and results take the wide column once a run starts. The Run button is one line ("Run 24 requests"), with the collection name in its tooltip, and long request names are cut off with an ellipsis.

## [1.14.2] - 2026-12-11

### Added

- **Variables are coloured and editable where you use them.** A `{{variable}}` is green when it has a value and red when it doesn't. This works in the URL bar, in header and parameter values, in the body, in the Authorization fields and in the Environments table. Hover a variable to see its value, masked if it is a secret, and where the value comes from. Use **Edit** to change it, or **Add** to define a missing one in the active environment.
- **All projects in the HTTP sidebar.** Each project keeps its own collections. The new All projects choice lists every project's collections together, grouped by project. A request opened from that list sends, saves and records history in its own project.

### Changed

- **The HTTP sections are a tab row.** Collections, Environments, History, Runner and Mocks moved from their own icon column to a row of tabs at the top of the sidebar, so History and Runner get the width back in a narrow window.

### Fixed

- **The session HTTP panel shows the response body.** A call made from a session in a different project from the one the HTTP view had open showed "The response body is not kept". The panel now reads each call from the project it was saved under. Open in HTTP brings along the headers and body that were sent. A call that got no response now says that it failed before a response arrived.
- **Clicking a request right after editing the URL opens it on the first click.**
- **The HTTP status bar stays on one line** at narrow widths, and the Authorization fields no longer shrink to nothing when the request pane is narrow.

## [1.14.1] - 2026-12-10

### Fixed

- **No more long freezes from the agent status check.** Two status rules added in 1.13.0 could take from half a second to many seconds on ordinary screens: Codex output that ends in a time like `(12s)` followed by indented lines, and a Claude spinner above wide rows of spaces. The window ran them again on every redraw, so it froze for up to 30 seconds. Both rules are rewritten and take about a millisecond. Status results are now cached per screen, each rule reads a bounded amount of text, a pane only runs its own agent's rules, and any rule that ever takes over 100 ms is switched off for the session instead of freezing the window. A test times every built-in rule on worst-case screens, including the real one that froze.
- **HTTP tools reach Codex and Gemini too.** Their tool timeouts outlast a request, Codex sessions that resume get the tools, and the Dawsha skill tells agents to use `dawsha http` when the tools are missing.

### Changed

- **Agents send HTTP requests without asking.** Never ask is the new default. Ask for writes and Ask for every request are still in Settings > HTTP. Agents still never see secret values.
- **A smoother HTTP workspace.**
  - **Back to ‹session›** returns to the session you came from. The URL box is focused when the view opens and stays focused after Send.
  - The request and response sit side by side in a wide window. Drag the divider to resize; the split is remembered. A new send keeps the last response, dimmed, until the answer arrives.
  - Empty screens offer the next step, and Save can create a collection.
  - Every dropdown uses Dawsha's own menu.
- **The session HTTP tab edits a pasted curl.** Pasting a curl fills in the method, URL, headers and body, so you can change them before Send. A sending row shows the time with Cancel, and your own calls are listed next to the agent's.
- **History copies a call as cURL.** Copy as cURL and Copy response are on every call. Open as new request keeps the headers and body. The newest call is selected when History opens.

### Added

- **Diagrams in Chat.** When an agent answers with a `mermaid` or `plantuml` block, Chat draws it, in the same style as Files. Hover for Source, Copy and Save as SVG or PNG, and click to enlarge. The Dawsha skill asks agents to answer diagram requests this way.

## [1.14.0] - 2026-12-10

### Added

- **HTTP, a request workspace in its own tab.** A new **HTTP** tab next to Skills sends and saves HTTP requests with no agent involved:
  - Collections with folders, and requests open as tabs (Ctrl+T, Ctrl+W, Ctrl+S).
  - Paste a curl anywhere in the URL bar to import it. Copy any request back out as cURL, fetch, C# HttpClient, Python requests or raw HTTP.
  - **Request:** Params with `:path` variables; Authorization (inherit, Bearer, Basic, API key, OAuth 2.0 with automatic token refresh, Digest, AWS Signature); Headers; Body (form-data with files, urlencoded, raw, binary, GraphQL); pre-request and test scripts with the `pm.*` API; Settings for SSL, redirects, timeout, cookies and URL encoding. Bodies and scripts use the Files editor, with syntax colours, folding, Ctrl+F, JSON errors marked, Beautify, and `{{variables}}` that show their value on hover.
  - **Response:** status, a timing breakdown and size; Pretty, Raw and Preview with search; Cookies, Headers and Test results; Save as example.
  - WebSocket requests, a console of every exchange, and a code snippet drawer.
- **Environments and secrets.**
  - Globals, environments and collection variables. Each has a shared value kept in the project's `.dawsha/http` folder, so it goes in git, and a current value that stays on this machine.
  - Secret values are encrypted on this machine and never written to the project folder.
  - Ctrl+E switches the environment.
- **History of every call.**
  - Each request has a **History** tab with every past run: who sent it, the status, the time, and the full response and request.
  - The **History** screen filters all runs, opens one as a new request, and compares a response with the previous run side by side.
  - History stays on this machine, with secrets masked.
- **Runner and mock servers.**
  - The **Runner** runs a folder in order, with iterations, a delay and a CSV or JSON data file, and scores each request's tests. Past runs can be reopened.
  - **Mock servers** serve a collection's saved examples on a local port, with match rules and a live log of calls.
- **Import and export.** Import Postman collections, environments and data dumps, curl, OpenAPI 3 and Swagger 2, `.http` and `.rest` files, Insomnia, Bruno and HAR. Export a collection in Postman v2.1 format. Secrets found on import go to the keychain instead of the files.
- **Agents can send requests, and writes ask you first.**
  - Agents in Dawsha panes reach your collections and environments through `dawsha http` commands and the `dawsha-http` MCP server. Dawsha adds the server only to the agent sessions it starts.
  - An agent never sees a secret value.
  - By default, reads go through and writes ask. Writes are a POST, PUT, PATCH or DELETE.
  - A request also asks when it would send a secret, upload a file, or go to a host none of your saved requests use.
  - The approval appears in the session's new **HTTP** side-panel tab, next to Chat, with **Allow**, **Deny** and **Always on this environment**. That tab also lists every call the session made and has a quick request bar.
  - Collection scripts run only after you trust that collection, and you are asked again when its scripts change.
  - Settings > HTTP sets agent access (Off, Ask for writes, Ask for every request, Never ask), the trusted environments, the history size and the body cap.

### Fixed

- **No more full-core freezes after sleep or a graphics driver reset.** When the GPU dropped a terminal's WebGL renderer, the fallback renderer measured every character of hidden panes that kept streaming. With one pane maximized, the window could sit at a full CPU core for minutes. Hidden panes are guarded at once now, and a visible pane gets WebGL back after two seconds, with at most three tries a minute.

## [1.13.1] - 2026-12-09

### Fixed

- **No more long freezes while Claude asks to proceed.** Two agent-status rules could take seconds to check a screen with space-padded rows, and they ran on every status check while a "Do you want to proceed?" prompt was showing, so the window stalled for 6–30 seconds at a time. The check now takes about a millisecond.
- **Files always offers the way back.** **Back to ‹session›** now shows however you open Files (the nav, Ctrl+P, terminal links, Review or the sidebar) and returns to the session that was in front.

## [1.13.0] - 2026-12-09

### Added

- **Manage MCP servers in Settings.** Settings > MCP lists each agent's servers with scope, transport, an **On in** column for the agents that share a name, and the live connected or failed status from `claude mcp list` (Codex and Gemini show Not checked). **Add server** and **Edit** write Claude (user, local or the project's `.mcp.json`), Codex (`config.toml`) and Gemini in their own format, change only that entry, keep secrets masked, and show errors inline. **Remove** asks first and names the server. Folders Claude has not trusted are never checked.
- **A calmer In this chat.** Cards have quiet hover dots instead of a drag tile. Connectors that are not connected sit in the list with an amber dot and a **Reconnect** button that sends `/mcp`; a folded card keeps an amber mark, and **Manage servers** opens Settings > MCP. Pull requests show an opened, merged or closed glyph and how long ago, open ones first and the rest under **Earlier**. To-do, Files, Artifacts, Helpers, Skills and Commands share one row style. **Compact rows in In this chat** is a new setting.

- **Agent status settings.** Nine switches, grouped into goal cards, control title-spinner activity, expanded approval detection, protected prompt sends, a quiet notice when a prompt does not start, missing-folder recovery, layout snapshots, the agent peek and the reason popover. Agent control is a separate, off-by-default card that asks before it turns on. These preferences are searchable and included in settings export and import.
- **More reliable agent state.** Claude and Codex title spinners hold a session in Working. Agent-specific rules recognise Claude MCP and workflow dialogs, Codex trust and startup update dialogs, and Gemini approvals. Local `agent-rules.json` overrides can replace rules by id, with validation and an explanation API.
- **Peek at an agent.** Clicking a session in the sidebar, the Board or Waiting on you opens a right drawer with that session's live terminal over your layout. It has Keep as pane, Answer, Close and Esc, and quick-answer buttons for the options a permission prompt shows. A Needs you notification opens a centered sheet instead. Turn it off to switch layout as before.
- **Why is it Working or Needs you?** The state badge on a pane opens a popover with the signal, the rule, the matching lines and the time. **This is wrong** opens `agent-rules.json`, creating it with a commented template when it is missing.
- **Detection rules in Settings.** Settings > Agent status shows the rules file path, Open file, Reload and any validation errors, and lists the layout snapshots in **Restore an earlier layout…**.
- **Recover an earlier layout.** Dawsha keeps the last 48 layout snapshots, at most one every 15 minutes. **Restore an earlier layout** in the command palette lists them by time, and corrupt history is backed up.

- **Agents can drive Dawsha.** With **Agents controlling Dawsha** turned on, an agent in a pane can run `dawsha agent list`, `start`, `prompt`, `wait`, `read`, `close` and `skill` to work with other panes. Every pane gets `DAWSHA_ENV=1`, `DAWSHA_PANE_ID`, a secret `DAWSHA_PANE_TOKEN` checked in the main process, and `DAWSHA_CLI`. Answers are JSON, or a table in a terminal. Prompts go through the approval guard (`agent_blocked`, `agent_prompt_stalled`), a started agent reports `agent_not_ready` when it is blocked at startup, and a command can never answer a permission prompt or close a pane it did not open.
- **Ask in the pane.** Opening a pane and typing into another agent ask first by default: a card in the asking pane names both sessions and the full text, with Allow once, a narrow Always (that agent in that folder, or that pair of sessions), and Deny (Esc). Agents read the screens of panes they opened or of their own project; any other pane asks first, and shells are never listed or read. At most 8 agent-opened panes live at once, two levels deep. The command waits up to 2 minutes. A pane an agent opened shows an "opened by Claude" chip in its header and sidebar row, and a toast says "Claude (Platforms) opened a Codex pane" with Show and Close pane.
- **Agent control options.** Choose which agents may use it (Claude and Codex by default), turn each question off, and install or remove the Dawsha skill for Claude, Codex and Gemini from Settings > Agent status. Requests are limited to 5 starts and 30 prompts a minute per pane, prompts to 16 KB, and every action is kept in the notification history.

### Fixed

- **The Pull requests card finds far more pull requests.** Links in the agent's replies and in tool results count, and `az repos pr` output printed as a table, TSV or projected JSON builds its link from the command's flags or the folder's git remote. A bare "PR #15" with no repository is still skipped rather than guessed.
- **Prompts wait for approvals.** Programmatic sends and draft inserts from Files, reviews, compare, handoff, Crew, Maya and Remote Control refuse to type into a session waiting for approval. Approval answers remain available. A sent prompt that shows no working or blocked state within five seconds gets a quiet notice.
- **Missing folders keep their panes.** A restored pane shows the missing path with **Choose folder** and **Close**, preserving its session instead of launching in another folder.

## [1.12.2] - 2026-12-02

### Removed

- **The clipboard question is gone for good.** 1.11.3 stopped asking only on new installs: an install that had saved the old setting still asked "Allow this session to set your clipboard?". The question and its setting are removed, so terminal programs set the clipboard without asking. They still can only write to it, never read it.

### Fixed

- **Rebase-merged worktrees count as Merged & clean.** In **Clean up worktrees...**, a branch merged by rebase or cherry-pick (its commits have new shas in the default branch) was still counted as having unpushed commits, so it was never ticked for removal. A merged branch now has none.

## [1.12.1] - 2026-12-02

### Added

- **A Pull requests card in In this chat.** It lists the GitHub and Azure DevOps pull requests a session worked with, newest first, tagged **opened**, **merged** or **closed**: from `gh pr create`, `gh pr merge` and `gh pr close` (a bare `gh pr merge 57` finds the pull request already listed with that number), `az repos pr create` and `az repos pr update --status completed|abandoned`, the GitHub and Azure DevOps connectors, and links pasted into a prompt. A row opens the pull request in the browser; its menu copies the link. A Pull requests summary tile sits beside the others, and a saved card order gets the new card right after Artifacts.

### Fixed

- **Artifacts lists pages published through the claude-artifacts connector.** Sessions that publish with `publish_files`, `publish_version`, `edit_version` or `create_from_type` showed nothing in the Artifacts card, only connector calls. Those pages now list with their title and link, updates count on the same row, and a page deleted with `delete_artifact` is marked deleted.

## [1.12.0] - 2026-12-02

### Added

- **See what a chat changed in a file.** Clicking a file the chat edited or created in **In this chat** opens the Changes window over the chat on **This session**, with that file chosen, showing only the lines the chat changed. It opens view-only: **Review and commit** in its header brings back the checkboxes and the Commit, Discard and Revert file buttons. Esc or × puts you back where you were.
- **What became of a change.** For a file with nothing uncommitted, the window shows the change since the chat started, committed work included, and says whether it was **Committed**, **Deleted**, put back (**No change**), **Gone**, or changed **Before this tab** opened in a resumed chat. The file stays pinned on top under **From the chat**.
- **Show changes** in a file's right-click menu in In this chat, greyed out when there is nothing to show.
- **Back to the chat from Files.** A file the chat only read, a project that is not a git repo, and a reply card's **Open in Files** open Files with **← Back to ‹chat›** in its header.

### Fixed

- **In this chat keeps its state.** Coming back to the same chat keeps its filter, closed folders and open cards instead of resetting them.
- **The Changes window opens on the file asked for**, whether its path is absolute, relative to a sub-folder, or the same folder spelled two ways (a Windows short name, a symlink).

## [1.11.4] - 2026-12-02

### Fixed

- **Files a script or a generator changed show in In this chat.** When an agent changed files by running a script it wrote, a generator such as `dotnet ef migrations add`, or inline code, its log could not say which files changed, so they showed as read or not at all. The tab now asks git about the repos the session worked in and shows those files edited or created, tagged **git**: the files of each commit the session made (by the commit Claude Code recorded, so exactly), and uncommitted changes written while one of its commands ran. A file you edit between its commands is not counted as the session's.
- **Files the agent writes in its session scratchpad show again**, under their own **Session scratchpad** folder, instead of being hidden.
- **A file created with `cat > file` shows as created** once git sees it is new.

## [1.11.3] - 2026-12-02

### Added

- **To-do progress on tabs, rows and Board cards.** A session with a to-do list shows a small 3/7 chip on its tab and sidebar row, and its current step with a thin bar on its Board card. Hover the chip for the step ("Running tests · 3 of 7 done"). It turns green when every step is done. Every open Claude and Codex session is followed, not only the one whose chat is open.
- **Notifications for to-do lists.** Dawsha notifies "All 7 steps done" when a list finishes, and "<step> looks stuck" once when a working session has had one step in progress for 10 minutes with no activity in its log. Both can be switched off in Settings, Notifications.
- **Clean up every worktree.** **Clean up worktrees...** now lists all of a project's linked worktrees, not only the ones Dawsha made for closed sessions. Each row shows badges (Merged, Never pushed, uncommitted files, unpushed commits, Locked, In use) and the folder's size, and the filters All, Merged & clean and Risky narrow the list. It is also in the Projects view menu.
- **Merged means merged.** A branch counts as merged when it is in the project's default branch (origin's default, else main or master), when every commit has an equal patch there (rebase merges), or when its pull request was merged. Nothing is fetched until you press **Refresh** in the dialog.
- **Safer removal.** Merged and clean worktrees are ticked and risky ones never are. Removing risky ones asks a second time and names what would be lost. A worktree a session is using is never removed. The confirmation lists the folders and the button says how many, and a result list shows what was removed and why anything was kept. A worktree that holds git-ignored files such as .env counts as risky, and the badge names them.
- **Claude Code features in Settings.** A new **Claude Code features** page shows whether the to-do and task switches (`CLAUDE_CODE_ENABLE_TODO_TOOLS`, `CLAUDE_CODE_ENABLE_TASKS`) are on in `~/.claude/settings.json`, and turns each on or off. Every other setting in the file is kept, the file is written safely, and a file that is not valid JSON is never touched. Changes apply to new Claude sessions.
- **Connectors that failed to connect.** The Connectors card in In this chat lists the MCP servers Claude Code could not connect to, with a hint to run /mcp in the session to reconnect.
- **Artifacts in In this chat.** A new Artifacts card lists the pages a Claude session published to claude.ai, newest first, with how often each was updated. A row opens the page in the browser; its menu copies the link or opens the file in Files.
- **Helpers in In this chat.** A new Helpers card lists the sub-agents a Claude session started: running ones first with a live timer, the tool each is using and the tokens it has written, then finished ones with their total time and tokens. A row opens its task, model, branch and latest steps.
- **Continue in a new session.** A button at the foot of In this chat writes a handoff message from the to-do list, the files created and edited, the connectors and skills used and the pages published. You read and edit it, then the same agent starts in the same folder with it as its first message.
- **Reorder the In this chat cards.** Drag a card by the handle that shows over its icon, or press Alt with Up or Down while the handle has focus. The card menu (the dots, or a right-click on the header) has Move up, Move down, Move to top and Reset order. The summary tiles follow the same order, and it is remembered.
- **Shell work shows up in In this chat.** Files an agent reads or changes through shell commands (`cat`, `sed`, redirects, `Get-Content`, `Set-Content` and the like) now appear in the Files tree, tagged **shell**, so a session that works mostly in Bash or PowerShell no longer looks idle.
- **A Commands card.** Every shell command a session runs, newest first, with its purpose, time and failures, plus a Commands summary tile. It updates and animates live like the other cards.
- **Web calls count.** The agent's own web fetches and searches list under a **Web** connector with each URL or query.

### Changed

- **No clipboard question.** A program in the terminal can now set your clipboard without a popup. **Settings > General > Clipboard** brings the question back; programs still can only write to the clipboard, never read it.
- **In this chat from the pane header.** Every Claude and Codex pane has an In this chat button beside Maximize (Ctrl+Alt+I), in the grid and full screen. It replaces the full-screen button that opened the session summary, which is still on Ctrl+Alt+R and in the command palette. The pane's ... menu also has an **In this chat** entry.

### Removed

- **Review this session.** The second agent that reviewed a session's changes is gone. Comments you write on a diff and send to the agent still work.

### Fixed

- **Undo shows after every reply.** On a busy computer an early, empty answer could overwrite the right one, so Undo never appeared under the reply. Only the newest answer counts now.
- **The Side panel tab strip is no longer cut off.** The tabs scrolled sideways in a narrow panel and clipped "Changes". The panel now has a header with the tab's name and close, and under it five equal tabs, each an icon with a short label (**Chat** for In this chat) and its count as a badge. Every tab fits at any panel width, and the arrow keys, Home and End move between them.
- **Quitting leaves nothing behind.** A Chromium helper (the network service) could keep running after Dawsha quit, because Dawsha stops its helpers just before exiting and Chromium restarts the one it stopped. A watcher that outlives the app now ends any helper still left a moment after the app exits.
- **Session tab icons no longer cover the title.** The number, avatar and agent mark sit side by side, and the title starts after them and ends with an ellipsis.
- **Removing a worktree never follows a link.** Every junction and symlink anywhere in the folder, such as a `node_modules` that points into another checkout, is unlinked first and checked again before the folder is deleted. Compare and Tidy up used to look only two levels deep.
- **A folded card no longer leaves a gap** under its header in the In this chat tab.

## [1.11.2] - 2026-12-01

### Added

- **See what a chat used.** A new **In this chat** tab in the Side panel (Ctrl+Alt+I, or **Show what this chat used** in the command palette) lists a Claude or Codex session's to-do list, every connector it called with each call (what it asked, when, and whether it failed), the files it read, edited or created as a folder tree, and the skills it ran. It fills in live as the session works.
- **Watch the agent work.** The In this chat tab animates live activity: new rows slide in, a file read or edited again and a connector called again glow with a fading dot, and the summary numbers bump. **Settings > General > Live activity** turns it off.
- **A file tree with marks.** Files in the In this chat tab show **C** (created), **E** (edited) or **R** (read) with the lines added and removed. Filter to changed or read-only files, open one in Files, add it to the prompt or copy its path. Files outside the project sit in their own folder.

### Fixed

- **Other sessions keeps the right edge.** With the Side panel docked beside a maximized session, the Other sessions column sat between the session and the panel; it now stays at the right edge, past the panel.

## [1.11.1] - 2026-11-30

### Added

- **A session summary.** The button in a full-screen pane's header (or Ctrl+Alt+R) now shows a summary of the session: each prompt you sent, the gist of the reply, the files changed and the commands run. It used to open the Reading view, which did nothing in agents that draw full screen. The Reading view is still there on Ctrl+Alt+Shift+R.

- **Switch between Claude accounts.** Save each Claude login once in Settings > Accounts, then switch from the limits popover, the Accounts page or the command palette. Each account has a name, a colour and its last 5-hour and weekly readings; a switch keeps the login you leave up to date and puts it back if anything fails.
- **A nudge before the limit.** When the active account nears its limit Dawsha suggests the account with the most room, with a Switch button, or switches by itself if you turn that on. The threshold, the limit it watches and how it picks the next account are all settings.
- **Open tabs follow the switch.** Dawsha asks whether to resume open Claude tabs on the new account (picking up each conversation) or leave them running; you can make either the default.
- **Limits belong to their account.** After a switch the limits pill shows the new account's numbers, never the old one's.
- **Limits for every account, always.** Dawsha reads each saved account's 5-hour and weekly usage from Anthropic every few minutes and when you open the switcher, so the numbers show without Claude running. The active account's login is only read, never renewed; a login Anthropic refuses is marked Sign in again.
- **An account button on the main screen.** The active account's avatar and name sit next to Settings (at the sidebar foot in the Sidebar frame); click it to see every account's limits and switch.

### Fixed

- **No more long freezes from sessions you are not looking at.** A session hidden for ten minutes hands back its graphics; redrawing it while hidden measured every character on the screen again, one by one, and froze the window for 5 to 18 seconds. Hidden sessions no longer measure anything until you open them.
- **Closing a session no longer stalls the window** for about a second.
- **The slow log says more.** When the window does freeze, `dawsha-slow.log` now notes how much of the time went to the browser's own drawing work rather than to Dawsha's code.

## [1.10.5] - 2026-11-28

### Fixed

- **Switching between sessions no longer rebuilds them.** Since 1.10.0 a session hidden for a minute gave up its graphics, so going back to it in full screen redrew its whole history and could freeze the window for seconds. It is back to ten minutes, as in 1.9.


- **Search and Settings line up in the sidebar rail.** Their icons sat to the left of the other buttons and the project tiles; every control in the rail now sits on the same centre line.
- **Fewer freezes when you switch sessions.** The scrollbar ticks and block lines of a session measured the screen again and again while output arrived, and the first draw after you opened a session ran at once with the switch. They now measure only when the size changes and wait for an idle moment.
- **Leaving full screen puts the cursor back in the session you were in.**
- **The update popover stays on screen** when the update button is at the bottom of the window.
- **A failed update says what happened.** Network errors such as `net::ERR_CONNECTION_TIMED_OUT` now read "Couldn't reach GitHub. Check your connection and try again.", with the error code in a small line under it.
- **The update button in the collapsed rail is an icon**, not a cut-off word: a download arrow, a red refresh arrow when the update failed, and a dot when it is ready to install.

### Added

- **The slow log names the cause.** When a page task takes over a second, the line in `dawsha-slow.log` also lists the slowest steps just before it and the functions that ran, and the top ten by time are saved next to it as `dawsha-slow-<time>.json` (the newest five are kept).

## [1.10.4] - 2026-11-28

### Fixed

- **The app no longer lags or freezes with many sessions open.** Sessions you are not looking at kept redrawing their screens, highlights, scrollbar ticks and layout measures every time they printed something, which could lock the window for several seconds once a few of them were busy. They now stay quiet while hidden and catch up when you open them. Typing in a busy session answers in about 20 ms instead of seconds.
- **Lighter background work.** Codex session files are read again only when they change, folders that are not git repositories are checked every 30 seconds instead of every poll, and upstream counts are refreshed every 20 seconds.
- **Project icons in the rail match the other tiles.** An icon is now a circle that turns into a rounded square on hover or when selected, with the icon centred inside it, and it is dimmed like the initials tiles when the project has no sessions. The No sessions list in the sidebar dims its icons the same way.

### Added

- **A slow log.** When the app or its window is stuck for over half a second, one line is written to `dawsha-slow.log` in the logs folder (`%APPDATA%\Dawsha\logs` on Windows), at most once every 10 seconds, so a freeze can be traced.

### Changed

- **The “While you were away” card no longer pops up by itself.** The Inbox has the same list. Turn the card on in Settings, Notifications, if you want it.

## [1.10.3] - 2026-11-27

### Changed

- **A calmer rail.** The collapsed rail is one slim column. New session is a round button with a green plus, and Search, Views, Add project, Settings and Expand are plain icons that light up on hover. Project tiles are neutral circles; a project's colour shows only as a thin ring once it has sessions, blue while one is working. A project's own icon sits on a rounded square, never cropped into a circle. The Views count is a small grey badge on the icon.
- **Softer project colours.** Eight muted colours replace the bright ones.
- **The sidebar shows each project's icon.** Every project starts with its icon or initials, says "2 need you", "working" or how many sessions it has on its own row, and projects without sessions sit in a quiet No sessions list at the bottom.
- **Project settings.** A new Project settings… entry in the project menu lets you see where the icon comes from, choose your own image (PNG, SVG, ICO, JPG or WebP, up to 2 MB), go back to the detected icon, use initials, and pick the project's colour.

### Fixed

- **Less work in the background.** The branch name is read straight from the repository instead of running git every 5 seconds, the check pauses while the window is hidden, long terminal sessions are scanned for blocks from where they last settled, and the terminal image cache is smaller (16 MB).

## [1.10.2] - 2026-11-27

### Changed

- **A sidebar rail like Discord.** Each project is a 48px coloured circle that rounds into a square when you hover it or work in it. A white bar on the left edge marks the project you are in, and a short one marks a reply you have not read. An amber count shows how many sessions need you. Projects use their own icon when the repo has one; change it with Change icon… or Use initials. Projects without sessions are listed last, dimmer. Tiles have their border back.

### Fixed

- **The terminal fills the full-screen pane again.** Limit line length in full screen is now off unless you turn it on; 1.10.0 had it on for everyone, which left half of a wide window empty.
- **The session’s tag sits after the branch** in the full-screen header, instead of floating in the middle.
- **The notification count on the Views button** is a small badge in the corner, instead of a number squeezed against the icon.
- **Chat shows long sessions.** A very long session with a large tool output could open in Chat with no messages at all.

## [1.10.1] - 2026-11-27

### Changed

- **No more dots in the sidebar rail.** Projects without sessions are listed after the others in a quieter grey, instead of hiding behind a ··· tile.

## [1.10.0] - 2026-11-27

### Added

- **Reading view.** Ctrl+Alt+R turns a session's terminal into a calm, selectable page you can search and copy from. Line times show when each line arrived.
- **Move around a long session.** Alt+Up and Alt+Down jump between prompts and replies, a sticky bar keeps the current prompt in view, and Ctrl+Shift+O opens an outline of the session. Marks on the scrollbar show where each prompt, failure and reply is.
- **Pick a block, copy it, send it.** Select a whole reply or command output, then Copy as Markdown, Copy as image, or send a failure straight to the agent. Selected text offers quick actions, and words you choose can trigger a notification.
- **Images, ligatures and wider characters in the terminal.** Inline images show inside the session, code fonts can draw ligatures, and emoji and wide characters line up with the cursor.
- **Shell sessions know their commands.** Each command shows a check or cross and how long it took. Rerun it, Copy output, or Send to a session. A long command tells you when it finishes, and the tab and taskbar show its progress.
- **A shell drawer.** Ctrl+` opens a shell under any session, in the same folder, and it keeps running while it is closed.
- **Project command history.** Ctrl+Alt+R in a shell tab lists the commands you ran in that project. Enter puts one on the line without running it.
- **The folder follows `cd`.** A session's folder keeps up when the shell changes directory.
- **Clipboard from SSH and WSL.** A remote program can copy to your clipboard after you allow it, and links in terminal output show what they open.
- **Unread replies and an Inbox.** Sessions that replied while you were elsewhere are marked, and Ctrl+I opens an Inbox with every answer waiting, so you can read, reply and move on from the keyboard. A catch-up card sums up what happened while you were away.
- **Warnings and hand-offs between sessions.** Dawsha warns you when two sessions are editing the same file. Send one message to several sessions at once, keep a note on a session, snooze one until later, and set a when-done rule.
- **Limit line length in full screen.** A setting that keeps long lines readable in a wide window.

### Changed

- **No more flicker.** The terminal no longer resizes when the permission card, recap or context nudge appear, resizes settle before they reach the agent, and sessions you cannot see give up GPU drawing sooner.
- **Quieter, clearer tabs.** Tabs show the project's initials and keep their C, X and G tiles. They say how long ago a session went idle, show plan progress on sessions working in the background, and fold the ones that do not fit into a +N menu.
- **One-row header.** The header fits on one row with the recap beside it, and Review, Commit and Undo sit together under the last reply.
- **A refined sidebar rail.** A Views button holds the sections, state tiles show each project at a glance, and empty projects fold away.
- **Esc in full screen goes to the agent,** so it stops the agent instead of leaving full screen.
- **The whole app, refined.** One type scale and set of weights, matching corner radii, calmer surfaces, a clearer focus ring, gentler motion, and tidier menus, Settings, the review column and empty states. The light theme and right-to-left layouts follow.
- **Ctrl+Alt+R reads back.** It opens the Reading view in an agent's terminal and the command history in a shell. Ctrl+Shift+R stays Resume.

### Fixed

- Acknowledging a crew run now clears its session's unread mark, and marking a board card reviewed does too.
- Rerun stays off while you have typed text the shell has not shown yet.
- The sidebar row shows a session's plan count as soon as the chat reports it.
- Wrapped lines join up in exports, copied replies and the replay text, and worktrees match on their real paths on macOS.

## [1.9.0] - 2026-11-14

### Added

- **Worktree setup for any project.** A session in its own worktree gets the git-ignored local files it needs, such as `.env` or local settings files, copied from a `.worktreeinclude` list. Dawsha suggests the list from what it finds, and never suggests key or certificate files. A setup command, such as `npm ci`, `dotnet restore`, `uv sync` or `bundle install`, runs in the session's terminal before the agent starts. Dawsha suggests one for each stack in the project. If setup fails, you can retry or start the agent anyway.
- **Comment on a diff and send it back.** Click a line in a session's diff to leave a comment, then send all your comments to the agent in one message. Comments follow their line when the code moves, and say Outdated when it is gone.
- **Review this session.** A second agent reviews the last reply, the whole session or the uncommitted changes in read-only plan mode, and its findings appear on their lines with Send and Dismiss, and Fix all.
- **All sessions in Review.** One list of every checkout's uncommitted changes, grouped by session.
- **Watch the pull request.** A session's PR shows its state where the session's status shows: checks running, failed, ready to merge or merged. Fix CI sends the failing log to the agent, once by hand or automatically once per failing commit. Merge when green runs your merge command after a first confirm. GitHub only for now; turn it off in Notifications.
- **Tidy up after a merge.** When you turn it on for a project, a session whose PR is merged closes and its worktree is removed. It refuses when the worktree has uncommitted, unpushed or ignored local data.
- **Diagram previews in Files.** PlantUML files and blocks, and Mermaid in Markdown, show as diagrams with zoom, a Source switch and errors that jump to their line. PlantUML runs on your computer with Java; Dawsha downloads it once, after you ask, and checks it. Nothing is sent to a server. Copy a diagram as SVG or save it as SVG or PNG.
- **Point at the page.** In the Files browser, pick an element and send it to a session with your note and a picture of it. You see the exact message before it goes.
- **A Session panel.** A Session tab in the Side panel shows how full the context is, with Compact and Clear, and the files the session created or edited. In Desktop app style it can sit beside your sessions.

### Changed

- **The Mini window** can hide a session (it comes back by itself when it needs you), says what a waiting session is asking, and has softer cards.
- **The sidebar rail** opens from a chevron at the bottom, and the bell shows its count as a badge in Desktop app style.

### Fixed

- A session could stay "Needs you" for a few seconds after its question was answered, so the Mini window showed nothing to answer.
- The Files bar, breadcrumb and Review rows fit a 1024 pixel window.

## [1.8.9] - 2026-11-14

### Added

- **Keep running in the tray.** Choose in Settings whether closing the window quits Dawsha or keeps it running in the tray. Your agents keep working, and the Mini window and notifications keep coming. Show Dawsha in the tray brings the window back. Quit stays the default.
- **Start with your computer.** Dawsha can start when you sign in, and can start hidden in the tray.
- **A warning before a usage limit.** When Claude or Codex passes 80% of its 5-hour or weekly limit, and again at 95%, Dawsha tells you and says when it resets. Turn it off in Notifications.
- **A context nudge for terminal sessions.** When a terminal session's context passes 85%, one line under its header offers Compact before the agent does it in the middle of a task.
- **Start a session from the Mini window.** The + in the Mini window picks a project, an agent and an optional first message, and starts the session without bringing Dawsha to the front.
- **Pin sessions.** Pin to top from a session's menu or its tab. Pinned sessions get their own group in the sidebar and come first in the tabs.
- **Today in Work.** One line per session that worked today, with how long it worked, the files it committed and its cost, a total, and Copy as text for your standup.

### Changed

- **The Mini window reads like a small conversation.** Your last message as a bubble, the reply below it, and the terminal folded to its last line.
- **One toolbar row in Desktop app style.** Grid, Board, Side panel and View sit above the panes with the 5h and W rings at the end of the row. With session tabs showing, the rings join the tab row.
- **A clearer sidebar rail.** The bell shows its count on the icon, and a chevron opens the sidebar.
- **Faster checks for each change.** The Windows tests run in parallel, so a release takes far less waiting.

### Fixed

- The Mini window showed an older message as the one you sent last when you had written while the agent was busy. Chat now shows those messages too.
- The Mini window's terminal lines could be border rows from the agent's input box.
- A working session's time in the Mini window restarted after you approved a request.

## [1.8.8] - 2026-11-13

### Added

- **A Mini window worth a glance.** Click a session in the Mini window to see what it is doing now and for how long, what you asked it, the first lines of its last reply, the files it changed with Review, its plan, and how full its context is and what it has cost. Its last terminal lines come last.
- **Reply from the Mini window.** Each session has a message box, so you can answer or nudge an agent without switching to Dawsha. It waits with a reason while the session needs an answer to a request.
- **Done moments.** When a session finishes, its Mini window card says how long it took and how many files changed, with Review.
- **Smooth motion in the Mini window.** A working spinner, progress that slides, cards that fade in, out and into their new place, and one soft pulse when a session starts waiting for you. Reduced motion turns it all off.
- **Short session names.** A session you have not named is called by a few words taken from your first message, without paths, links or code, instead of the whole message. The full message is in the tooltip and in Rename.
- **Answer from Windows notifications.** A notification that a session wants to run something has Allow and Deny. They only answer while the session still waits on that same request; otherwise they open the session.
- **Context window.** Each Claude and Codex session shows how full its context is beside its name. Click it for a small window with the numbers, Compact and Clear.
- **Find in Settings.** Type in the box at the top of Settings to find any option.
- **Back to sessions.** Settings has a Back to sessions link, and Esc takes you back where you were.

### Changed

- **Usage limits in Desktop app style.** The 5h and W rings now sit above the panes, where you can see them, instead of at the bottom of the sidebar.
- **Themes with the Warm tone.** Each theme keeps its own colours with the Warm tone on, warmed a little, instead of every theme turning the same grey.
- **Settings looks finished.** One column for every section, buttons that do not wrap, the Desktop app style card says On when it is on, and About shows this version's notes with the full changelog folded away.
- **A tidier maximized view.** The session tabs line up with the pane, and Other sessions matches the Side panel.

### Fixed

- The Mini window showed the agent's input box and status line as its last output.
- Ctrl+K was squeezed against the bell in the top bar.
- The sidebar rail showed a cut-off "Sessions" label and clipped usage rings.
- The Sidebar frame's project list was cut off on small windows.

## [1.8.7] - 2026-11-13

### Added

- **Desktop app style.** Settings has a new Appearance section with three choices, each for both Terminal and Chat. Desktop app style turns all three on at once, and Back to Classic turns them off. Everyone starts on Classic, so nothing changes until you choose.
  - **Quiet panes.** Rounded panes and a calmer header that shows the agent's plan progress. Under the terminal, one line sums up the last reply, with Review, Commit this reply and Undo. The approval card looks the same in Terminal and Chat.
  - **Sidebar frame.** New session, Search and the Sessions, Agents, Files, Work and Skills tabs move into the sidebar, and the top bar goes away.
  - **Warm tone.** Neutral greys instead of blue greys. Your theme's accent stays.
- **Side panel layout.** One session fills the window, with Changes, Plan and Checks beside it. Pick it next to Grid and Board, or as the layout Dawsha opens with.
- **Drag tabs to rearrange.** The session tabs above a maximized pane and in Side panel can be dragged into a new order. The order is the same one the grid uses, and it is kept after a restart.
- **Mini window.** A small window that stays on top of your other apps and lists every session, with plan progress and what each one is doing. Allow or Deny a waiting session right there, click a session for its plan and its last terminal lines, or fold it into one line. Open it from the new tray icon, the View menu or the taskbar's right-click menu. It can also open when you minimize Dawsha.
- **Taskbar.** The taskbar icon flashes when a session starts waiting for you, even with notifications off. Its right-click menu starts a Claude session in one of your recent projects.
- **Plan progress at a glance.** Sidebar rows and the open tab show how far along the agent's plan is, such as 5/7.

### Changed

- **Calm focus** keeps the other sessions readable. Each one keeps a minimum height, the column scrolls instead of squeezing them, and they are dimmed less.
- **Skills** now lists skills linked from another folder, once each, with a Linked note.
- **Sidebar rows** stop reading Claude's status line and its Remote Control notices as what a session is doing, and a long name stops at four lines.

### Fixed

- **Sessions reopen as you left them.** Each Claude pane now remembers its own conversation. Before, every Claude pane in a project reopened the project's latest conversation after a restart. The maximized pane and each pane's Terminal or Chat view come back too. Panes saved before this update cannot be told apart: one per project reopens the latest conversation and the others start fresh, and older conversations stay in Resume.
- **Quitting closes everything.** Command line, Remote Control and browser connections close before Dawsha exits, so no Dawsha process is left running.

## [1.8.6] - 2026-11-11

### Added

- **Rewind to any message.** Hover a message you sent for Rewind to here. Dawsha puts back every file that message's reply and the later replies changed, after a confirm that lists them. New files are marked as ones that will be deleted, and files you changed yourself since are kept. Redo brings them back. Your branch, staged files and the agent's conversation are not touched.
- **Edit a message and send it again.** Edit turns your message into a box in place. Send puts the files back to before it, then sends the new text.
- **Try another way.** Start a second session from any message you sent, in its own worktree with the files as they were then, and optionally with the conversation up to that point. Both attempts keep running, and Compare is one click away.
- **Diffs in the reply summary.** Each changed file in a reply's summary opens its diff in place, with line numbers. Long diffs show the first 40 lines, with Show all and Open in Review.
- **Commit this reply.** Commit only the files a reply changed, with a suggested message. The card says how many other changes stay out. Afterwards it shows the commit with Push and Open pull request.
- **Checks after each reply.** Pick a project's test or build commands to run after any reply that changes files. Results show on the reply's card, and failures go back to the agent in one click, or automatically if you turn that on.
- **Context meter.** The chat box shows how full the context window is. Click it for the numbers, Compact or Clear. Past 85%, a note offers to compact before the agent does it mid-task.
- **Model and effort in the chat box.** Change the model and effort from the chat box. The change shows as a quiet row in the thread.
- **Keep going when a limit is reached.** When Claude or Codex hits a usage limit, chat offers to continue in the other agent, send your message when the limit resets, or remind you then.
- **The plan stays in view.** When the agent keeps a todo list, one line at the top of chat shows how far along it is and what it is doing now. Click it for the whole list.
- **Chat on your phone.** Remote Control gets a Chat tab for Claude and Codex sessions. Sending needs the Terminal input permission; without it the chat is read-only.
- **Clean up worktrees.** Remove the worktrees left behind by closed sessions from the project menu. The dialog shows each worktree's size, age and whether it is merged, leaves ones with uncommitted changes unticked, and can also delete merged branches.
- **Copy session name.** The pane menu, the sidebar's session menu and the Resume picker's row menu can copy a session's name.
- **Export usage.** Usage can export a CSV for a chosen range, grouped by day, project, agent or session. The file stays on your computer.

### Changed

- **A roomier sidebar.** It is wider and can be resized.
  - Each session shows what it is doing on a second line, and long names wrap instead of being cut.
  - Projects show one dot per session instead of the branch.
  - "Needs you" lists a session once, and a find field sits at the top.
- **Closed sessions** fold into one line per project that opens the Resume picker. Rename, tag, remove, Reopen all and Clear are now in the Resume picker.

## [1.8.5] - 2026-11-09

### Added

- **Autocomplete in the chat box.** Type `/` for the agent's slash commands and your own commands and skills, or `@` for files in the project. Arrow keys pick, Tab or Enter inserts, Esc closes without interrupting the agent.
- **Message history and a Stop button.** Up and Down bring back messages you sent. Stop interrupts the agent from chat, and messages waiting in the queue can be edited or removed before they go.
- **A summary after each reply.** A card lists the files the reply changed with their added and removed lines, how long it worked, and Review changes.
- **Undo this reply.** Dawsha takes a snapshot of the project just before each chat message. Undo puts back only the files that reply changed, after a confirm that names them, and offers Redo. Your branch, staged files and other edits are not touched.
- **More in chat.** Runs of tool calls fold into one row, each turn shows how long it took, a bell can ring when the agent finishes, Ctrl+F finds text in the conversation, and prompts you use often can be saved and reused.
- **Usage on the pane footer.** Click the cost on a pane's footer for tokens, cost and limits by agent, and the memory the session uses.
- **Memory per session.** Each pane shows how much memory its agent and the processes it started use.
- **Spending limits.** Give a project a daily or weekly limit in dollars from its menu. Dawsha warns at 80% and at 100%, and the 100% notice offers to pause that project's agents.
- **Pause all working agents.** Ctrl+Shift+. interrupts every agent that is working, after a confirm that says how many.
- **Session presets.** Save a project, an agent, a first message and whether to use its own worktree as a preset, and start sessions from it.
- **Merge back.** A session working in its own worktree can merge its branch back into the branch it came from, with a preview first.
- **Scheduled runs and a task queue.** In Work, schedule a Claude or Codex prompt to run once or on chosen days at a set time, or queue several prompts to run one after another, each in its own session.
- **MCP servers in Settings.** One list of the MCP servers Claude Code, Codex and Gemini use, with how each connects. Turn a server on or off, or open the file it is set in. Secret values stay hidden until you click Show.
- **Search all sessions.** Ctrl+Shift+F, where nothing else claims it, searches the output of every open session.
- **Select words in the agent's input box.** In the terminal, Ctrl+Shift+Left selects the word before the caret, and each press adds one more, up to the whole prompt. Ctrl+Shift+Right gives words back. Backspace removes the selection, typing replaces it, and Ctrl+C copies it.
- **A guided tour.** New users get a short tour of the main parts of Dawsha. Take the tour, in the top bar's More menu, shows it again.

### Changed

- **Smaller installer.** The Windows installer is about 15 MB smaller: unused languages, TypeScript files and packages only the page needs are left out.
- **Hidden terminals sleep.** A terminal that has been out of sight for 10 minutes drops its GPU renderer and gets it back when shown. The agent keeps running. Turn this off in Settings.
- **One tab style.** Every tab row underlines the selected tab, like Sessions.
- **Clearer desktop notifications.** The notification says what the agent is asking, such as "Wants to run npm test", or how its reply ended, with the project and agent in small type underneath.
- **A calmer Resume picker.** Search and project share one row, the agent filter uses underline tabs, and rows show the project only when you search all projects.
- **A roomier Files editor** with a settings gear for font size and word wrap, and a soft glow on progress bars.
- **Calmer chat view.** No sideways scrolling, a thin scrollbar, shell commands described in words, and one "working" line.
- Thin scrollbars everywhere, and layout fixes in the top bar, Agents, Usage, Skills, Projects and narrow panes.

### Fixed

- A hidden menu kept in the page no longer blocks Ctrl+K and other shortcuts.
- Skills and commands whose description is written over several lines in YAML now show it.

## [1.8.4] - 2026-11-02

### Added

- **Background agents in chat.** A Background bar above the message box lists the agents and commands a Claude session sent to the background, what each is doing, how long it has run and whether it is still working, done, stopped or failed. Click one to jump to where it started and read its report.
- **Questions and menus answered in chat.** When Claude asks a question, chat shows its options as buttons, with a box for your own answer. Pickers such as `/model` and Codex's update screen show the same way, and the terminal is one click away.
- **Pictures in chat.** Images you paste and images the agent's tools return show as thumbnails; click one to see it large, copy it, open it or show it in its folder.
- **Attach files from chat.** Paste an image or drop files on the message box. They show as chips you can remove, and go to the agent the same way a drop on the terminal does.
- **Clickable paths in chat.** File paths in replies and on tool lines open in Files at the right line.
- **Richer replies.** Tables, lists, headings, bold and links render. Edits show as coloured diffs with line numbers. Thinking, compaction and slash commands show as quiet rows, and todo lists, plans, your answers to questions and subagent reports show as cards. Messages and code blocks have copy buttons, and times show on hover.
- **Clearer chat states.** "Starting Claude…" while the agent loads, and Sending… or Queued on your message until the agent takes it.

### Changed

- **Calmer top bar.** The selected tab is underlined instead of filled, and Grid and Board sit in a quiet switch.
- **Notifications.** Toasts are smaller, at most three show, and repeats fold into one with a count. The bell groups notifications by project, with Mark all read and Clear all.
- **A tidier Review panel.** Progress and Previous/Next sit on one row, the note to the agent opens from a button, and Callers not updated and Discard file moved into a `…` menu, leaving Commit as the one main button.
- **Faster chat.** Codex messages go out sooner, and chat reads the session four times a second while your message is on its way.
- Removed Ctrl+T. Ctrl+P finds files.
- Removed the Details button from the pane header. Details stays in the pane menu.

### Fixed

- Messages sent from Codex chat sometimes stayed in Codex's input box and were sent together with the next one. Chat now checks that the message left the box.
- A question on screen in chat view no longer sends a stream of "needs you" notifications.
- Continue in Claude or Codex, Copy last reply, Copy current prompt and Clear scrollback are back in the pane menu.
- Go to Definition, references, rename and hover work when the project is a folder inside a larger git repo.
- The first Go to Definition in a large TypeScript project waits for TypeScript instead of guessing by name, and TypeScript starts loading when you open a file.
- Go to Definition by name finds C# types such as `User` in large repos, where hundreds of uses used to hide the declaration.
- Open pull request publishes the branch first, so it works on a branch that was never pushed.
- A message sent right after stopping the agent is no longer lost in chat.

## [1.8.3] - 2026-11-02

### Added

- **Go to Definition, Implementation and References in Files.** F12, Ctrl+click, Ctrl+F12 and Shift+F12. One result jumps, several open a peek under the line, and Back and Forward bring you back. TypeScript and JavaScript answers are exact. C# answers are exact when `csharp-ls` or OmniSharp is installed, and Dawsha offers to install `csharp-ls`. Everything else searches by name, and says "Best match by name".
- **Find your way faster.** Ctrl+T searches files, symbols and text in one box. Ctrl+Shift+O goes to a symbol, Ctrl+G to a line, and breadcrumbs show the symbol you are in.
- **Change code like in VS Code.** F2 renames across files and Ctrl+Shift+H replaces across files, both with a preview and a confirmation. Ctrl+D adds the next match as another cursor.
- **A better code view.** Errors from your runs show in the code, with F8 to step through them. Also folding, indent guides, sticky scroll, hover for type info, call hierarchy and a C# outline.
- **Sharper review.** Word-level highlights, side-by-side Changes, and stage or revert one change from the gutter. F7 steps through changes across files and `v` marks a file as viewed.
- **Work with your agents from the code.** Ask an agent about a selection or symbol with Ctrl+I. See which session edited a file from the gutter, which says plainly when the log only shows the file and not the line. List callers an agent's change did not update, and let Files follow the agent as it edits.
- **A chat view for Claude and Codex sessions.** Each session can switch between Terminal and Chat at any time, and the agent keeps running in its terminal. Activity shows as one line per action with its own icon. Settings has a default per agent, New session can override it, and each session remembers its choice. Gemini and shells stay terminals.
- **A pull request flow.** Open a PR, read review comments and failing checks, and send them to an agent, using the `gh` CLI. Merging asks you to confirm and names the PR.
- **A built-in browser in Files.** Preview your running app, and send a screenshot or console errors to an agent. It is sandboxed from the rest of Dawsha.
- **A Config tab in Files.** See values from `appsettings`, `launchSettings` and `.env` files, which file each comes from and which one wins. Values that look secret stay masked until you click them.
- **Files respects `.editorconfig`.** Indentation applies as you edit. Line endings, final newline and trailing whitespace apply when you save an edit.

### Fixed

- Saving no longer normalises a file with mixed line endings.
- Large files no longer show an empty outline.
- The removed-line count for a deleted file was one too high.
- Enter in Search now runs the search again after files change.
- Clicking a Problem now opens at its column.

## [1.8.2] - 2026-11-01

### Added

- **Choose whether the session you pick moves.** A new switch in Layouts and Settings, "Move the session I pick to the large spot", is off by default. Off, the large session stays put and selecting a side session just focuses it. Make large, in the pane menu, the command palette and on Ctrl+Alt+L, changes the large session on purpose.
- **A warning before you hit a limit.** You get one notification when a limit crosses 80%, and it re-arms after the limit drops or resets.
- **A branch switcher in the pane footer.** Click the branch to find, switch to or create a branch. Pull, Stash, Apply last stash and Fetch are in the same menu.
- **Add big new folders to .gitignore.** A big folder of new files folds into one row in Files and Review with its size, and an Add to .gitignore button.

### Changed

- **Limits take far less room.** The top bar shows one lettered ring per limit: 5h, W for week and a model letter when one is reported. Rings turn amber at 80% and red at 95%, and a click still opens the details.
- **Only agents you have.** Limits and Usage hide agents that are not installed, unless a session you have focused uses one.
- **One less row above your sessions.** Grid and Board moved to the top bar, next to a View menu with Layouts, Dim other sessions, Text size and session counts. Session tabs keep their own row.
- **A slimmer Other sessions rail.** It is 34px wide, with a count instead of a vertical label.
- **A clearer branch button in Files.** The branch name is now the button, with a filter that can also create a branch, and worktrees have their own button.
- **Stash before switching.** With uncommitted changes, every branch switch now asks you to stash first and names the files and the branch. New files stay in your folder unless you tick the box.
- **The top bar fits narrow windows.** Below about 1100px, pages become icons and New session becomes a + button.

### Fixed

- The selected card in Layouts looked quieter than the unselected one.
- Fields in Files had a clipped, doubled border.

## [1.8.1] - 2026-10-31

### Added

- **Switch branches from Files.** A branch button next to the branch name lists your local branches, newest first, and the remote ones you have not checked out yet, with a filter when the list is long. Pick one to switch to it. If you have changes, Dawsha asks first and names the branch. Git is never forced, and if it refuses, Dawsha shows why and changes nothing. New branch… creates one from where you are, and Switch branch… is in the command palette.

### Changed

- **Quieter buttons.** One button style everywhere. Mint is kept for the main action on each screen, and the rest are grey or plain text. Hover is a soft step in the button's own shape, and a selected tab is a lighter surface instead of mint text or a mint ring.
- **Needs you is said once.** A session waiting on you has a thin amber ring and the amber diamond, without a tinted header. The pulse runs three times, then holds still.
- **A calmer approval card.** Allow is the light main button with its Enter key, Allow always is grey, and Deny is plain text with Esc.
- **One-row pane headers.** The number, title, agent and session name sit on one line, with the state and buttons on the right.
- **A flatter sidebar.** Projects are plain rows, the selected session is a lighter row without a border, and titles stay on one line.
- **Shortcuts as keycaps.** Menus, the command palette and the New session picker show each key on its own small key.
- **Usage reads cleaner.** Missing values show as a dash with one note under the table, column headings are no longer in capitals, and By project has a bar for each project.
- **Agents without repeated labels.** The Built in label on every card is gone, roles sit under the name so they are not cut off, and Maya's goal form fits on one row.
- **Fewer type sizes and weights.** Text uses six sizes and two weights, with no italics for emphasis and spacing on a 4px grid.

## [1.8.0] - 2026-10-30

### Added

- **Two grid styles for sessions.** Calm focus, the default, shows one large focused session. Mission control shows equal tiles. Switch in Settings > Appearance, or from the Layouts popover.
- **An approval card that says what it is asking.** A session waiting on you has an orange edge and a card showing the tool, the command and the project, with Allow, Allow always and Deny.
- **Agent pages.** Each agent opens as its own page, with its purpose, model, last run and a Run button, and a Live tab while it runs.
- **Locate a missing folder.** When a project's folder has moved, the sidebar and Projects offer Locate instead of leaving it broken.
- **Settings search.** Find any setting from the search box at the top of Settings, which is now split into sections.
- **Commit details.** In Files > Activity, click a commit to see its author, date, branch, full message and changed files, with each file's diff inline or side by side, and open a file as it was at that commit.
- **Linked skills in Skills.** Skills show their descriptions, and skills kept in a linked folder (a symlink or junction into a synced folder) are now listed, marked Linked.

### Changed

- **A new look.** Dawsha has a new type, colour and spacing system, with Geist and JetBrains Mono bundled so text looks the same on every computer. Buttons, tabs, menus, dialogs, toggles and dropdowns share one style. The light theme is readable, with terminal text at least 4.5:1 against its background.
- **Agent marks are letter tiles.** Claude, Codex and Gemini show as small C, X and G tiles in their colours everywhere in the app.
- **Work and Projects count worktrees under their project,** and Projects lists each project's worktrees beneath it.
- **A top bar with the pages in it.** Sessions, Agents, Files, Work and Skills sit in the top bar, with the page you are on highlighted, next to one usage strip. The More menu is gone; the secondary pages are in the Dawsha menu.
- **Cleaner panes.** Each pane has a clean header and a grouped menu of 13 items. Other actions are in the command palette. Footers appear only when they have something to show, and the details panel slides over the terminal instead of pushing it aside.
- **A sidebar built around your work.** The project tree lists sessions by their task, with a Waiting on you block at the top. Resizing the sidebar works again.
- **Agents with a clear roster.** Maya's goal box sits on top, with the agent cards below. Maya the Lead is shown on her own, so the counter matches the sections.
- **Files shows one diff look.** Discard is kept apart from Commit, so a click on one cannot be mistaken for the other.
- **Clearer What's new.** Each release lists its sections and bullets, so you can scan what changed.
- **Every dropdown uses Dawsha's own menu,** so they look and behave the same everywhere.

### Removed

- **The More menu** in the top bar. Its pages now live in the Dawsha menu.
- **The Paneon settings import.** It is no longer offered in Settings > Import.

### Fixed

- Diffs outside the Changes dialog show their added and removed lines in colour again.
- A compare diff shows its output in the pane instead of waiting at git's pager.
- The Claude plan shown with your account matches the account (Team, Max or Pro).
- Clicking a button in a pane header no longer moves that pane into the large slot.
- The account shown is the one you are signed in with after you switch Claude accounts.
- The top-bar text size buttons (− and +) set one size for every pane.
- Quitting Dawsha closes all of its own background processes, so none is left running after it exits.
- Settings > Import opens its file picker at your Desktop.

## [1.7.6] - 2026-10-29

### Added

- **Agents you keep.** The Agents tab is now your crew. Each agent has a name, role, colour and its own instructions, prompt fields, model, permissions and projects.
  - Eight built-in agents ship with Dawsha: Maya (Lead), Sami (code reviewer), Tarek (debugger), Omar (builder), Hana (tester), Lina (UI polisher), Nour (docs and releases) and Yara (explainer). Duplicate one to change it.
  - Run an agent in any project and pick the model for that run: Claude Fable, Opus, Sonnet or Haiku, Codex or Gemini. Each run opens as a normal session titled with the agent's name, for example "Sami · PR 8841".
  - Runs start lean by default, without your MCP servers. That was about 40% cheaper in our tests than running the same instructions as a skill.
- **Live state on every agent.** An agent's avatar breathes while it works, flashes when it needs you, flashes once when it's done and shows ✕ when it fails, always with a word too. The top bar shows who is on a job, and sessions, the sidebar, Waiting on you and notifications show the agent's name and avatar.
- **Maya, the Lead.** Give Maya a goal and a project:
  - She proposes a plan: who does what, on which model, at what estimated cost.
  - Once you approve it, she runs the agents as normal sessions and shows them as lanes on a board.
  - She asks you before pushing, merging, posting comments or deleting.
  - Dawsha itself enforces her limits: how many agents run at once (2 by default), a budget per goal ($3 by default) and which agents she may use. Change them under "How she leads".
- **Import your agents.** Bring in `~/.claude/agents`, your skills and your Codex prompts. They stay linked to their files.
- **Turn any skill into an agent.** In Skills, "Make an agent" fills in the name, role, fields, permissions, projects and paste patterns from the skill. Every choice says why it was made.
- **Hand a job to an agent.** From New session ▾, paste a correlation id with "on dev", a pull request link or a build link, and Dawsha suggests the agent with its fields filled in.
- **`dawsha crew` commands:** list, run, status and result. The Lead also uses plan, ask and note.
- **Agents on your phone.** Remote Access has an Agents tab: run one of your agents on your PC from the phone, and follow what's on a job and the goal Maya is working on. It's behind a new "Run agents" phone permission, which is off by default.
- **Remote Access status.** Remote Access says plainly whether your phone can reach this PC. It notices a dropped tunnel in about ten seconds instead of two minutes, and offers Reconnect. It can also reconnect on its own, and tell you when the link changes.

### Changed

- **The Remote Access page is rebuilt.**
  - Connect a phone, the connection details, and your phones, where Remove asks first and names the phone.
  - What a phone can do, now enforced on the PC.
  - A recent activity log.
  - The PIN email has a clear description, and once saved it offers Change and Remove.
- **The phone app is refreshed.** Real agent logos, filled cards, big buttons and a light theme, with no capital-letter labels or pills.
- **Files:**
  - The outline and activity panel has its own Hide button.
  - The worktree switcher is shown on the location button ("3 worktrees") and is also in the palette.
  - Loading states and Retry replace empty panels.
  - Markdown previews keep even line spacing.

### Removed

- **The old Agents tab.** The list of background sub-agents, its detail pane, timeline and running counts are gone, replaced by your agents.

### Fixed

- Agent instructions can no longer reach the Windows command shell when Claude is installed through npm. Dawsha starts the real Claude program instead.
- Imported settings can no longer bring agents with full access silently. They become "ask" unless you choose to keep full access.
- Secrets in commands are masked in the Remote Access activity log.
- Switching projects, worktrees or files quickly in Files could show an older result over the newer one.

### Known issues

- A Lead session that you resume later no longer has her goal limits. Start a new goal instead.

## [1.7.5] - 2026-10-29

### Added

- **Problems tab in Files.** Errors from your runs show as clickable `file:line` rows, grouped by file. It reads TypeScript, ESLint, `dotnet build`, and Vitest or Jest failures. Send one problem, or all of them, to an agent's prompt without sending it.
- **Review from a session.** A "Review N files" button in a session's footer opens Files in Review mode on exactly what that session changed.
- **Drag projects in the sidebar in any sort order.** Dropping a project switches to your own order, starting from the order you saw. Pinned projects stay on top. Alt+Up and Alt+Down move the focused project, and the narrow rail can be reordered too.
- **Codex limits.** Codex's 5-hour and weekly limits now show in the usage meter and its popover. Dawsha reads them from Codex's own session files, so they show even with no Codex session open.
- **Limits without a session.** The popover lists every agent's last known limits with their age ("updated 2h ago"), and windows that have already reset are marked as reset. With no agent session focused, the meter shows the agent closest to its limit.
- **Which account each agent uses.** The limits popover shows the signed-in email and plan under each agent, for example "you@example.com · Max", or "API key" or "Not signed in". Dawsha reads only the email and plan name, never your login tokens, and calls no online service for this.
- **`npm run release:check`** checks a release in one go: the version and changelog, the tag, every download, the release build and the website.

### Changed

- **A clearer projects sidebar.** Projects with open sessions sit on their own cards at the top, then pinned projects. Projects without sessions are listed below as compact rows with their branch. Session names wrap to two lines instead of being cut off, and the age moves to the status line. Project costs read "· $74.57 today", and closed sessions collapse to a small "N closed" row.
- **A much smaller app.** With voice dictation gone, the app no longer ships the speech engine. The interface code shrank from 28 MB to 3.7 MB, and the installers are smaller.
- **HTML previews run their scripts**, so interactive mockups work inside Files. They load from a private local address with no network access, and can't reach your other files or the app.
- **Exact line authorship.** Marks on changed lines show exactly which session wrote each line, where the session's edits allow it. Estimated marks are dimmed and say "About".
- **Compact usage meter on narrow windows.** It now shows the agent and its busiest window (for example "62%") instead of disappearing below 1220 pixels. The popover lists model-specific windows, such as Opus week, by name.
- **Real Claude, Codex and Gemini logos** wherever an agent is shown, including the phone app, the timeline search and the Work list.
- **Menus open next to their button** and flip near the window edges instead of opening to the right.
- **"N running" in a session's footer** opens the Agents view filtered to that session. The small activity drawer it replaced is gone.

### Removed

- **Orchestrator.** The lead-agent runs, Boards, History and Settings > Orchestrator are gone, and the Work dashboard counts only sessions. Settings and layouts from older versions still load. Run archives already on disk are left alone, and Dawsha no longer reads them.
- **Voice dictation.** The microphone button, its settings and the speech model are gone. On first start Dawsha deletes the downloaded speech model, and nothing else. Dawsha no longer asks for microphone access.

### Fixed

- The sidebar's pin icon no longer sits under the + and ⋯ buttons on hover. It now follows the project name.
- Pressing Enter right after opening the new-session picker could start nothing.
- Quitting could wait up to ten seconds for the window, and a session starting during quit could outlive the app.

## [1.7.4] - 2026-10-29

### Added

- **Files Search:** press Ctrl+Shift+F in Files to search the selected checkout. Files you ignore in Git are skipped. Search can match case, whole words or a regular expression, and limit to an include pattern. Results are grouped by file; click one to jump to that line.
- **Files Review:** step through an agent's changed files and click a `+` line to leave a comment. Send to agent types every comment, with file and line, into that session's prompt without sending it, so you press Enter. Review also has Commit… with a drafted message and file selection, and Discard file…, which asks first.
- **Agent marks in Changes:** added lines show which session or agent wrote them, with the task and time when you hover.
- **Previews:** Markdown opens as a readable preview with a Source switch, and HTML shows as a static preview with Open in browser. Images show a preview, and changed images get a drag-to-split Compare with main.
- **Send to agent** in Files lists the project's live sessions by name, then New session with this file and Copy as @mention.
- **Files bottom panel:** run commands moved to a bottom panel, with a tab for each run, Restart, Stop and a Problems tab. The status bar shows what is running and on which port.
- **Linked repos:** the Files location menu lists other repos your sessions edited alongside this project.
- **Agents details:** the Agents view has a details pane on the right. It shows the agent's task, its live tool calls or result, the files it touched (click one to open it in Files), and tokens, cost and model.
- **Agents timeline:** a Timeline view shows which agents ran side by side and for how long.
- **Usage limits for every agent:** click the usage meter to see Claude, Codex and Gemini limits with reset times and how old each reading is.
- **Sidebar:** a Waiting on you section at the top lists sessions blocked on you, across all projects.

### Changed

- **Projects sidebar:**
  - Projects show their branch and a quiet "2 live" or "needs you". The + and ⋯ buttons appear on hover or keyboard focus, and a click on a project folds it.
  - Sessions show their full name, their age and a status word.
  - The filter sits behind the search icon (Ctrl+Shift+O).
  - Sort by recent activity, name or your own order, and hide projects without sessions.
  - The narrow rail shows each project's initials and opens its sessions in a flyout.
  - The project menu has Open in Files, Rename and Remove from Dawsha. Remove asks first and says the folder stays on disk.
- **Agents:** one All · Running · Failed · Done filter with counts, flat rows whose second line shows the latest tool call or the result, and Export as Markdown in the ⋯ menu.
- **Files layout:**
  - One button at the top shows the project, branch and worktree.
  - The explorer has Files, Search and Review modes, with foldable Changes and Open in sessions sections.
  - The toolbar is down to File/Changes, Send to agent and ⋯.
  - An inspector shows the outline and the agents and commits that touched the file.
- **Dawsha Cards:**
  - Slightly lighter, clearer layers.
  - Terminals sit flush in their cards instead of a dark inset well.
  - The focused session has a soft neutral ring instead of a green outline, other sessions are a little dimmer with a hollow cursor, and a session that needs you has a solid orange ring.
  - Done is sage green, so the bright green is only for buttons and the cursor.
- Other derived dark themes get the same clearer layers. Graphite Cards and Nord have slightly brighter secondary text so it stays readable.
- **Highlights:** rule colours are swatches you can see, with a live preview, instead of a plain dropdown. The remaining plain dropdowns use Dawsha's own menus.

### Fixed

- The usage meter showed another agent's limits when the focused session had none. It switched between Claude and Codex numbers without saying whose they were. It now names the agent, and says "no limits reported" rather than borrowing numbers.

## [1.7.3] - 2026-10-27

### Added

- Files has a branch/worktree dropdown. Select an existing checkout to browse it without switching a Git branch or moving an agent. Open files and unsaved edits stay with their own checkout.
- Delete a file or folder from its Files context menu, with confirmation and the system Recycle Bin or Trash. Unsaved edits are named before deletion; permanent deletion is never used as a fallback.
- Run commands from Files in the selected checkout. Dawsha detects .NET solutions, runnable projects and launch profiles, and Node package scripts. Review or edit a command, save a local override, or add your own when detection cannot find it.
- Each run has separate output, status and Stop controls. Runs keep their original working directory when you browse another checkout.

### Changed

- Agents groups use compact headers, quieter separation, and summaries beside each title. Running, done and failed states have readable colours in dark and light themes, with text labels as well.

## [1.7.1] - 2026-10-27

### Added

- Session groups in the Agents tab fold. Groups with running or failed agents stay open, and finished ones fold to one line, such as "31 agents · 31 done". Click a header or press Left and Right to fold or unfold, or use Expand all and Collapse all. Dawsha remembers each group.
- Ctrl+Shift+J jumps to the next session that needs you. Ctrl+J still adds a new line in Claude Code.
- Files: a click opens a file in the preview tab, and Ctrl+click opens it in a new tab. Ctrl+click on a file path in a terminal opens it in Files at that line.
- Files: code is coloured like VS Code's Dark+ and Light+ themes for every language, and files show type icons in the tree and tabs.
- Right-click a file in the tree, a tab or a file path in a terminal to open it in Files or in a new tab, add it to the prompt, copy its path or relative path, open it in VS Code or show it in File Explorer.

### Changed

- Clear structure without borders. The window has distinct layers: the canvas, the top bar and sidebar, the panes, and popups. Terminals sit in a recessed well. Thin seams appear only where whole areas meet.
- The focused session has a green ring, a bold title and a raised header. A session that needs you has a dashed orange outline and says "Needs you".
- The top bar shows Sessions, Agents, Files and More. Projects, Usage, Work, Orchestrator and the other views are under More.
- The 5-hour and weekly limits show their battery gauges again, which turn yellow at 70%, orange at 80% and red at 90%.
- Focus rings show only when you use the keyboard, not after a click.
- In the light theme, terminals are light. The "Dawsha Daylight, dark terminal" theme keeps a dark one.
- Settings, the board, Files and the Agents tab follow the same layers. The orchestrator board no longer uses a coloured side stripe.
- Built-in themes without their own well (Dawsha Cards, Graphite Cards, Nord, GitHub and others) now use the shared layer ladder, so their backgrounds shift slightly.

### Fixed

- Closing the pane actions menu with Escape returns focus to its button, so the command palette shortcut works immediately.
- Agents group fold choices are saved with the app settings and survive a quick quit and relaunch.

## [1.7.0] - 2026-10-27

### Added

- The Files view, a light editor beside your sessions. It is a new tab after Agents, opened with Ctrl+Shift+E. It shows a file tree for each project and worktree with git badges (M, A, D) and the filters All, Changed and Open in sessions.
- Files open read-only, so you can select and copy freely. The Changes toggle shows what changed since main, and back. Press E or Edit for a small edit and Ctrl+S to save. If an agent changes the file meanwhile, a bar offers Reload theirs or Keep mine. Deleted files open on their changes.
- File tabs, preview or pinned, are remembered for each project.
- The right panel of the Files view lists the sessions that touched the file and an outline of it.
- Add to prompt types @path, with the selected lines, into the focused session. Open in VS Code and Copy path are there too. Only files inside your projects can be read or saved.
- Ctrl+P quick open works from anywhere, terminals included, with a preview. Enter opens the file in Files, Alt+Enter adds it to the prompt and Ctrl+Enter opens it in VS Code.
- Sessions get a tag colour automatically. It comes from the branch (feature/ is Feature, fix/, bug/ and hotfix/ are Bug, and docs/, review/ and research/ match their tags) or, without a branch, from the conversation title in English and Arabic words. A tag you set always wins, and closed sessions keep their branch. The Tag colours setting and a command in the palette turn the colours off.
- A Dim others switch in the top bar. Dimming is now off by default.
- A setting to hide the one-line recap.
- A right-click menu with Copy, Cut and Paste in text fields and the editor.

### Changed

- The context battery turns yellow at 70% instead of 50%, orange at 80% and red at 90%. Usage limits follow the same steps.
- Panes are calmer. They have no coloured top bar, the state shows as an icon and a word, the recap is plain text, and the focused pane lifts with a soft shadow instead of an outline.
- Popups, dialogs, menus, the resume picker, the groups in the top bar, the board, settings and the main views use fills and soft shadows instead of borders. Focus rings stay clear for keyboard users.
- Sidebar rows show time and cost on their own line. The × and ⋯ buttons appear on hover or focus and never cover text, and ⋯ offers Close and Remove.
- The Agents tab lists background agents grouped by session, running first, each with a small bar scaled to its session, instead of a 24-hour timeline.

## [1.6.2] - 2026-10-26

### Added

- The Agents tab, right after Sessions, shows every background agent your Claude Code and Codex sessions started, across all projects, on a timeline with one row per session. Filter by status, agent, project, time range and text, and choose whether Codex's automatic safety reviews show. Select an agent to see what it did, its model, time, tokens and cost, its last step and its result, and go to its session, show its file or copy its result. The tab shows how many agents are running. Open it with Ctrl+Shift+L.
- Continue in another agent hands over the whole conversation. Dawsha saves the session's transcript to a file and asks the new agent to read it first and say where things stand, along with the goal, files touched, what's left and the last error. The dialog shows the file, with Show in folder and Copy path, and the prompt can be edited before it's sent. Sessions without a transcript yet fall back to the recent terminal output.
- Notifications. A bell in the top bar keeps the last 50 notifications, including sessions that started needing you, with their Reopen, Undo or Go to session action. Clear asks first.
- Session tags. Mark a session Bug, Feature, Review, Research or Docs from its menu in the sidebar or the pane menu. The tag shows in the sidebar, the pane header and the board, and stays with the session when it's closed and reopened.
- Rename a session from the sidebar with F2 or a double-click, open or closed.
- Drag projects in the sidebar to reorder them.
- Reopen all the closed sessions from Today, Yesterday, This week or Earlier at once.
- Closed sessions show what they cost, or their tokens when the cost isn't known.
- Closed sessions in the command palette. Search them by name or project and reopen one.
- Each pane shows a one-line recap of what the session is doing, taken from Claude Code's own recap when it prints one.
- A setting to stop dimming the sessions you're not working in.

### Changed

- The screen for installing and updating Claude Code, Codex and Gemini CLI is now called Agent tools.
- Three sessions no longer leave one stretched across the bottom: the first gets a tall column on the left and the other two stack on the right. Five sessions get the same tall column with four on the right, and no session count leaves one pane alone on a row.
- Each pane has a coloured top edge for its state (needs you, working or idle), the top bar counts idle sessions too, and the approval bar sits at the bottom of the pane.
- Small panes keep their name and their Maximize and Close buttons, and hide less important details first.
- The resume preview says what a session was about and where it ended, in plain text without markup, with its message count and active time. Sessions other tools started, such as automatic summaries and safety reviews, are hidden unless you tick Show automatic sessions.
- The project list in the resume picker and the lists in Ask two agents use Dawsha's own menus.
- Dialogs, pickers and popups share one look and open with a short fade.
- Empty sidebars and board columns say what to do next, with a button for it.
- The project menu in the sidebar works with the arrow keys, and focus returns to the project after Pin or Move.

### Fixed

- Installing Claude Code from Dawsha no longer breaks an existing install. Dawsha now finds Claude Code installed with npm anywhere (custom npm folders, `%APPDATA%\npm`, nvm, Volta and fnm), never runs the native installer over it, and updates each install the way it was installed. Sessions start with an npm-only install on Windows. When two installs are found, Dawsha changes neither and shows both with the commands to remove one. On macOS and Linux it uses the right installer command.
- The resume picker's project menu opened behind the picker.
- Unfocused sessions in light themes no longer look washed out.

## [1.6.1] - 2026-10-25

### Added

- The sidebar filter finds sessions too. Type part of a session name, open or closed, and its project shows with just the matching sessions, even when the project or its closed sessions are folded.
- Pin a project to the top of the sidebar, and move projects up or down, from the project's ⋯ menu. The order is kept after a restart.
- The collapsed sidebar shows each project's status: a count when sessions need you, a dot while one is working. Hovering says which.
- Move around the sidebar with the keyboard. Up and Down go through projects and sessions, Home and End jump to the ends, Right and Left open and fold a project, and Delete removes a closed session. Down from the filter box goes into the list.
- Clear closed sessions. The eraser next to Closed sessions empties that project's list after you confirm. The sessions stay on disk and Resume still finds them.
- Undo after removing a closed session from the sidebar.

### Changed

- Closed sessions in the sidebar list the most recently closed first, grouped into Today, Yesterday, This week and Earlier, and each one shows how long ago it was closed (hover for the exact time).
- A project shows its five latest closed sessions, with Show all for the rest.
- Closed sessions fold away: click Closed sessions under a project to hide or show them. Folded projects and folded closed sessions stay folded after a restart.
- Every popup has an X to close it: dialogs, the command palette, the new session and resume pickers, the branch and replay pickers, and the layouts, theme and update popups. The X does the same as Esc.
- Notifications have an X too, and stay on screen while the pointer is over them, so a Reopen, an Undo or an error can be read before it goes.

## [1.6.0] - 2026-10-19

### Added

- Arabic in every session. Replies and prompts in Arabic show joined letters in right-to-left order, with numbers and English words kept in place and harakat intact, in Claude Code, Codex, Gemini and shell sessions and in Replay. Claude Code lays Arabic out itself, and Dawsha keeps its layout while joining the letters. Copy, Copy last reply, Copy prompt, transcripts and find work in normal reading order, so an Arabic word you type into find matches Claude's reply. The terminal text itself is never changed.
- A bundled Arabic font (IBM Plex Sans Arabic), sized to match the code font, so Arabic looks the same on every computer. Text boxes switch to right-to-left as you type Arabic, and Arabic session titles read correctly in the sidebar, board and panes.
- Voice dictation. Press the mic in a pane header or Ctrl+Shift+Space, speak Arabic or English, and press it again. The text is typed into the session, or into the text box you were in, without sending it. Speech becomes text on your computer with Whisper large-v3-turbo, which handles Egyptian and Gulf Arabic and Arabic mixed with English. The model downloads once (about 570 MB) and then works offline. It starts loading while you speak, so text arrives about two seconds after you stop.
- A live microphone level while you dictate, and a microphone picker in Settings > Voice dictation. If the microphone sends only silence (a muted or switched-off headset), Dawsha says so and names the microphone instead of typing nothing.
- Keyboard shortcuts sheet. Press Ctrl+/ or search the palette for Keyboard shortcuts to see every shortcut, grouped and searchable.
- Reopen a closed session. Closing an agent session shows a toast with Reopen for a few seconds.
- Remote Control checks its connection. While it is on, Dawsha checks the public link every minute, after the computer wakes or unlocks, and before it shows the link or code. If the connection has dropped, it reconnects and shows the new link with a note to scan it again, instead of a link that no longer works.

### Changed

- A calmer pane header. It keeps New terminal, Dictate, Pane actions, Maximize and Close. Session timeline, Replay, Open in VS Code and Move pane are in the pane menu and the palette.
- Full mode keeps every session name on one line, cut off with an ellipsis and shown in full on hover, in normal case with the agent's icon. Each session's close button sits right next to its name.
- In full mode and in the board peek, Esc inside a terminal always goes to the agent, so one press interrupts it. Leave full mode with Ctrl+Enter, the restore button, or Esc outside the terminal.
- Orchestrator: Mark as done closes the run's panes and removes every worktree it created, along with its merged branches. Branches with unmerged work are kept and listed, with a Retry clean-up button.
- Orchestrator: a working lead shows as Coordinating, and tasks that are waiting say why.
- In a pane with several terminal tabs, Tab and Shift+Tab go to the agent or the text box you are in, so Claude Code's Shift+Tab mode switch and shell completion work there. Switch tabs with Ctrl+PageDown and Ctrl+PageUp.

### Removed

- Snippets. Existing snippets in your settings are ignored.

### Fixed

- Orchestrator: work added after a run was reported as finished now starts. Before, the new tasks waited until the old "finished" question was answered.
- Dialogs never grow taller than the window. They scroll inside it, so their buttons stay reachable on small screens.
- Closing the session shown in full mode moves to its neighbour instead of leaving full mode, and the strip shows the same status words as the sidebar, including Needs you.
- A session started from the quick pick gets the keyboard.
- Pane, tab and sidebar menus close on a second click of their button, and stay inside the window.
- Escape from the timeline search returns to the terminal, and Escape closes Replay from its Skip idle box.
- Clearing a recording limit box keeps its value instead of saving the minimum, which could remove recordings.
- Settings import names orchestrator settings, counts the sessions Replace will close correctly, and says what it removes on the button.
- The Work view refresh and the run dashboard no longer take the caret out of a ticket editor or a handoff note.
- A reply sent from the board peek counts as a prompt for Copy last reply and Ctrl+Up.
- Remote Control: Disconnect clears the used pairing code, and the Cloudflare email box has an accessible name.
- Smaller fixes: the Tickets tiles fill their row, New run says Start run, an empty project name no longer marks the folder invalid, shortcut hints show Cmd on macOS, and the run dashboard shows a finished agent as done.

## [1.5.0] - 2026-10-17

### Added

- Orchestrator. Open it from the top bar, describe a feature or a bug, and pick the project. A lead agent sizes the work first (small, medium or large). It does small and medium work itself, and for large work starts only the agents it needs: implementers, a spec writer whose spec and mockups you approve before anything is built, and reviewers that use the agent's built-in code review. Every agent runs in its own visible pane and git worktree, so your checkout stays untouched, and a run can mix Claude Code and Codex.
- Bug runs use a single agent. Pick Claude or Codex; the model comes from your plan.
- Per-run choices in New run: the lead's model, and "Lead works alone" to keep the run to one agent.
- A dashboard for every run: its stages, the lead's estimate, tasks, every agent with its model, state and cost, and the total cost. Restart an agent that is stuck (it continues the same task in the same worktree, after a confirmation), or continue a task on another model.
- Human review collects every question the agents ask you. When a run is ready, choose Mark as done, or Push and open a PR, and add instructions for the lead, for example a missing database migration.
- Boards show the tasks of all runs in columns from To do to Done, filtered by project, run, role or model. Finished runs move to History, where you can search and export them.
- Settings > Orchestrator holds plans (Default and Budget), agent profiles with model and effort, and prices. Anthropic list prices are filled in, so costs show without setup.
- Work dashboard. Open Work in the top bar to see what you did today, this week or this month, per project or in total, and step back with ‹ and ›. Each session or orchestrator run is a Feature, a Bug, an Other change or a Conversation, worked out from its branch and your own commits. Time is the exact active time from the full transcripts; breaks over 5 minutes do not count.
- A Tickets tab groups the sessions of one branch into a ticket. Give a ticket your own name and a link that opens with a click. Names and links stay on this computer.
- Search and a project filter in the Work view, with a project chip on each item when all projects are shown.
- Copy summary copies standup text for the period, tab and filters you are looking at.

### Changed

- The orchestrator is a normal feature, on for everyone. Settings no longer has an Experimental section.

### Fixed

- Remote Control no longer fails while a new Cloudflare address is still spreading. It shows Connecting… and gives you the link once the address works, checking public DNS so a router that cached an early "not found" does not block it. If the address never comes up, it gets a fresh one once before showing a clear error with Try again.
- Remote Control errors are readable messages instead of "Error invoking remote method".
- Installing cloudflared works on more PCs. Downloads retry, go through the Windows proxy or HTTPS_PROXY, and fall back to GitHub's release pages when its API rate limit is reached. 32-bit and ARM Windows get a build that runs, an existing cloudflared install is used, a broken copy is downloaded again, and a file held by antivirus is retried. If it still fails, the error gives the manual download link and the winget command.
- Behind a proxy, the tunnel connects over HTTP/2, which proxies let through.

## [1.0.0] - 2026-10-15

### Added

- Session timeline. Open it from the Timeline button in a pane header, the pane menu, the command palette (Show session timeline) or Ctrl+Shift+T. It lists a session's prompts, replies, file reads and edits (with added and removed lines), commands, test runs (with pass and fail counts for npm, pnpm, vitest, jest, pytest, go, cargo and dotnet), errors, state changes and the permissions you answered from Dawsha, each with its time. A state bar shows how long the session was working, needing you and done, using patterns as well as colour. Filter by All, Prompts, Edits, Commands, Approvals or Tests, search with highlighted matches and Enter or Shift+Enter to move between them, and open Insights for time spent in each state, how long you kept the agent waiting, the files edited most, commands run, test trends, permission prompts and cost. Click an edit to see that file in Changes, and export the timeline as Markdown. State changes and answers are kept in memory only, so they start fresh after a restart.
- Search all sessions from the timeline. Switch the search box to All sessions, or use Search all session timelines… in the palette (Ctrl+Alt+F), to look through the prompts, replies, files, commands, test results and errors of every Claude, Codex and Gemini session of your projects, including closed ones. Results are grouped by session with up to three highlighted matches each, and can be narrowed by project, agent and event type. Clicking a result jumps to that event in the session's pane, or opens the past session read-only with a Resume session button.
- Replay any session. When you turn on Record sessions in Settings (off by default, because a recording keeps everything a terminal prints, including secrets you display), Dawsha records every terminal as a standard asciinema .cast file in its data folder (recordings/<date>/), readable only by you, with a small sidecar file naming the project, agent, title and folder. A recording stops at 32 MB and says so in the replay. Choose Pause recording in a pane's menu to stop capturing one terminal for a while. Choose Replay session in a pane's menu or with the Replay button in the pane header and the timeline, or Replay a session... in the command palette to pick from all recordings, newest first, searchable by title, project, agent and date. Works for sessions that have already exited.
- The Replay view plays a recording in a read-only terminal at its recorded size, with Space to play or pause, 1x, 4x and 16x speed, Skip idle time, a scrubber with markers for prompts you sent, permission prompts and the end of the session, and previous and next marker buttons. Dragging the scrubber jumps to any moment. Esc or Back returns to where you were.
- Search inside a recording. Matches are listed with their time, and choosing one jumps there and highlights the text. The At this point panel shows the time elapsed and a Copy screen text button.
- New Recordings settings in General: turn recording on or off (off by default; with it off, Replay explains what recording stores and offers a Turn on recording button), how many days to keep recordings (14), a maximum total size (1 GB) with oldest-first cleanup at startup and once a day, Open recordings folder, and Delete all recordings... which asks first and names how many recordings and how much space it will free.
- Approve or deny agent permission prompts from a paired phone (Remote Control, beta). A new Approvals tab lists every prompt waiting on you, with the command or edit, the agent and project, and how long it has waited. Allow once, or Deny with a quick reason or your own message that is typed into the agent. The phone also keeps a list of recent answers, desktop ones included.
- A separate "Let paired phones answer permission prompts" permission in Settings > Remote Access, off by default, and enforced on every approval request. Paired phones keep the permissions they already have.
- Phone notifications for new prompts, with Allow and Open buttons where the phone supports them (Deny is answered on the Approvals tab, so it can carry a reason), while the Dawsha page is open in the background. Optionally only when this computer has been idle for a few minutes. Alerts do not reach a closed browser.
- A safety rule for the phone: edits outside the project folder, and to CI and config files (.github, YAML, package.json, lockfiles, .env), can only be denied from the phone unless you turn on "Phone can allow edits to CI and config files". Detection reads the prompt text, so it is best effort.
- Switch the Sessions view between Grid and Board from the top bar, the palette ("Switch to board view" and "Switch to grid view") or Ctrl+Shift+B. The board has four columns: Needs you, Working, Done and Reviewed. Cards move by themselves as sessions change, and the choice is remembered.
- Act on sessions straight from their cards. Allow or Deny a permission prompt, see the last lines of a working session, open Changes, Timeline or Replay on a finished one, and mark it reviewed with a button or by dragging it to Reviewed. Close all reviewed sessions at once after a confirmation.
- Peek at any card. Click it to see the session's live terminal beside the board and send it a reply, then Open in grid to jump into the pane. Escape closes the peek, and you can also click into its terminal and type there.
- Filter the board by project and agent.
- Move Dawsha to a new PC with Settings > General > Back up and move, or the palette ("Export settings…" and "Import settings…"). Export saves your projects, snippets, layouts, highlight rules and preferences to one file. Import shows what will change, then lets you Merge (add what is new, keep what you have) or Replace (after a confirmation that names what is replaced). Projects whose folders are missing on the new PC are flagged. Remote Access, full-access settings, open sessions and usage history are never exported.

### Changed

- Ask before closing a session only while it is working. Idle, done and exited sessions close straight away.
- Replace the plain project and agent drop-downs in the all-sessions timeline search with styled filter menus that match the rest of the app, with agent logos, check marks and full keyboard support.

### Fixed

- Notice a permission prompt drawn near the top of a tall terminal, for example after the agent clears the screen. Dawsha only looked at the last few rows, so such a prompt could go unnoticed, and Needs you showed up late.
- Keep the top bar from overlapping at medium window widths, and fit the Remote Control tabs and their badge on small phones.
- Keep the close confirmation small when a session has a long title. The title is shortened in the heading and on the button, and Cancel and Close stay on one row.

## [0.5.3] - 2026-10-14

### Changed

- Say what the top bar text size buttons do: they resize every pane, while Ctrl+= and Ctrl+- (Cmd on macOS) resize only the focused pane.

### Fixed

- Keep the session state pill steady. With live session info on, the Working pill rebuilt itself on every status update, restarting its spinner and making the pane header jitter. It now shows how long the session has been in its current state, in whole minutes, and only its text changes while the state holds. The focus view's side cards follow the same rule.

## [0.5.2] - 2026-10-14

### Added

- Answer a permission prompt from the pane itself. A session that needs you shows an Allow and Deny bar above its footer, and the focus view's side panel has the same buttons.
- See every session's state at a glance: needs you, working, done, idle or exited, each with its own icon shape so it does not rely on color.
- Jump to what needs you from the top bar. It counts sessions that need you, are working or are done and not yet reviewed, and Ctrl+Shift+J goes to the next one that needs you.
- Show the number of sessions that need you on the taskbar or dock icon and in the window title.
- Turn on live session info from a pane footer. Claude panes without it show a Turn on live info button instead of an empty footer.
- Search skills and agents by name, path or project, and export everything shown at once, for all agents or one agent, into a dawsha-export folder grouped by agent.
- Follow a session into a git worktree. Open in VS Code, Explorer, Changes, Files, the branch chip and clickable file paths use the folder the agent is working in.

### Changed

- Show the 5 hour and weekly limits once in the top bar, with the reset time, instead of in every pane footer.
- Hide the tab strip on panes with a single tab, so the header is one row. The + button moves into the header.
- Cut long branch names from the start, so the end of the name stays visible.
- Put Agents, Skills and Layouts under a More menu in the top bar.
- Group sessions that need you at the top of the sidebar.
- Sort the focus view's other sessions by what needs you first, with two readable preview lines and actions on each card.
- Show projects as rows with New session and a More menu for rename, folder, default agent and remove, plus a filter.
- Walk through first-run setup in three steps that end with starting your first session.
- Show Usage summary tiles, Claude limit meters with reset times and pace, and sortable tables. Missing cost now reads "not reported".
- Show agents as cards with clear update status and the full access switch.

### Fixed

- Fix the pane footer staying empty when live session info was off, with no hint about how to turn it on.

## [0.5.1] - 2026-10-14

### Added

- Pair a phone by scanning a QR code in Remote Access settings. The code travels in the link fragment, so it never reaches the server or Cloudflare.
- Add the Dawsha Daylight light theme and the Dawsha Cards and Graphite Cards dark themes, which draw each pane as a card with the terminal inset.
- Review changes side by side or unified, with line numbers, word highlights and folded unchanged lines. Move between files with J and K, and press Space to pick a file for the commit.
- Switch Changes to This session to see only what changed after the session started. Dawsha records the starting point without touching your stash or working tree.
- Browse the project in a new Files tab: a tree of every file git does not ignore, a filter by name and a read-only view where lines changed since the last commit are tinted.

### Changed

- The Changes dialog is now a full review view with Previous, Next, Open in editor and Revert file for each file.
- Replace the Tokyo Night, Solarized Dark, Gruvbox Dark and Solarized Light themes with the new themes. Anyone using one of them moves to the closest new theme.

### Fixed

- Stop a paired phone from resizing the desktop terminal, which garbled agent output on the desktop when the phone could type.
- Clicking a desktop notification reliably brings Dawsha forward and opens that session. Notifications could be cleaned up while still on screen, so their click did nothing.

## [0.5.0] - 2026-10-13

### Added

- Add Remote Control (Beta) to public builds, with browser pairing, configurable permissions, revocable devices and a local Cloudflare Quick Tunnel.
- Resize the Projects sidebar by dragging its edge or using the keyboard; the width is saved between launches.
- Show the other sessions in a side panel when one pane is maximized, with live previews; collapse it to a strip of agent icons.
- Start sessions from a New session dialog with project cards and agent cards that show each agent's version and usage limits.

### Changed

- Label Remote Control as beta in the desktop settings and browser interface.
- Show context, 5 hour and weekly usage as charge bars that turn amber and red as they fill.
- Redesign the project rows and session rows in the sidebar, with today's usage, new session, agent menu and close buttons on each row.
- Refresh the top bar buttons: a solid New session button with its shortcut, raised tabs, a text size stepper and icon buttons for Theme and Settings.
- Mirror remote terminals from a headless terminal so the browser shows the same screen as the desktop app, and fix sending prompts from the browser.
- Refresh the Remote Access copy URL and copy code controls.
- Redesign the pane header: the title in normal case with its project and a status pill, and a status bar at the bottom with the model, usage bars, changes and branch.

### Fixed

- Make the `dawsha` command work on macOS and Linux: it now talks to the app over a Unix socket and ships in the macOS and Linux packages.

## [0.4.1] - 2026-10-12

### Fixed

- Match Linux download links and release uploads to the generated AppImage and Debian package names.

## [0.4.0] - 2026-10-12

### Added

- Run Dawsha on Linux x64 and distribute AppImage and Debian / Ubuntu packages.
- Add platform-specific Windows, macOS and Linux downloads to the English and Arabic websites.

### Changed

- Refine the platform download menu with a compact open transition and align the platform cards.

## [0.3.0] - 2026-10-12

### Added

- Run Dawsha on Apple Silicon Macs with macOS 13 Ventura or newer, with native terminals, agent discovery, process activity, and Command-key shortcuts.
- Build macOS DMG and ZIP packages and validate them on Apple Silicon GitHub Actions runners.
- Add a persistent Sessions button in the top navigation so every view has a direct route back to sessions.

### Changed

- Refresh the New session split control to fit the current compact top bar and use consistent hover, focus, and pressed states.
- Document macOS installation, data paths, and the signing requirement for in-app updates.

## [0.2.1] - 2026-10-12

### Added

- Show Download and Install actions, download progress and retry controls in Settings after checking for updates.
- Open the pane named by a clicked notification, including after the workspace finishes loading.

### Changed

- Use Claude transcript titles for active sessions in the Projects sidebar when live session metadata has no title.
- Keep pane expand and close controls visible in compact headers, add Restore pane to grid to the pane actions menu,
  and allow long pane menus to scroll so lower actions such as saving snippets stay reachable.
- Use the animated favicon mark beside the website's Switch heading and above the closing tagline in English and Arabic.

## [0.2.0] - 2026-10-11

### Added

- Search session prompts and replies when resuming, with a checkbox to include all projects.
- Keep closed sessions under their projects until they are removed from the project list.
- Track project tasks with linked sessions, notes and commit references.
- Show recent Gemini tool activity in pane details and the agents drawer.

### Changed

- Use the animated favicon in the app and website headers, with reduced-motion support.

## [0.1.0] - 2026-10-10

### Added

- Dawsha identity with its own Windows executable, installer and taskbar icon.
- Native per-pane process activity for Claude, Codex and Gemini, without an optional Claude mod.
- A Skills view for installed user, plugin and project skills and agent definitions, with open, copy-path and safe export actions.
- Per-pane context and available rate-limit information, with reset times for Claude limits.
- Arabic and English website with language switching, RTL layout and current app screenshots.
- A confirmed Paneon settings import that backs up Dawsha settings and applies the imported settings on the next launch.

### Changed

- File and image references open in the matching default app; HTML opens in the browser, while potentially executable files are revealed in Explorer.
- Sessions in the sidebar return to the grid from Usage and other views.
- Snippet saving has a live preview and confirmation; the first theme is named Dawsha without changing its colors or saved ID.
- New session, top navigation, font-size, Settings and Theme controls have a more focused visual hierarchy while retaining Dawsha's colors.

## [0.9.0] - 2026-10-09

### Added

- Git quick actions: Pull (fast-forward only), Fetch, Switch branch with create and remote branches, Stash and switch,
  Stash changes and Apply last stash, from the palette or the branch in a pane header, which now shows ahead / behind.
- Projects > Instructions edits `CLAUDE.md`, `AGENTS.md` and `GEMINI.md`, refuses to save over outside changes
  without asking, and keeps a shared block of instructions in sync across the three files.
- Context warnings: the gauge turns amber at 80% and red at 90%, with a Compact hint and a one-time notification.
- Drag files from Explorer onto a pane to type their paths into the agent.

## [0.8.0] - 2026-10-09

### Added

- Changes panel (**Ctrl+Shift+G**). Review a pane's changed files with their diffs, **Commit** only the files you check
  or **Commit and push** in one step, and discard files after a confirmation that names them.
- Find in the terminal (**Ctrl+Shift+F**) with match case, whole word and regex, a match count and next / previous.
- Ctrl+click a `file:line` path in a terminal to open it in VS Code at that line.
- **Ctrl+Up** / **Ctrl+Down** jump between the prompts you sent.
- **Ctrl+Alt+C** copies the last reply and **Ctrl+Alt+P** copies the prompt you are typing, without sending it.
- Save a terminal selection as a snippet, and clear a pane's scrollback without restarting the agent.
- Highlight rules tint lines with errors, warnings or passing tests; edit them in Settings > Highlights.
- An **Open in VS Code** button in every pane header, and **Open in Visual Studio** in the pane menu when the folder has a
  `.sln` solution. The pane menu shows an icon for each action and its keyboard shortcut.

### Fixed

- The Settings view and a few other parts of 0.7.0 showed without their styling.

## [0.7.0] - 2026-10-09

### Added

- Resizable panes. Drag the border between columns or rows, or focus it and use the arrow keys; double-click resets.
  Sizes are kept per arrangement, across restarts and in saved layouts.
- Pin a pane from its menu or the palette. It stays beside whichever pane you maximize.
- Drag a pane by its header to reorder the grid, and drag tabs along the tab strip. Esc cancels.
- **Ctrl+Shift+J** goes to the next pane that needs you.
- Session time, tokens and Claude Code cost in each pane's strip, and today's total per project in the sidebar.
- **Export transcript...** saves a session as Markdown or HTML with its prompts, replies, tool calls and changed files.
- A Settings view (**Ctrl+,**) with general options, notifications and live session info, full access per agent,
  updates, the full changelog and where your data lives. The What's new dialog links to the full changelog.

### Changed

- Notifications, live session info, updates and Getting started moved from the Theme menu to Settings.

### Fixed

- Ctrl+V with a screenshot on the clipboard pasted nothing. The image is now saved and its path pasted, so the agent
  attaches it.
- Removing a compare worktree right after closing its pane could fail with "Permission denied" on Windows. Dawsha now
  waits for the folder to be released.

## [0.6.0] - 2026-10-09

### Added

- Move panes. A **Move pane** button in each pane header lists every position, and Ctrl+Shift+Alt+Left / Right (Home /
  End for first / last) moves the focused pane. The order is saved with the workspace.
- Full access per agent. **Start with full access** in the Agents view starts new sessions without approval prompts
  (`--dangerously-skip-permissions`, `--dangerously-bypass-approvals-and-sandbox`, `--yolo`). It is on for Claude Code
  and Codex CLI and off for Gemini CLI by default.
- Pane keyboard shortcuts: **Ctrl+Tab** and **Ctrl+Shift+Tab** cycle the panes, **Ctrl+1** to **Ctrl+9** jump to one.

### Changed

- Claude, Codex and Gemini sessions show their own logos instead of letter badges.

### Fixed

- The pane menu opened at the right edge of the grid for left and bottom panes. It now opens next to its button and
  flips up or left when there is no room.
- Esc closes a pane menu even when focus has moved off the menu.
- Quitting no longer hangs: shutdown steps are time-limited and the app ends its own process after cleanup, with a
  watchdog backstop.
- Clicking the update pill right as the app refreshed could be ignored, leaving the update popover closed. The pill now
  keeps its parts in place between refreshes, so the click always lands.

## [0.5.0-legacy] - 2026-10-09

### Added

- A command palette. **Ctrl+K** (or Ctrl+Shift+P) lists your open sessions, actions, projects, snippets and saved
  layouts in one fuzzy search. Up and Down move, Tab jumps to the next group, Enter runs, Esc closes, and the commands you
  ran last come first. Menus and shortcuts read the same command list. The key can be changed with `paletteShortcut` in
  `settings.json`.
- Saved layouts. The **Layouts** button in the top bar saves the current panes (project, agents, tabs, session ids, text
  size and order) under a name, and lists, opens, renames and deletes them. Opening asks whether to replace the current
  panes or add alongside them. Tabs with a session id resume it, the rest start fresh. From a terminal:
  `dawsha open <layout>` and `dawsha layouts`.
- Prompt snippets. A **Snippets** tab in Projects holds short prompts, global or for one project, with the variables
  `{{selection}}`, `{{branch}}`, `{{project}}` and `{{folder}}` and an optional **Alt+1** to **Alt+9** shortcut. Inserting
  types the text into the focused terminal without pressing Enter, as a bracketed paste when the agent supports it so
  that no line runs on its own. Snippets are also in the palette.
- Ask two agents. **Ask two agents...** (Ctrl+Shift+A, the split-button menu or the palette) sends one prompt to two agents
  and shows them side by side in a linked pair under a shared Compare header. Each can run in its own git worktree on a
  new branch. **Keep A**, **Keep B**, **Keep both** and **Diff A vs B** finish the comparison; closing a side and removing
  its worktree and branch each ask first, and a worktree with uncommitted files or commits is kept unless you confirm.
- Continue in another agent. A pane's menu and the palette offer **Continue in Codex / Gemini / Claude**. Dawsha writes a
  summary (goal, files touched from git, plan and last check from the ops feed, last error and recent terminal output) that
  you can edit, then starts the other agent in the same folder with it as the first message. The new pane carries a
  **from <agent>** chip.
- A **Usage** view with today, 7 day and 30 day ranges. It reads Claude Code, Codex CLI and Gemini CLI history from their
  own folders and shows tokens per day (or hour) by agent, tokens and Claude Code cost by project and by agent, and a
  history of the 5 hour and weekly limits. Cost appears only where an agent reports one; nothing is estimated.

## [0.4.0-legacy] - 2026-10-08

### Added

- In-app updates. The installed build checks GitHub Releases 10 seconds after start and every 6 hours, and shows an
  "Update" pill in the top bar. **Update now** downloads in the background while your sessions keep running, then
  **Restart now** (or quitting) installs it and your open sessions reopen. **Later** hides the pill until a newer version
  appears. The portable build only points you to the release page.
- An Updates section in the Theme popover: automatic checks on or off, a status line, **Check now** and **What's new**.
- A What's new dialog after an update, listing every release since the version you had before.

### Fixed

- Taskbar and notifications now show Dawsha's own icon and name.
- Upgrading by hand from 0.3.0 now shows this What's new dialog too.

## [0.3.0-legacy] - 2026-10-08

### Added

- Resume picker: a New | Resume switch in the quick-pick. Resume lists earlier sessions of Claude Code, Codex CLI and Gemini CLI
  across all projects, newest first and grouped by age, with search, an agent filter, a project filter and a preview of the
  first prompt and the last assistant message. Enter resumes in a new pane, Shift+Enter in the focused pane, Ctrl+R toggles
  New / Resume and Ctrl+Shift+R opens it directly. Sessions that are already open show "open in pane N" and are focused
  instead of started twice.
- Resume entry points in the split-button menu and in every project's menu, plus an empty state per project.
- A muted "resumed" chip in the pane header for the first minute of a session resumed from the picker.
- The `dawsha` command: `open`, `.`, `start`, `resume`, `ls`, `sessions`, `add`, `update-agents`, `--help` and `--version`.
  The installer adds it to the user PATH and removes it on uninstall.
- First-run setup with two steps (add a project, check your agents), a `dawsha .` tip, and a Getting started item in the
  Theme popover to reopen it.
- Second launches of the app forward their arguments to the running instance.

### Changed

- The project menu entry "Resume session..." now opens the resume picker filtered to that project.

## [0.2.0-legacy] - 2026-10-08

### Added

- Dawsha, formerly Claude Grid: a grid of real terminals for Claude Code, Codex CLI and Gemini CLI.
- Codex CLI and Gemini CLI sessions with titles, models, context and busy/idle state next to Claude Code.
- The Agents view with installed and latest versions and one-click install and update in a visible shell tab.
- Needs-you alerts: an amber border, taskbar flash and Windows notification when a session finishes or waits on a prompt.
- Optional status-line bridge and ops feed for plan progress, sub-agents, limits and changed files.
- Eight themes with contrast checks and an optional background image.

### Changed

- Renamed from Claude Grid to Dawsha; settings are migrated from the old user-data folder on first start.
