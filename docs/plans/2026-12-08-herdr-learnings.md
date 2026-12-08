# What Dawsha can learn from herdr

herdr (github.com/herdrdev/herdr, about 54k stars) is a Rust terminal runtime for coding agents. herdr-app is a desktop window on top of its headless core. Researched 2026-12-08.

## Where herdr is ahead

- **Status detection is rule-based.** Per-agent TOML manifests (`distribution/agent-detection/claude.toml`, `codex.toml` and `gemini.toml`) match regexes against a screen region (the OSC title, the bottom 12 lines, after the last horizontal rule, or the prompt box). Each rule has a priority and a `not` guard.
  - Manifests update from herdr.dev without a release. A local override file always wins.
  - `herdr agent explain` shows which rule matched.
- **The title spinner means "working".** Claude and Codex draw a braille or half-circle spinner in the OSC window title while busy.
- **Blocked is strict.** Unknown screens fall back to idle. `agent prompt` refuses to type into an agent that is sitting at an approval dialog (`agent_blocked`). It also checks that the agent started working within 5 s of a prompt (`agent_prompt_stalled`).
- **Agents drive the app.**
  - Commands: `agent start / prompt --wait / wait --until blocked / read`, and `pane split / run / send-keys`.
  - Each pane gets the env vars `HERDR_ENV`, `HERDR_PANE_ID` and `HERDR_SOCKET_PATH`.
  - A skill teaches agents the CLI and only applies when `HERDR_ENV=1`.
- **Terminals survive.** A background server owns the PTYs, so closing the window does not kill them.
  - After a restart, the layout returns and agents resume (`claude --resume`, `codex resume`).
  - It keeps 48 layout snapshots. A missing cwd stays as an error pane.
- **Peek.** Clicking an agent with no pane opens it in a temporary overlay. Ctrl-click on `t7` or `vps/t7` in output peeks at that terminal.
- **Plugins and SSH machines.** Plugins use a `herdr-plugin.toml` with actions, events, panes and link handlers, and "the CLI is the API". SSH machines appear in one window with a combined agent list.

## What Dawsha already has

Diff review with line comments sent to the agent, worktrees, phone approvals through a tunnel, rich notifications, resume by `--session-id`, the Board, Crew/Maya, and the chat-log readers. herdr's popular plugins (herdr-reviewr, herdr-sidebar, herdr-remote) mostly add these.

## Shortlist, by value for effort

1. Use the OSC title spinner as the "working" signal (`term.onTitleChange`). Low effort.
2. Port herdr's Claude and Codex blocked patterns: MCP elicitation, "Run a dynamic workflow?", Codex trust and update dialogs, and column-anchored footers. Low effort.
3. Never type into a pane at an approval dialog, and check the agent started working after a prompt. Applies to Crew, Compare and remote. Low effort.
4. Data-driven detection rules with an "explain why this pane shows Blocked" view and a user override. Medium effort.
5. Let agents use the `dawsha agent …` CLI over the existing named pipe, with `DAWSHA_PANE_ID` and a skill. Medium effort.
6. Peek overlay for agents and terminals. Medium effort. Mockup first.
7. Timed layout snapshots, and keep a pane whose folder is gone as an error. Low effort.

Not now:
- A background PTY host. It goes against "nothing stays in the background"; it could ship later as an opt-in tray mode.
- SSH machines and plugins.
- A SessionStart hook. Dawsha already knows session ids.
