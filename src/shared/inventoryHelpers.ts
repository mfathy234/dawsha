/**
 * Pure steps for the Helpers card of the In this chat tab: the sub-agents (helpers) a Claude session started.
 * Each writes its own transcript to <session>/subagents/agent-<id>.jsonl with an agent-<id>.meta.json beside it;
 * the session's log carries the <task-notification> that says how a background helper ended.
 */
import type { HelperEntry, HelperNote, HelperStatus } from './chatInventory'
import { asTime, flat, isRecord, parseJson, type Json } from './transcript'

/** A helper that has written nothing for this long and was never reported finished is shown as stopped. */
export const HELPER_STALE_MS = 15 * 60 * 1000
export const HELPER_ACTIVITIES_KEPT = 5
const ACTIVITY_MAX = 80

const str = (value: unknown): string => (typeof value === 'string' ? value.trim() : '')
const count = (value: unknown): number => (typeof value === 'number' && Number.isFinite(value) && value > 0 ? Math.round(value) : 0)
const baseName = (path: string): string => path.split(/[\\/]/).filter(Boolean).pop() ?? path

export interface HelperMeta {
  type: string
  description: string
  model: string
  worktree: string
  branch: string
  finished: boolean
}

/** The agent-<id>.meta.json file, or null when it is not JSON. */
export function parseHelperMeta(text: string): HelperMeta | null {
  const data = parseJson(text)
  if (!isRecord(data)) return null
  return {
    type: str(data.agentType),
    description: str(data.description),
    model: str(data.model),
    worktree: str(data.worktreePath),
    branch: str(data.worktreeBranch),
    finished: data.finished === true
  }
}

const EDIT_TOOLS: ReadonlySet<string> = new Set(['edit', 'multiedit', 'write', 'notebookedit'])

/** A tool call as a short phrase: what the helper is doing right now. */
export function toolPhrase(name: string, input: unknown): string {
  const args: Json = isRecord(input) ? input : {}
  const lower = name.toLowerCase()
  const file = baseName(str(args.file_path) || str(args.notebook_path) || str(args.path))
  if (lower === 'bash') return flat(str(args.description) || str(args.command), ACTIVITY_MAX) || name
  if (EDIT_TOOLS.has(lower)) return file ? `Editing ${file}` : name
  if (lower === 'read') return file ? `Reading ${file}` : name
  if (lower === 'agent' || lower === 'task') return flat(str(args.description), ACTIVITY_MAX) || name
  return flat(name.replace(/^mcp__/, '').replace(/__/g, ' '), ACTIVITY_MAX)
}

export interface HelperTranscript {
  firstAt: number
  lastAt: number
  /** Output tokens of every reply so far. */
  outputTokens: number
  /** Oldest first. */
  activities: string[]
  /** The last record is the helper's final answer. */
  ended: boolean
}

export const EMPTY_TRANSCRIPT: HelperTranscript = { firstAt: 0, lastAt: 0, outputTokens: 0, activities: [], ended: false }

export interface HelperParser {
  feed(text: string): void
  snapshot(): HelperTranscript
}

/** Reads one helper's transcript in pieces. A reply is logged once per content block with the same usage, so tokens are kept per message id. */
export function createHelperParser(): HelperParser {
  let firstAt = 0
  let lastAt = 0
  let ended = false
  let activities: string[] = []
  const tokens = new Map<string, number>()
  let anonymous = 0
  const reply = (record: Json): void => {
    const message = isRecord(record.message) ? record.message : {}
    const usage = isRecord(message.usage) ? message.usage : {}
    tokens.set(str(message.id) || `#${anonymous++}`, count(usage.output_tokens))
    ended = message.stop_reason === 'end_turn'
    if (!Array.isArray(message.content)) return
    for (const part of message.content) {
      if (!isRecord(part) || part.type !== 'tool_use') continue
      const phrase = toolPhrase(str(part.name), part.input)
      if (phrase !== '' && activities[activities.length - 1] !== phrase) activities = [...activities, phrase].slice(-HELPER_ACTIVITIES_KEPT)
    }
  }
  return {
    feed(text) {
      for (const line of text.split('\n')) {
        if (line.trim() === '') continue
        const record = parseJson(line)
        if (!isRecord(record) || (record.type !== 'assistant' && record.type !== 'user')) continue
        const at = asTime(record.timestamp) ?? 0
        if (firstAt === 0 || (at > 0 && at < firstAt)) firstAt = at
        lastAt = Math.max(lastAt, at)
        if (record.type === 'assistant') reply(record)
        else ended = false
      }
    },
    snapshot: () => ({ firstAt, lastAt, outputTokens: [...tokens.values()].reduce((sum, value) => sum + value, 0), activities, ended })
  }
}

