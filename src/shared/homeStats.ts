/** Numbers and sentences behind Home's day summary and charts. Pure, so they are tested without a window. */
import { activeMs, type WorkItem } from './workDashboard'

const HOUR = 3_600_000
const DAY = 24 * HOUR

type Spanned = Pick<WorkItem, 'startedAt' | 'endedAt' | 'spans'>

/** Active minutes in each hour of the day that starts at `dayStart`, cut at `now`. */
export function hourlyMinutes(items: readonly Spanned[], dayStart: number, now: number): number[] {
  return Array.from({ length: 24 }, (_, hour) => {
    const from = dayStart + hour * HOUR
    const to = Math.min(from + HOUR, now)
    if (to <= from) return 0
    // Parallel sessions overlap; an hour never shows more than its 60 minutes.
    return Math.min(60, Math.round(items.reduce((sum, item) => sum + activeMs(item, from, to), 0) / 60_000))
  })
}

/** Active time on each of `days` days from `start` (local midnights), cut at `now`. */
export function dailyActiveMs(items: readonly Spanned[], start: number, days: number, now: number): number[] {
  return Array.from({ length: days }, (_, index) => {
    const from = new Date(start)
    from.setDate(from.getDate() + index)
    const to = new Date(from)
    to.setDate(to.getDate() + 1)
    const end = Math.min(to.getTime(), now)
    return end <= from.getTime() ? 0 : items.reduce((sum, item) => sum + activeMs(item, from.getTime(), end), 0)
  })
}

export interface Share {
  key: string
  label: string
  ms: number
}

/** Time per project, largest first; the tail past `max - 1` folds into "Other". */
export function projectShares(rows: readonly { project: string; activeMs: number }[], max = 5): Share[] {
  const totals = new Map<string, number>()
  for (const row of rows) totals.set(row.project, (totals.get(row.project) ?? 0) + row.activeMs)
  const sorted = [...totals].map(([label, ms]) => ({ key: label, label, ms })).filter(share => share.ms > 0).sort((a, b) => b.ms - a.ms)
  if (sorted.length <= max) return sorted
  const rest = sorted.slice(max - 1).reduce((sum, share) => sum + share.ms, 0)
  return [...sorted.slice(0, max - 1), { key: 'other', label: 'Other', ms: rest }]
}

/** Days in a row, ending today (or yesterday when today is still empty), with any active time. */
export function streakDays(daily: readonly number[], todayIndex: number): number {
  let index = daily[todayIndex] > 0 ? todayIndex : todayIndex - 1
  let streak = 0
  while (index >= 0 && daily[index] > 0) { streak += 1; index -= 1 }
  return streak
}

export const formatSpan = (ms: number): string => {
  const minutes = Math.round(Math.max(0, ms) / 60_000)
  return minutes < 60 ? `${minutes}m` : `${Math.floor(minutes / 60)}h ${String(minutes % 60).padStart(2, '0')}m`
}

/** "+25%" / "−10%" against a previous amount, or null when there is nothing to compare. */
export function trendText(now: number, before: number): { text: string; up: boolean } | null {
  if (before <= 0 || now < 0) return null
  const change = Math.round(((now - before) / before) * 100)
  return { text: `${change >= 0 ? '+' : '−'}${Math.abs(change)}%`, up: change >= 0 }
}

export interface DaySummaryInput {
  totalMs: number
  sessions: number
  projects: Share[]
  files: number
  added: number
  removed: number
  costUsd: number | null
  firstAt: number | null
  lastAt: number | null
  needs: number
  working: number
}

const clock = (at: number): string => new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
const many = (n: number, word: string): string => `${n} ${word}${n === 1 ? '' : 's'}`

