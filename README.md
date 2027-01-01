<p align="center">
  <img src="site/assets/logo.svg" width="96" height="96" alt="Dawsha logo: a bar and a terminal prompt that form a D, with a glowing cursor">
</p>

<h1 align="center">Dawsha</h1>

<p align="center"><strong>One window for all your AI coding agents.</strong></p>

<p align="center"><a href="https://dawsha.pages.dev/">Website</a> · <a href="https://github.com/mfathy234/dawsha/releases/latest">Download</a> · <a href="native/CHANGELOG.md">What's new</a></p>

<p align="center">
  A native Windows and macOS app that runs Claude Code, Codex and Antigravity side by side in large, readable
  terminals, one session per task, and tells you which one needs you.
</p>

<p align="center">
  <img src="site/assets/grid.png" alt="Four agent sessions side by side, one of them asking to run a build">
</p>

Dawsha runs the agent CLIs you installed, with your own sign-ins. Version 2.0 is rewritten in Rust. Measured against 1.16.6 on the same PC, with nine agents printing at once and counting only Dawsha's own processes:

| | 1.16.6 | 2.0.0 |
|---|---|---|
| Memory | 1,040 MiB | 322 MiB |
| Processor, of one core | 77.7% | 19.2% |
| Download | 145.8 MiB | 27.0 MiB |
| On disk | about 530 MiB | 105.4 MiB |

## Install