const NOTE_BLOCK = /<task-notification>([\s\S]*?)<\/task-notification>/g
const tag = (block: string, name: string): string => new RegExp(`<${name}>([^<]*)</${name}>`).exec(block)?.[1].trim() ?? ''

/** How a notification's status word reads for a helper; other words (and other kinds of task) are not about how a helper ended. */
export function noteStatus(word: string): HelperStatus | null {
  if (word === 'completed') return 'done'
  if (word === 'failed') return 'failed'
  if (word === 'killed' || word === 'stopped') return 'stopped'
  return null
}

/** The notifications in a user message: which task ended, how, and its usage. */
export function parseTaskNotifications(text: string): HelperNote[] {
  if (!text.includes('<task-notification>')) return []
  return [...text.matchAll(NOTE_BLOCK)].flatMap((match): HelperNote[] => {
    const id = tag(match[1], 'task-id')
    const status = noteStatus(tag(match[1], 'status'))
    if (id === '' || status === null) return []
    return [{ id, status, tokens: count(Number(tag(match[1], 'subagent_tokens'))), durationMs: count(Number(tag(match[1], 'duration_ms'))) }]
  })
}

/** The note a foreground helper's own result gives, or null when the result is not a finished helper's. */
export function resultNote(value: unknown): HelperNote | null {
  if (!isRecord(value) || value.status !== 'completed') return null
  const id = str(value.agentId)
  return id === '' ? null : { id, status: 'done', tokens: count(value.totalTokens), durationMs: count(value.totalDurationMs) }
}

function statusOf(meta: HelperMeta, transcript: HelperTranscript, note: HelperNote | undefined, now: number): HelperStatus {
  if (note) return note.status
  if (meta.finished || transcript.ended) return 'done'
  return transcript.lastAt > 0 && now - transcript.lastAt > HELPER_STALE_MS ? 'stopped' : 'running'
}

/** One helper from its meta file, transcript and the parent's note about it. */
export function buildHelper(id: string, meta: HelperMeta, transcript: HelperTranscript, note: HelperNote | undefined, now: number): HelperEntry {
  const status = statusOf(meta, transcript, note, now)
  const running = status === 'running'
  const endedAt = running ? 0 : transcript.lastAt
  const measured = endedAt > 0 && transcript.firstAt > 0 ? endedAt - transcript.firstAt : 0
  return {
    id,
    type: meta.type || 'agent',
    description: meta.description,
    model: meta.model,
    status,
    startedAt: transcript.firstAt,
    endedAt,
    durationMs: running ? 0 : note?.durationMs || measured,
    tokens: note?.tokens || transcript.outputTokens,
    tokensFinal: (note?.tokens ?? 0) > 0,
    activity: transcript.activities[transcript.activities.length - 1] ?? '',
    recent: transcript.activities,
    branch: meta.branch,
    worktree: meta.worktree
  }
}

/** Running helpers first, then the rest with the newest ending first. */
export function sortHelpers(helpers: readonly HelperEntry[]): HelperEntry[] {
  const rank = (helper: HelperEntry): number => (helper.status === 'running' ? 0 : 1)
  return [...helpers].sort((a, b) => rank(a) - rank(b) || (b.endedAt || b.startedAt) - (a.endedAt || a.startedAt))
}

/** "11m 34s", "45s", "1h 05m". */
export function formatElapsed(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1000))
  if (seconds < 60) return `${seconds}s`
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) return `${minutes}m ${String(seconds % 60).padStart(2, '0')}s`
  return `${Math.floor(minutes / 60)}h ${String(minutes % 60).padStart(2, '0')}m`
}

/** "950", "12.3k", "190.4k", "1.2M". */
export function formatTokens(tokens: number): string {
  if (tokens < 1000) return String(tokens)
  if (tokens < 1_000_000) return `${(tokens / 1000).toFixed(1)}k`
  return `${(tokens / 1_000_000).toFixed(1)}M`
}