/** The day in a few plain sentences: what was done, where, and what is waiting. */
export function daySummary(input: DaySummaryInput): string[] {
  if (input.totalMs <= 0 && input.sessions === 0) {
    return [input.working > 0 ? `${many(input.working, 'session')} working, nothing recorded yet today.` : 'Nothing recorded yet today. Start a session and your day fills in here.']
  }
  const lines: string[] = []
  const where = input.projects.length === 1 ? ` in ${input.projects[0].label}` : input.projects.length > 1 ? ` across ${many(input.projects.length, 'project')}` : ''
  lines.push(`You worked ${formatSpan(input.totalMs)}${where} over ${many(input.sessions, 'session')}.`)
  if (input.projects.length > 1 && input.totalMs > 0) {
    const top = input.projects[0]
    lines.push(`Most of it went to ${top.label} (${Math.round((top.ms / input.totalMs) * 100)}%).`)
  }
  if (input.files > 0) lines.push(`You committed ${many(input.files, 'file')}, +${input.added} −${input.removed} lines.`)
  if (input.firstAt !== null && input.lastAt !== null) lines.push(`Started at ${clock(input.firstAt)}, last active at ${clock(input.lastAt)}.`)
  if (input.costUsd !== null && input.costUsd > 0) lines.push(`Agents cost $${input.costUsd.toFixed(2)} so far.`)
  if (input.needs > 0) lines.push(`${many(input.needs, 'session')} ${input.needs === 1 ? 'is' : 'are'} waiting on you.`)
  return lines
}

/** First and last active moments of the day across every item. */
export function dayBounds(items: readonly Spanned[], dayStart: number, now: number): { first: number | null; last: number | null } {
  let first: number | null = null
  let last: number | null = null
  for (const item of items) {
    const spans = item.spans && item.spans.length > 0 ? item.spans : [[item.startedAt, item.endedAt] as [number, number]]
    for (const [from, to] of spans) {
      const a = Math.max(from, dayStart)
      const b = Math.min(to, now, dayStart + DAY)
      if (b <= a) continue
      first = first === null ? a : Math.min(first, a)
      last = last === null ? b : Math.max(last, b)
    }
  }
  return { first, last }
}

export interface StandupInput {
  yesterday: { title: string; project: string; ms: number }[]
  today: { title: string; project: string; ms: number }[]
  notes: string
  needs: number
}

/** A standup in the usual three parts, ready to paste into a chat. */
export function standupText(input: StandupInput): string {
  const list = (rows: StandupInput['today']): string[] => rows.length ? rows.slice(0, 8).map(row => `- ${row.title} (${row.project}, ${formatSpan(row.ms)})`) : ['- Nothing recorded']
  const notes = input.notes.trim()
  return [
    'Yesterday', ...list(input.yesterday), '',
    'Today', ...list(input.today), '',
    'Blockers / notes', notes ? notes.split('\n').map(line => line.trim()).filter(Boolean).map(line => line.startsWith('-') ? line : `- ${line}`).join('\n') : (input.needs > 0 ? `- ${many(input.needs, 'session')} waiting on me` : '- None')
  ].join('\n')
}

/** Local calendar day key, the key daily notes are kept under. */
export const dayKeyOf = (at: number): string => {
  const date = new Date(at)
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`
}

const MAX_NOTE_DAYS = 60
const MAX_NOTE = 4000

/** Daily notes by day key: the newest 60 days, each at most 4000 characters. */
export function sanitizeHomeNotes(value: unknown): Record<string, string> {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return {}
  const entries = Object.entries(value)
    .filter((entry): entry is [string, string] => /^\d{4}-\d{2}-\d{2}$/.test(entry[0]) && typeof entry[1] === 'string' && entry[1].trim() !== '')
    .sort(([a], [b]) => b.localeCompare(a))
    .slice(0, MAX_NOTE_DAYS)
  return Object.fromEntries(entries.map(([key, text]) => [key, text.slice(0, MAX_NOTE)]))
}

export function setHomeNote(notes: Record<string, string>, day: string, text: string): Record<string, string> {
  const { [day]: _old, ...rest } = notes
  return sanitizeHomeNotes(text.trim() ? { ...rest, [day]: text } : rest)
}
