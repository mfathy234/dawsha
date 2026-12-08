/**
 * Variables a parent agent session sets for its own children. When Dawsha itself was started from inside an agent
 * session (the `dawsha` command run in a Claude terminal, a dev build launched by an agent), they would leak into
 * every session Dawsha opens: Claude Code then treats the new session as a sub-session and stops saving its
 * transcript, so the In this chat tab, the timeline and resume have nothing to read.
 */
export const INHERITED_SESSION_VARS: readonly string[] = [
  'CLAUDECODE',
  'CLAUDE_PID',
  'CLAUDE_CODE_CHILD_SESSION',
  'CLAUDE_CODE_CHILD_NOTES_DIR',
  'CLAUDE_CODE_SESSION_ID',
  'CLAUDE_CODE_SESSION_ATTENDED',
  'CLAUDE_CODE_ENTRYPOINT',
  'CLAUDE_CODE_EXECPATH',
  'CLAUDE_CODE_MESSAGING_SOCKET',
  'CLAUDE_CODE_MESSAGING_TOKEN',
  'ELECTRON_RUN_AS_NODE',
  'DAWSHA_ENV',
  'DAWSHA_PANE_ID',
  'DAWSHA_PANE_TOKEN',
  'DAWSHA_CLI'
]

const DROPPED = new Set(INHERITED_SESSION_VARS.map((name) => name.toUpperCase()))

/** The environment a new terminal starts from: Dawsha's own, without another session's markers. Names compare case-insensitively, as Windows does. */
export function cleanSessionEnv(source: NodeJS.ProcessEnv): Record<string, string> {
  const env: Record<string, string> = {}
  for (const [key, value] of Object.entries(source)) {
    if (value !== undefined && !DROPPED.has(key.toUpperCase())) env[key] = value
  }
  return env
}
