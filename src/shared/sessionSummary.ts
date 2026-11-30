import type { ChatItem, ChatTool } from './chatLog'

export const SUMMARY_PROMPT_MAX = 220
export const SUMMARY_GIST_MAX = 300
export const SUMMARY_GIST_SENTENCES = 3
export const SUMMARY_COMMAND_MAX = 160

export interface SummaryTurn {
  /** The id of the user message that opened the turn, or of its first item when the log starts mid-turn. */
  id: string
  /** What the user sent, trimmed to one short passage. Empty when the log starts with the agent speaking. */
  prompt: string
  /** The start of the agent's final reply in this turn. Empty when it has not answered. */
  gist: string
  /** Files the turn changed, each once, in the order they were first touched. */
  files: string[]
  /** Shell commands the turn ran, in order. */
  commands: string[]
}

export interface SessionSummary {
  turns: SummaryTurn[]
  /** Distinct files changed across the whole session. */
  fileCount: number
  commandCount: number
}

const SENTENCE_END = /(?<=[.!?。؟])\s+/
const MARKUP = /^(?:#{1,6}\s+|>\s+|[-*+]\s+|\d+[.)]\s+)/
const EMPHASIS = /(\*\*|__|`)/g

/** One line of plain text from markdown-ish prose, with runs of whitespace folded. */
const plainLine = (text: string): string => text.replace(EMPHASIS, '').replace(/\s+/g, ' ').trim()

/** Cuts at a word boundary and marks the cut, so a long sentence never ends mid-word. */
function clip(text: string, max: number): string {
  if (text.length <= max) return text
  const cut = text.slice(0, max)
  const space = cut.lastIndexOf(' ')
  return `${(space > max / 2 ? cut.slice(0, space) : cut).trimEnd()}…`
}

/** What the user asked, as one short line. */
export function promptLine(text: string): string {
  return clip(plainLine(text), SUMMARY_PROMPT_MAX)
}

/** The first paragraph of a reply, cut to its first few sentences and a short length. No model involved. */
export function replyGist(text: string): string {
  const paragraphs = text.split(/\n\s*\n/).map((part) => part.trim()).filter((part) => part !== '')
  const first = paragraphs.find((part) => !part.startsWith('```')) ?? ''
  const lines = first.split('\n').map((line) => line.replace(MARKUP, ''))
  const sentences = plainLine(lines.join(' ')).split(SENTENCE_END).slice(0, SUMMARY_GIST_SENTENCES)
  return clip(sentences.join(' '), SUMMARY_GIST_MAX)
}

/** The command a shell call ran, on one line. Falls back to the row's own target text. */
const commandOf = (tool: ChatTool): string => clip(plainLine(tool.command ?? tool.target), SUMMARY_COMMAND_MAX)

const changedFile = (tool: ChatTool): string | null => {
  if ((tool.activity !== 'edit' && tool.activity !== 'create') || tool.failed || !tool.path) return null
  return tool.path
}

interface Draft {
  id: string
  prompt: string
  reply: string
  files: readonly string[]
  commands: readonly string[]
}

const seal = (draft: Draft): SummaryTurn => ({
  id: draft.id,
  prompt: draft.prompt,
  gist: draft.reply === '' ? '' : replyGist(draft.reply),
  files: [...draft.files],
  commands: [...draft.commands]
})

const isEmpty = (draft: Draft): boolean =>
  draft.prompt === '' && draft.reply === '' && draft.files.length === 0 && draft.commands.length === 0

function advance(draft: Draft, item: ChatItem): Draft {
  if (item.kind === 'message' && item.role === 'agent') return item.text.trim() === '' ? draft : { ...draft, reply: item.text }
  if (item.kind !== 'tool') return draft
  if (item.activity === 'shell') {
    const command = commandOf(item)
    return command === '' ? draft : { ...draft, commands: [...draft.commands, command] }
  }
  const path = changedFile(item)
  return path && !draft.files.includes(path) ? { ...draft, files: [...draft.files, path] } : draft
}

/** Folds a session's chat log into one entry per prompt: the ask, the start of the answer, files changed and commands run. */
export function buildSessionSummary(items: readonly ChatItem[]): SessionSummary {
  const turns: SummaryTurn[] = []
  let draft: Draft | null = null
  const flush = (): void => {
    if (draft && !isEmpty(draft)) turns.push(seal(draft))
    draft = null
  }
  for (const item of items) {
    if (item.kind === 'message' && item.role === 'user') {
      flush()
      draft = { id: item.id, prompt: promptLine(item.text), reply: '', files: [], commands: [] }
      continue
    }
    draft = advance(draft ?? { id: item.id, prompt: '', reply: '', files: [], commands: [] }, item)
  }
  flush()
  const files = new Set(turns.flatMap((turn) => turn.files))
  return { turns, fileCount: files.size, commandCount: turns.reduce((sum, turn) => sum + turn.commands.length, 0) }
}

/** The last two parts of a path, for a compact row; the full path stays in the tooltip. */
export function shortPath(path: string): string {
  const parts = path.split(/[\\/]/).filter((part) => part !== '')
  return parts.slice(-2).join('/')
}
