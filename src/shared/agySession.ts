import type { RateLimitWindow } from './types'
import { asTime, cleanText, flat, isRecord, records, TOOL_ARG_MAX, type Json, type ParsedSession, type TranscriptEntry } from './transcript'

/** The Antigravity CLI writes one JSON step per line in brain/<conversationId>/.system_generated/logs/transcript.jsonl. */
export const AGY_KNOWN_TYPES: ReadonlySet<string> = new Set(['USER_INPUT', 'PLANNER_RESPONSE', 'GENERIC', 'SYSTEM_MESSAGE', 'ERROR_MESSAGE'])

const REQUEST = /<USER_REQUEST>\s*([\s\S]*?)\s*<\/USER_REQUEST>/
const META_BLOCK = /<(ADDITIONAL_METADATA|USER_SETTINGS_CHANGE|SYSTEM_MESSAGE|EPHEMERAL_MESSAGE|CONVERSATION_SUMMARIES|ARTIFACTS)>[\s\S]*?<\/\1>/g

/** What the person typed: the text inside the USER_REQUEST wrapper, or the content without the metadata blocks around it. */
export function agyUserText(content: unknown): string {
  if (typeof content !== 'string') return ''
  const wrapped = REQUEST.exec(content)
  if (wrapped) return wrapped[1].trim()
  return content.replace(META_BLOCK, '').trim()
}

/** Tool arguments arrive with every value JSON-encoded (a quoted string); this gives the plain values back. */
export function agyArgs(args: unknown): Json {
  if (!isRecord(args)) return {}
  const out: Json = {}
  for (const [key, value] of Object.entries(args)) {
    if (typeof value !== 'string') {
      out[key] = value
      continue
    }
    try {
      out[key] = JSON.parse(value)
    } catch {
      out[key] = value
    }
  }
  return out
}

export interface AgyToolCall {
  name: string
  args: Json
}

export function agyToolCalls(record: Json): AgyToolCall[] {
  if (!Array.isArray(record.tool_calls)) return []
  return record.tool_calls.flatMap((call) => (isRecord(call) && typeof call.name === 'string' ? [{ name: call.name, args: agyArgs(call.args) }] : []))
}

const str = (value: unknown): string => (typeof value === 'string' ? value : '')

/** The one line a tool call is shown as: its path, command or summary. */
export function agyToolArg(call: AgyToolCall): string {
  const { args } = call
  const pick = ['toolSummary', 'CommandLine', 'Path', 'AbsolutePath', 'TargetFile', 'File', 'Query', 'Pattern', 'Url', 'Prompt']
  for (const key of pick) {
    const value = str(args[key])
    if (value.trim() !== '') return flat(value, TOOL_ARG_MAX)
  }
  return ''
}

/** A quota error: "RESOURCE_EXHAUSTED (code 429) ... Resets in 167h11m39s". */
export const AGY_QUOTA = /RESOURCE_EXHAUSTED|\(code 429\)|quota (?:exhausted|exceeded)/i

/** Milliseconds from "Resets in 167h11m39s" (hours, minutes, seconds, each optional); null when there is no such text. */
export function agyResetMs(text: string): number | null {
  const match = /resets?\s+in\s+((?:\d+\s*[dhms]\s*)+)/i.exec(text)
  if (!match) return null
  let total = 0
  for (const part of match[1].matchAll(/(\d+)\s*([dhms])/gi)) {
    const unit = part[2].toLowerCase()
    total += Number(part[1]) * (unit === 'd' ? 86_400_000 : unit === 'h' ? 3_600_000 : unit === 'm' ? 60_000 : 1000)
  }
  return total > 0 ? total : null
}

export interface AgyUsageRow {
  name: string
  /** Percent of the quota left, 0 to 100. */
  remainingPct: number
  window: string
  resetsAt: number | null
}

/** Rows of `agy usage`: "Gemini Models<TAB>Weekly Limit Remaining<TAB>0%<TAB>2026-12-24T16:00:01Z". */
export function parseAgyUsage(output: string): AgyUsageRow[] {
  const rows: AgyUsageRow[] = []
  for (const line of output.split(/\r?\n/)) {
    const cells = line.split('\t').map((cell) => cell.trim())
    if (cells.length < 3) continue
    const percent = /^(\d+(?:\.\d+)?)\s*%$/.exec(cells[2])
    if (!percent) continue
    const reset = cells[3] ? Date.parse(cells[3]) : Number.NaN
    rows.push({ name: cells[0], remainingPct: Math.min(100, Math.max(0, Number(percent[1]))), window: cells[1].replace(/\s*Remaining$/i, ''), resetsAt: Number.isNaN(reset) ? null : reset })
  }
  return rows
}

import type { SessionDetail } from './sessionDetail'

