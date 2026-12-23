# Changelog

Changes to Dawsha from 2.0.0 on. Dawsha 1 has its own notes in the changelog at the root of the repository.

## [2.0.0] - 2026-12-23

### Added

- **Rewritten in Rust:** the whole app is native now, and lighter. With nine agents printing at once it needs about a third of the memory Dawsha 1.16.6 needed, and far less processor time.
- **Bring everything over from Dawsha 1:** the start guide and Settings, Import list your projects, layouts, prompts, preferences, missions and history, and copy what you tick. Dawsha 1's files are only read, passwords are not copied, and you can undo.
- **A second companion:** Mishmish, an apricot cat with coats of its own. Pick Pip or Mishmish in Settings.
- **MCP page:** Dawsha's own servers and your agents' servers in one place. Two are new: **Plan** lets an agent read and update its session's to-dos, and **Checks** lets it run the checks you picked for the project.
- **Session names:** a session is named after your first request, in its tab, the sidebar, Home and the Board. A name you type yourself always wins.
- **Update channels:** Settings, Updates picks **Stable** or **Preview**. Changing back to Stable never downgrades by itself; **Go back** does, after asking.
- **Portable zip:** unzip it anywhere you can write; its data stays in the `data` folder beside it. A new version is a new zip.

### Changed

- **Beside Dawsha 1:** Dawsha 2 installs next to it, with its own data folder (`%LOCALAPPDATA%\DawshaNative`) and a Start menu entry named **Dawsha 2** while Dawsha 1 is there. After an update from Dawsha 1 the first window lists what can be brought over. Once you have brought it over, **Remove Dawsha 1** (also in Settings, Import) runs its uninstaller after asking, keeps its data folder, and this app is then called **Dawsha**.
- **Permissions:** full access is off for every agent until you turn it on, and turning it on asks first.
- **Command line:** the command is `dawsha-native`, off until you turn it on in Settings, General. The `dawsha` command of Dawsha 1 is not changed.
- **Installing an update** ends running sessions; you are asked first, with how many.