**[Windows](#windows)** · **[macOS](#macos)**

Install and sign in to each agent CLI you want to use. The first-run setup shows which ones it found.

### Windows

Windows 10 or 11, 64-bit. From the [latest release](https://github.com/mfathy234/dawsha/releases/latest), take one of:

- **The installer (.exe).** Dawsha then tells you about new versions and installs them when you say so.
- **The portable zip.** Unzip it anywhere you can write. Its data stays in the `data` folder beside it, and a new version is a new zip.

The installer is not code-signed, so Windows may warn before it runs. Every release lists checksums.

### macOS

macOS 12 or later. From the [latest release](https://github.com/mfathy234/dawsha/releases/latest), take the zip for your Mac. Apple menu, **About This Mac** shows which one you have.

| Your Mac | Download |
|---|---|
| Apple silicon (M1 or later) | `Dawsha-<version>-mac-arm64.zip` |
| Intel | `Dawsha-<version>-mac-x64.zip` |

Dawsha is not notarised by Apple, so macOS blocks it the first time. You allow it once:

<p align="center">
  <img src="site/assets/mac-install.gif" width="900" alt="Animation of the five steps: drag Dawsha to Applications, open it and click Done on the warning, click Open Anyway in Privacy and Security, confirm with your password, and Dawsha opens">
</p>

1. **Move it.** Double-click the zip, then drag **Dawsha** to **Applications**. Do this before you open it, or it cannot update itself.
2. **Open it, then click Done.** macOS says *"Dawsha" Not Opened*. The blue button is **Move to Trash**, so don't press Return.
3. **Click Open Anyway.** Go to **System Settings, Privacy & Security** and scroll down to **Security**. The button stays for about an hour; if it is gone, open Dawsha again.
4. **Confirm.** Click **Open Anyway** once more and enter your password or use Touch ID.

From then on Dawsha opens like any other app and tells you about new versions. Running sessions end during an update, as on Windows.

> [!IMPORTANT]
> This skips Apple's malware check for this one app. Do it only for a zip from [this repository's releases](https://github.com/mfathy234/dawsha/releases), and leave Gatekeeper on for everything else.

<details>
<summary><strong>Check the download first</strong> (recommended)</summary>

<br>

Download the `.sha256` file next to the zip too, then run this in Terminal:

```
cd ~/Downloads
shasum -a 256 -c Dawsha-*-mac-*.zip.sha256
```

It must say `OK`. If it says `FAILED`, delete the zip and download it again. If Safari unzipped the download and moved the zip to the Trash, put the zip back first.

</details>

<details>
<summary><strong>No Open Anyway button, or you prefer Terminal</strong></summary>

<br>

After checking the download and moving Dawsha to Applications, this removes the download mark from Dawsha only:

```
xattr -dr com.apple.quarantine /Applications/Dawsha.app
open /Applications/Dawsha.app
```

On macOS 12 the button is in **System Preferences, Security & Privacy, General**. On a Mac managed by a company, the button may be turned off; ask your IT team.

</details>

### Coming from Dawsha 1

Dawsha 1 updates to 2 like to any other version:

1. The first window lists your projects, layouts, prompts, preferences, missions and history. Tick what to bring over. Dawsha 1's files are only read, passwords are not copied, and you can undo.
2. Dawsha 1 is then removed with its own uninstaller, and its desktop and taskbar shortcuts open the new app. If it is still open you are asked first. Its data folder is kept, so you can bring things over later from **Settings, Import**.

## What it does

### Sessions

- Claude Code, Codex, Antigravity and plain shells in real terminals, in a grid, on a board or with a side panel. Read any session as a chat instead.
- One chat, any model: change between Claude, Codex, Antigravity and models on this PC in the message box, and the chat comes with you.
- A session that needs you is marked in amber and sends an alert. Allow or open it from the alert.
- Resume, search across prompts and replies, hand a session to another agent, or ask two agents the same thing in two worktrees.
- To-dos, changed files, checks, commands and HTTP calls of each session in its side panel. Review, commit and push from there.
- Joined, right-to-left Arabic in every session.

![Home with the day timeline, the Needs you card and the companion Pip](site/assets/home.png)

### Files

- Go to any file with <kbd>Ctrl</kbd>+<kbd>P</kbd>, even with a typo or only the capitals of its name.
- Edit, search, review changes before you commit, switch branches and worktrees.
- Run and debug: launch profiles, package scripts, Cargo programs and `launch.json` entries are found for you.

![A changed TypeScript file with the old and new lines marked](site/assets/files-review.png)

### Missions

Turn a plan into tasks with owned files and acceptance tests, approve it, then follow the agents that work through it. Abort one at any time. See [docs/missions.md](docs/missions.md).

![The Missions page with a loyalty card mission split into tasks](site/assets/missions.png)

### Connected tools

- **HTTP:** collections and environments kept with the project, a runner and local mock servers.
- **Databases:** browse tables, run queries and change a cell in place. Changes are held until you save.
- **MCP:** Dawsha's own servers (Missions, HTTP, Plan and Checks) and the ones your agents bring, on one page.
- **Board and Work:** pull requests and stories from GitHub and Azure DevOps, and what you got done.
- **Services and schedules**, **Skills**, **Usage** and small developer **Tools**.

### Away from your desk

Turn on Remote Access to see sessions on your phone and answer the permission prompts you allow. It is a beta feature, off by default, and phones are read only until you say otherwise. See [docs/remote-control.md](docs/remote-control.md).

## Shortcuts

| Keys | |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>N</kbd> | New session |
| <kbd>Ctrl</kbd>+<kbd>K</kbd> | Command palette: sessions, projects, layouts |
| <kbd>Ctrl</kbd>+<kbd>Tab</kbd> | Next session |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd> | Find and resume a session |
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | Go to file, in Files |

The full list, and changing them, is in **Settings, Keyboard shortcuts**.

## The command line

Turn on `dawsha-native` in **Settings, General**, then open a new terminal:

```
dawsha-native .                                  add this folder and start its agent
dawsha-native start billing-api --agent codex    start an agent on a project
dawsha-native resume --last                      pick up the newest session for this folder
dawsha-native open <layout>                      open a saved layout
dawsha-native --help                             everything else
```

## Privacy and safety

- No account and no telemetry. Your settings and history stay on your computer, in `%LOCALAPPDATA%\DawshaNative`.
- Dawsha goes online for what you use: updates, agent versions and usage limits, your pull requests, requests you send, and Remote Access through Cloudflare. The agents talk to their own services as they always do.
- Passwords and tokens are kept with Windows' own protection for your account.
- Full access is off for every agent until you turn it on, and turning it on asks first.
- Deleting anything names it and asks first.

## Build from source

Windows with the stable Rust toolchain (MSVC):

```
cd native
cargo build --release -p dawsha-desktop -p dawsha-supervisor -p dawsha-cli
```

Three programs come out: the window, the supervisor that keeps terminals alive when the window closes, and the command line. More in [native/README.md](native/README.md).

Dawsha 1 is described in [its own README](https://github.com/mfathy234/dawsha/blob/v1.16.6/README.md) and [CHANGELOG.md](CHANGELOG.md).

## Contributing

Issues and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE) © 2026 Mohamed Fathy
