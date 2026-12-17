# Relay chat and Antigravity (agy) support: design

Date: 2026-12-17. Release: 1.16.4. Mockup: `docs/mockups/unified-chat.html`.

## Goal

A new session type, **Relay chat**: one chat thread, one active agent at a time (Claude Code, Codex or Antigravity), and the user can switch the active agent **at any time** (for a different idea, or because a quota ran out) with the memory kept intact. Each agent's real terminal stays reachable.

agy (Antigravity CLI) becomes a full third agent everywhere, including a plain "Antigravity session".

## agy facts (this machine, agy 1.5.32)

- Binary: `%LOCALAPPDATA%\agy\bin\agy.exe` (not on PATH). Also check PATH and a `DAWSHA_AGY_COMMAND` override.
- Flags: `-r/--conversation <id>` resume, `-c/--continue`, `--dangerously-skip-permissions` (full access), `--model`, `--effort none|low|medium|high|xhigh|max`, `-i/--prompt-interactive "<prompt>"` (start interactive with a first prompt), `--mode accept-edits|auto|plan`.
- Subcommands: `agy models`, `agy usage` (quota), `agy conversations list`, `agy login`.
- Data: `~/.gemini/antigravity-cli/`. `history.jsonl` lines `{display, timestamp, workspace, conversationId}`. Per conversation transcript: `brain/<conversationId>/.system_generated/logs/transcript.jsonl`, one step per line: `{step_index, source, type, status, created_at, content?, model?, thinking?, tool_calls?: [{name, args}]}` with `type` USER_INPUT (content wraps the prompt in `<USER_REQUEST>…</USER_REQUEST>`), PLANNER_RESPONSE (assistant text in `content`, tools in `tool_calls`), GENERIC / SYSTEM_MESSAGE (tool output, system). Read these files read-only; the CLI appends to them live. `conversations/<id>.db` is SQLite; do not open it.
- Quota errors appear as `RESOURCE_EXHAUSTED (code 429) … Resets in 167h11m39s`.
- Mark: letter tile **A**, colour blue (`--ag-agy-bg` dark `#7aa2ff` / light `#3b6fe0`).

## Relay chat

### Starting
- New session split-button menu: add `Antigravity session` after Codex, and `Relay chat…` (icon: two arrows in a loop, shortcut `Ctrl+Shift+M`) under the divider, before `Ask two agents…`. Also a command palette entry.
- Start dialog (like Compare's): project, optional new worktree, first agent as cards (installed/signed-in agents; others greyed with the reason), first message, one "Full access for every agent that joins" checkbox.

### Model
- A relay is a record `{ id, title, folder, worktree?, activeAgent, legs: [{ agent, sessionId, fromTurn, toTurn? }], fullAccess, createdAt }` stored in app settings/store (not localStorage).
- Each agent that has joined owns one real CLI session (a hidden or tabbed pane) in the same folder. Only the active agent's pane receives input.
- The chat view shows one merged thread: turns from each leg's transcript in order, each reply with its agent mark, and a divider at every switch.

### Switching
- Header chip with caret (relay icon + active agent mark + name). Menu lists every installed agent with state: active / "joins: reads ~N tokens" / "back: catch-up of N turns" / limit reached with reset time. Plus "Preview what it gets…".
- **First join:** start the agent's CLI with the full conversation as its first prompt (user messages, every answer, files changed, commands run). Over the budget, drop the oldest tool output first, never user messages; say so on the divider.
- **Returning agent:** resume its own session (`claude -r`, `codex resume`, `agy -r`) and send a catch-up of the turns it missed plus the list of files changed since, telling it to re-read them.
- **One live agent rule:** if the active agent is mid-turn, the switch offers "Stop <agent> and switch", "Switch when <agent> finishes", or Cancel. Never two agents working in the folder.
- Divider text: "Switched to Codex · got the whole chat: 6 turns, ~18k tokens, nothing trimmed · see what it got".
- Composer placeholder "Reply to <agent>…", composer top edge in the active agent's colour.

### Limit card
- The existing limit card (`src/renderer/chat/chatLimitCard.ts`) in a relay offers "Switch to <agent>" for every installed agent with quota left (others greyed with reset time), plus the existing wait/remind actions. In a normal session it offers every other agent too (today only one).
- No automatic switching in v1.

### Terminal
- The existing Terminal/Chat switch. In Terminal, a tab per joined agent. The active one is live; inactive ones are read-only with a "Make active" button (typing there would split the memory).

### Resume and identity
- Pane tab and sidebar row show the relay icon plus small marks for agents that joined.
- "Resume a session…" shows one entry per relay, not a fragment per CLI.

### Left out of v1
- Per-message model picking, a "summary only" handoff, automatic switching on quota.

## Testing
- Unit: relay store and migrations, handoff/catch-up text building and trimming, agy transcript parsing, agy binary detection, limit card choices.
- E2E with fake agents (tests/support): start a relay, switch mid-chat, divider and marks, switch back with catch-up, mid-turn switch prompt, terminal tabs read-only.
