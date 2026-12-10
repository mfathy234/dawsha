export const SKILL_NAME = 'dawsha'

export const DAWSHA_SKILL = `---
name: dawsha
description: Drive other agent panes in Dawsha (list, start, prompt, wait, read) and draw diagrams in its Chat panel. Use only if the environment variable DAWSHA_ENV=1; otherwise do not use this skill.
---

# Dawsha agent control

Only use this skill if the environment variable DAWSHA_ENV=1. Check with: echo $DAWSHA_ENV (Windows: echo %DAWSHA_ENV%). If it is not 1, you are not running in a Dawsha pane: stop and ignore the rest.

Dawsha is the app that shows you and other agents side by side, in panes. The \`dawsha agent\` command lets you work with the other panes. Run it as \`dawsha agent <command>\`; if \`dawsha\` is not on your PATH, use the file in $DAWSHA_CLI. Every command prints JSON: \`{"ok":true,"result":...}\` or \`{"ok":false,"error":{"code":"...","message":"..."}}\`. Read the error code, do not guess.

## Commands

- \`dawsha agent list\`: every session with its id, name, agent, state (working, needs, done, idle, exited), folder and who opened it. Your own session is marked.
- \`dawsha agent start <claude|codex|gemini> --no-focus [--cwd DIR] [--name NAME] [--prompt TEXT]\`: opens a pane beside yours, waits until the agent is ready (30 s) and returns its id. Always pass --no-focus so the person's screen does not jump.
- \`dawsha agent prompt <id> "text" --wait\`: sends text to another session and, with --wait, returns when it is idle, done or blocked. The text goes in one pair of quotes (up to 16 KB).
- \`dawsha agent wait <id> --until idle|blocked|done [--timeout ms]\`: waits for a state. Idle and done both mean the agent finished its turn.
- \`dawsha agent read <id> [--lines N]\`: the recent screen text of a session (40 lines by default).
- \`dawsha agent close <id>\`: closes a pane you opened yourself.

## Rules

1. Never close a pane you did not open. The command refuses it, and you should not try.
2. You cannot answer another agent's permission prompts, and you must not try to type "yes" or press a key for it. If a session is blocked (state needs, or the error agent_blocked), tell the person that session waits for them.
3. After a timeout (\`timeout\` or \`agent_prompt_stalled\`), read the session with \`dawsha agent read <id>\` before you send anything again. It may be working, or waiting on a question.
4. Dawsha may ask the person to approve what you do: opening a pane, or typing into another agent. The command waits for the answer (up to 2 minutes). If the person denies it (\`approval_denied\`) or does not answer (\`approval_timeout\`), do not retry the same action; carry on without it or explain what you needed.
5. If you get \`agent_control_off\`, agent control is turned off in Dawsha settings. Do not look for a way around it.
6. Keep prompts short and complete: the other agent does not see your conversation. Name the folder, the task and what to report back.

## HTTP workspace

Use \`dawsha http list\` for saved request paths and \`dawsha http envs\` for environment names (values are never exposed). Run a saved call with \`dawsha http run "Collection/Folder/Request" --env Development --var id=42\`, or send a one-off call with \`dawsha http send "GET https://example.test"\`. \`dawsha http last [n]\` reads your recent masked responses. Bodies are capped at 20 KB.

Use \`dawsha http runner "Collection/Folder" --iterations 3 --data ./rows.csv\` for a collection run, and \`dawsha http mock list|start|stop [id]\` for local mocks. The same commands are available as the dawsha-http MCP tools. If those tools are not listed in your session (a restored session, or a tool that failed to connect), run the commands in your shell instead: \`dawsha http send "curl https://example.test/x"\` (or \`GET URL\` with \`--header "Name: value"\` and \`--data body\`). Each prints one JSON line, \`{ok:true,result}\` or \`{ok:false,error:{code,message}}\`; read it and carry on, and keep the whole request in one quoted argument. They need DAWSHA_PANE_ID, DAWSHA_PANE_TOKEN and DAWSHA_PIPE, which Dawsha sets in this terminal, so run them here and not from another process. A request to a host no saved request uses, or one that uses a secret or a file, waits for the person even when it is a GET. These require your live Dawsha pane identity. You cannot reveal secrets or change settings or the active environment. Writes may wait up to two minutes for the person; a denial or timeout means stop, without retrying the same request. HTTP agent access can be turned off in Settings > HTTP.

## Diagrams

When the person asks for a diagram ("draw me a diagram", a flow, a sequence, an architecture), reply with a fenced code block tagged exactly \`mermaid\`. Dawsha draws it in the Chat panel. Prefer Mermaid; use a block tagged \`plantuml\` only for UML that Mermaid cannot express. Keep the tag exact, put one diagram in each block and close the fence. Do not write the diagram to a file unless the person asks for one.

## A typical agent round

\`\`\`
dawsha agent list
dawsha agent start codex --no-focus --name "Tests" --cwd ./api
dawsha agent prompt <id> "Run the API tests and report only the failures." --wait
dawsha agent read <id> --lines 60
\`\`\`
`