/** First prompt, last answer, model and count from a transcript (or a sample of its head and tail). */
export function agyDetail(text: string, scale = 1): SessionDetail {
  const parsed = parseAgySession(text)
  const turns = parsed.entries.filter((entry) => entry.kind !== 'tool')
  const first = turns.find((entry) => entry.kind === 'user')
  const last = [...turns].reverse().find((entry) => entry.kind === 'assistant')
  return {
    messages: Math.round(turns.length * scale),
    ...(first && 'text' in first ? { firstPrompt: first.text } : {}),
    ...(last && 'text' in last ? { lastAssistant: last.text.slice(0, 600) } : {}),
    ...(parsed.model ? { model: parsed.model } : {}),
    ...(parsed.startedAt !== undefined ? { startedAt: parsed.startedAt } : {})
  }
}

/** Reads a transcript for the export and the handoff: prompts, answers and one line per tool call. */
export function parseAgySession(text: string): ParsedSession {
  const entries: TranscriptEntry[] = []
  const session: ParsedSession = { entries }
  let first: number | undefined
  let last: number | undefined
  for (const record of records(text)) {
    const at = asTime(record.created_at)
    if (at !== undefined) {
      first = first === undefined ? at : Math.min(first, at)
      last = last === undefined ? at : Math.max(last, at)
    }
    if (record.type === 'USER_INPUT' && record.source === 'USER_EXPLICIT') {
      const body = cleanText(agyUserText(record.content)).trim()
      if (body !== '') entries.push({ kind: 'user', text: body })
    } else if (record.type === 'PLANNER_RESPONSE') {
      if (typeof record.model === 'string' && record.model !== '') session.model = record.model
      const body = cleanText(str(record.content)).trim()
      if (body !== '') entries.push({ kind: 'assistant', text: body })
      for (const call of agyToolCalls(record)) entries.push({ kind: 'tool', name: flat(call.name, 60), arg: agyToolArg(call) })
    }
  }
  session.startedAt = first
  session.endedAt = last
  return session
}

export interface AgyHistoryEntry {
  conversationId: string
  workspace: string
  display: string
  at: number
}

/** The conversations history.jsonl names, newest last; lines without a conversationId are prompts logged before it existed. */
export function parseAgyHistory(text: string): AgyHistoryEntry[] {
  const out = new Map<string, AgyHistoryEntry>()
  for (const record of records(text)) {
    const id = str(record.conversationId)
    const workspace = str(record.workspace)
    if (id === '' || workspace === '' || !/^[\w-]+$/.test(id)) continue
    const known = out.get(id)
    out.set(id, { conversationId: id, workspace, display: known?.display ?? str(record.display), at: typeof record.timestamp === 'number' ? record.timestamp : (known?.at ?? 0) })
  }
  return [...out.values()]
}

/** A turn that ends the answer has no tool call left to run; a step that errors is retried for a little while. */
const ERROR_BUSY_MS = 25_000
const STALE_BUSY_MS = 10 * 60_000

export interface AgyTail {
  status: 'busy' | 'idle'
  model?: string
  startedAt?: number
  headless: boolean
}

/** Status, model and start of a conversation from the transcript's lines (the first step is needed for the start). */
export function agyTail(text: string, modifiedAt: number, now: number): AgyTail {
  const all = records(text)
  const first = all[0]
  const headless = first !== undefined && !(first.type === 'USER_INPUT' && first.source === 'USER_EXPLICIT')
  let model: string | undefined
  for (const record of all) if (record.type === 'PLANNER_RESPONSE' && typeof record.model === 'string' && record.model !== '') model = record.model
  const last = all[all.length - 1]
  let status: 'busy' | 'idle' = 'idle'
  if (last) {
    const age = now - modifiedAt
    if (last.type === 'ERROR_MESSAGE') status = age < ERROR_BUSY_MS ? 'busy' : 'idle'
    else if (last.type === 'PLANNER_RESPONSE') status = agyToolCalls(last).length > 0 && age < STALE_BUSY_MS ? 'busy' : 'idle'
    else status = age < STALE_BUSY_MS ? 'busy' : 'idle'
  }
  return { status, ...(model ? { model } : {}), ...(first && asTime(first.created_at) !== undefined ? { startedAt: asTime(first.created_at) } : {}), headless }
}

/** The ring a usage row becomes: percent is how much is used, so the rows' "remaining" is turned around. */
export function agyLimitWindows(rows: readonly AgyUsageRow[]): RateLimitWindow[] {
  const short = (name: string): string => name.replace(/\s+models?$/i, '').trim()
  return rows.map((row) => {
    const week = /week/i.test(row.window)
    const day = /day|daily/i.test(row.window)
    const hours = /(\d+)\s*-?\s*h/i.exec(row.window)
    const span = week ? 'week' : day ? 'day' : hours ? `${hours[1]}h` : 'limit'
    const key = `${short(row.name).toLowerCase().replace(/[^a-z0-9]+/g, '_')}_${span}`
    return { key, label: rows.length > 1 ? `${short(row.name)} ${span}` : span, percent: Math.round(100 - row.remainingPct), resetsAt: row.resetsAt }
  })
}

/** A conversation's title in a list: its first prompt on one line, or a plain name when there is none. */
export const agyTitle = (display: string): string => display.replace(/\s+/g, ' ').trim().slice(0, 80) || 'Antigravity session'
