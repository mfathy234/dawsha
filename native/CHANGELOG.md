# Changelog

Changes to Dawsha from 2.0.0 on. Dawsha 1 has its own notes in the changelog at the root of the repository.

## [2.0.2] - 2026-12-25

### Fixed

- **To-do lists** show again in **In this chat**, with their progress on the session's tab and in the Mini window.
- **In this chat:** pull requests, artifacts and the other lists show only what the session really made or used. Long sessions fill in step by step instead of after a long wait.
- **Panes** come back in the same places, with the same sizes, tabs and names, after you close and open Dawsha.
- **A session you never wrote in** starts fresh after a restart instead of ending with an error.
- **Scrolling** no longer ends on an almost empty screen under an agent's text.
- **Resizing a pane** no longer loses lines or shows them twice, also while an agent is writing.
- **Arrow keys and Esc** go to the terminal again after you drag the line between two panes.
- **Mini window and companion:** both move smoothly, also while agents work.
- **Session state:** a session that is still working no longer jumps to Idle or Done, for example while hooks run or while you scroll back.
- **The companion's recap** names each session once, with its replies, and what was merged and finished. Press a session to open it.

### Added

- **Carry on after a limit:** a session stopped by its usage limit continues by itself when the limit resets. The session says when, with **Cancel** beside it. It is on; you can turn it off in Settings, General.
- **The PC stays awake** while agents work and it is plugged in, and may sleep when they are done. It is on; you can turn it off in Settings, General.
- **Project icons:** projects have clear, solid tiles, and more of them find their own icon. Choose letters, a symbol or a picture, and a colour, with **Icon** in the project's menu.
- **Resume in the project menu:** its last closed sessions are listed under their own label.
- **Livelier companions:** they dangle when you drag them, land with a bounce, celebrate when work is done, worry when something fails, and juggle their toy.

### Changed

- **One calm frame:** the open tab, its header and the terminal are one surface, and the top bar is quieter: small layout buttons on the right, one ring for each agent's limits, and green only for where you are.

## [2.0.1] - 2026-12-24

### Fixed

- **Slow with a long session:** typing, menus and the whole window stay quick when a session's log is very large. Big logs are not read again from the start, not even after a restart, and a long chat only draws what is on the screen.
- **Mouse in the terminal:** clicks, drags and the wheel reach a program that reads them, such as Claude Code in full screen. Hold Shift to select text as before.
- **File links:** Ctrl+click also opens files outside the project, such as `~\Pictures\shot.png`. A file that could run something is only shown in Explorer.
- **Symbols in the terminal** stay inside their cells, so the words beside an agent's moving star no longer jump.
- **Numpad:** digits are typed with Num Lock on, in the terminal too.
- **Board and Work:** they open at once with what they showed last, and each source fills in by itself, so a slow one no longer holds up the rest.
- **Codex in light themes:** its messages are no longer dark blocks.
- **Home** lists a session once.
- **Limits** opens beside the button you pressed, and a folded **Mini window** is only as high as its header.

### Added

- **Seven companions:** Nilo, Pim, Fen, Dot and pixel Claude, Codex and Antigravity join Pip and Mishmish, each with three colours, their own moods, toys and words. Choose one in the companion's **Customize** window.

### Changed

- **Dawsha 1 is replaced:** the installed app removes Dawsha 1 with its own uninstaller, and the shortcuts you had on the desktop and the taskbar open this app. If Dawsha 1 is open you are asked first. Its data folder is kept, and nothing of it still starts with Windows.
- **Notifications** have a finished design: what needs you is on top, the rest is grouped by day, and repeats are one line.
- **Resume:** the project list is a normal drop-down with **All projects** in it.

## [2.0.0] - 2026-12-24

### Added

- **One chat, any model:** pick the model in the message box, across Claude, Codex, Antigravity and models on this PC. Your next message goes to it with the chat so far, and the chat stays one entry. Type **@** and a model's name to ask it once. **New chat** (Ctrl+Shift+M) replaces Relay chat.
- **Rewritten in Rust:** the whole app is native now, and lighter. With nine agents printing at once it needs about a third of the memory Dawsha 1.16.6 needed, and far less processor time.
- **Bring everything over from Dawsha 1:** the start guide and Settings, Import list your projects, layouts, prompts, preferences, missions and history, and copy what you tick. Dawsha 1's files are only read, passwords are not copied, and you can undo.
- **A second companion:** Mishmish, an apricot cat with coats of its own. Pick Pip or Mishmish in Settings.
- **MCP page:** Dawsha's own servers and your agents' servers in one place. Two are new: **Plan** lets an agent read and update its session's to-dos, and **Checks** lets it run the checks you picked for the project.
- **Session names:** a session is named after your first request, in its tab, the sidebar, Home and the Board. A name you type yourself always wins.
- **Worktrees in Files:** the branch menu lists the project's worktrees first, with a dot on the ones that have changes. Pick one to browse, edit and run it.
- **Run configurations:** launch profiles, package scripts, Cargo programs and `launch.json` entries are found for you, also in large repositories. A `launch.json` entry runs only after you trust the project.
- **Abort mission** stops a mission for good, after asking. Its branches and finished work stay.
- **Update channels:** Settings, Updates picks **Stable** or **Preview**. Changing back to Stable never downgrades by itself; **Go back** does, after asking.
- **Portable zip:** unzip it anywhere you can write; its data stays in the `data` folder beside it. A new version is a new zip.

### Changed

- **Smoother:** typing, scrolling, moving the pointer and opening Settings or a large folder no longer wait for other work, and menus, messages and panels move gently. **Reduce motion** in Settings, Appearance turns that off.
- **Go to file** finds a file by part of its name, its capitals or with a typo, and puts the best match first.
- **Changes** in a session's side panel lists every changed file in the folder. Click one to see what changed.
- **Mini window:** drag it anywhere and resize it. It opens where you left it.
- **Terminals** tell agents they can show full colour, and a waiting session has an amber edge.
- **Beside Dawsha 1:** Dawsha 2 installs next to it, with its own data folder (`%LOCALAPPDATA%\DawshaNative`) and a Start menu entry named **Dawsha 2** while Dawsha 1 is there. After an update from Dawsha 1 the first window lists what can be brought over. Once you have brought it over, **Remove Dawsha 1** (also in Settings, Import) runs its uninstaller after asking, keeps its data folder, and this app is then called **Dawsha**.
- **Permissions:** full access is off for every agent until you turn it on, and turning it on asks first.
- **Command line:** the command is `dawsha-native`, off until you turn it on in Settings, General. The `dawsha` command of Dawsha 1 is not changed.
- **Agents** start by their own program, never by a file of the same name in a project, and a pane ends when its agent quits.
- **Git** is not run in a folder whose Git data points at another computer.
- **Installing an update** ends running sessions; you are asked first, with how many.
