import type { TabAgent } from '../../shared/types'

/** Every line the In this chat tab shows, in one place. */
export const INVENTORY_TEXT = {
  label: 'What this chat used',
  summary: 'Summary',
  reading: 'Reading the session log…',
  waiting: 'Waiting for the session to start. It fills in after your first message.',
  noSession: 'No session log yet. It appears after your first message.',
  stuckHint: 'Still empty? Switch this pane to Terminal: the agent may be waiting for an answer there.',
  unsupported: (agent: string) => `Not available for ${agent} yet.`,
  truncated: 'This log is very long, so only its newest part is counted.',
  sections: { todo: 'To-do', connectors: 'Connectors', files: 'Files', skills: 'Skills' },
  stats: { todo: 'done', connectors: 'calls', files: 'files', skills: 'skills' },
  statTitle: (section: string) => `Go to ${section}`,
  noTodo: 'No to-do list yet. The agent writes one for jobs with a few steps.',
  noTodoClaude:
    'No to-do list yet. Claude writes one only when its to-do tools are on: add "CLAUDE_CODE_ENABLE_TODO_TOOLS": "1" and "CLAUDE_CODE_ENABLE_TASKS": "1" to "env" in ~/.claude/settings.json, then start a new session.',
  noConnectors: 'No connectors used yet.',
  noFiles: 'No files read or changed yet.',
  noSkills: 'No skills used yet.',
  progress: 'To-do progress',
  inProgress: (count: number) => `${count} in progress`,
  progressText: (done: number, total: number) => `${done} of ${total} steps done`,
  filters: { all: 'All', changed: 'Changed', read: 'Read only' },
  filtersLabel: 'Show files',
  calls: (count: number) => `${count} call${count === 1 ? '' : 's'}`,
  failed: (count: number) => `${count} failed`,
  failedTag: 'failed',
  uses: (count: number) => `${count} use${count === 1 ? '' : 's'}`,
  helper: 'helper',
  typed: 'typed',
  showAll: (count: number) => `Show all ${count}`,
  callsOf: (name: string) => `Calls to ${name}, newest first`,
  olderCalls: (count: number) => `${count} older call${count === 1 ? '' : 's'} not kept`,
  marks: { created: 'Created', edited: 'Edited', read: 'Read' },
  openInFiles: 'Open in Files',
  addToPrompt: 'Add to prompt',
  copyPath: 'Copy path',
  copySkillPath: 'Copy SKILL.md path',
  copySkillName: 'Copy skill name',
  copied: 'Copied',
  copyFailed: 'Could not copy to the clipboard.',
  fileActions: (name: string) => `Actions for ${name}`,
  skillActions: (name: string) => `Actions for the ${name} skill`
} as const

/** The empty To-do line: Claude Code only gets its to-do tools when they are switched on, so say how. */
export const todoEmptyText = (agent: TabAgent): string => (agent === 'claude' ? INVENTORY_TEXT.noTodoClaude : INVENTORY_TEXT.noTodo)
