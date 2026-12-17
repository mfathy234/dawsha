import type { CompanionPalette, CompanionSettings, PipStats } from './companion'
import { EMPTY_STATS } from './companion'

/** Pure logic behind Pip's features: quiet hours, the focus timer, counters, the recap, the menu and where Pip walks. */

export const FOCUS_MS = 25 * 60_000
export const RECAP_AWAY_MIN_MS = 10 * 60_000
export const NUDGE_PERCENT = 80
export const NUDGE_RESET_PERCENT = 65
const MIN_WAIT_MS = 60_000

export function clockMinutes(clock: string): number | null {
  const match = /^(\d{2}):(\d{2})$/.exec(clock)
  if (!match) return null
  const hours = Number(match[1])
  const minutes = Number(match[2])
  return hours > 23 || minutes > 59 ? null : hours * 60 + minutes
}

/** Whether a time of day (minutes since midnight) falls in the quiet window; the window may wrap past midnight. */
export function inQuietHours(settings: Pick<CompanionSettings, 'quietHours' | 'quietFrom' | 'quietTo'>, minuteOfDay: number): boolean {
  if (!settings.quietHours) return false
  const from = clockMinutes(settings.quietFrom)
  const to = clockMinutes(settings.quietTo)
  if (from === null || to === null || from === to) return false
  return from < to ? minuteOfDay >= from && minuteOfDay < to : minuteOfDay >= from || minuteOfDay < to
}

export const minuteOfDay = (now: Date): number => now.getHours() * 60 + now.getMinutes()

export function dayKey(now: Date): string {
  const pad = (n: number): string => String(n).padStart(2, '0')
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`
}

const previousDay = (day: string): string => {
  const [y, m, d] = day.split('-').map(Number)
  return dayKey(new Date(y, m - 1, d - 1))
}

export type StatKind = 'cheers' | 'pets' | 'naps'

/** The counters for today: yesterday's numbers are dropped, the streak survives while it can still continue. */
export function rollStats(stats: PipStats, today: string): PipStats {
  return stats.day === today ? stats : { ...EMPTY_STATS, day: today, streak: stats.streak, lastCheerDay: stats.lastCheerDay }
}

export function bumpStat(stats: PipStats, kind: StatKind, today: string): PipStats {
  const rolled = rollStats(stats, today)
  const next = { ...rolled, [kind]: rolled[kind] + 1 }
  if (kind !== 'cheers' || rolled.lastCheerDay === today) return next
  return { ...next, lastCheerDay: today, streak: rolled.lastCheerDay === previousDay(today) ? rolled.streak + 1 : 1 }
}

/** The streak as it stands today: a missed day ends it. */
export function streakNow(stats: PipStats, today: string): number {
  return stats.lastCheerDay === today || stats.lastCheerDay === previousDay(today) ? stats.streak : 0
}

export const focusLeft = (until: number, now: number): number => Math.max(0, until - now)
export const focusActive = (until: number, now: number): boolean => until > now

export function focusLabel(ms: number): string {
  const total = Math.ceil(Math.max(0, ms) / 1000)
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`
}

export const focusProgress = (left: number, total = FOCUS_MS): number => Math.min(1, Math.max(0, 1 - left / total))

/** While a focus timer runs only quiet notices wait; anything that needs the owner, and errors, still show. */
export function holdToast(active: boolean, kind: 'info' | 'error', source: string | undefined): boolean {
  return active && kind === 'info' && !PASS_THROUGH.has(source ?? '')
}

/** Sources that ask the owner for something (needs-you, an HTTP request waiting for approval) are never held. */
const PASS_THROUGH: ReadonlySet<string> = new Set(['needs', 'http'])

export interface PipSessionLine { readonly needsYou: boolean; readonly busy: boolean }

export type PipEvent =
  | { type: 'finished'; at: number; paneId: string; name: string; files: number | null }
  | { type: 'merged'; at: number; number: number; name: string }
  | { type: 'waited'; at: number; paneId: string; name: string; ms: number }
  | { type: 'mission'; at: number; name: string }
  | { type: 'handover'; at: number; name: string; to: string }

export interface Recap {
  headline: string
  lines: string[]
  /** The session worth jumping to first, or null. */
  topPane: string | null
  topName: string
}

const minutes = (ms: number): string => {
  const total = Math.max(1, Math.round(ms / 60_000))
  return total < 60 ? `${total} min` : `${Math.floor(total / 60)} h${total % 60 ? ` ${total % 60} min` : ''}`
}

const plural = (n: number, one: string, many = `${one}s`): string => `${n} ${n === 1 ? one : many}`

export interface StillWaiting { paneId: string; name: string; since: number }

/** What Pip tells you after a while away (or at any time from its menu). Empty `lines` means nothing happened. */
export function buildRecap(events: readonly PipEvent[], waiting: readonly StillWaiting[], awayMs: number | null, now: number): Recap {
  const lines: string[] = []
  const finished = events.filter((e): e is Extract<PipEvent, { type: 'finished' }> => e.type === 'finished')
  const files = (e: { files: number | null }): string => (e.files ? ` (${plural(e.files, 'file')})` : '')
  if (finished.length === 1) lines.push(`${finished[0].name} finished${files(finished[0])}`)
  else if (finished.length > 1) lines.push(`${plural(finished.length, 'session')} finished: ${finished.slice(0, 3).map((e) => e.name).join(', ')}${finished.length > 3 ? '…' : ''}`)
  for (const e of events) {
    if (e.type === 'merged') lines.push(`PR #${e.number} merged`)
    else if (e.type === 'mission') lines.push(`Mission ${e.name} finished`)
    else if (e.type === 'handover') lines.push(`${e.name} handed over to ${e.to}`)
  }
  const waited = events.filter((e): e is Extract<PipEvent, { type: 'waited' }> => e.type === 'waited' && e.ms >= MIN_WAIT_MS)
  const still = waiting.map((w) => ({ paneId: w.paneId, name: w.name, ms: now - w.since, now: true }))
  for (const w of [...waited.map((e) => ({ paneId: e.paneId, name: e.name, ms: e.ms, now: false })), ...still]) {
    if (w.ms >= MIN_WAIT_MS) lines.push(`${w.name} waited ${minutes(w.ms)} for you${w.now ? ' and still does' : ''}`)
  }
  const longest = [...still, ...waited.map((e) => ({ paneId: e.paneId, name: e.name, ms: e.ms }))].sort((a, b) => b.ms - a.ms)[0]
  const top = still.sort((a, b) => b.ms - a.ms)[0] ?? longest ?? finished.sort((a, b) => (b.files ?? 0) - (a.files ?? 0))[0]
  const headline = awayMs === null ? 'Your day so far' : `Welcome back! ${minutes(awayMs)} away.`
  return { headline, lines, topPane: top?.paneId ?? null, topName: top?.name ?? '' }
}

export type PipMenuId = 'needs' | 'start' | 'recap' | 'focus' | 'pet' | 'nap' | 'customize' | 'hide'

export interface PipMenuItem { id: PipMenuId; label: string; badge?: string; hint?: string; separatorBefore?: boolean; disabled?: boolean }

export interface PipMenuFacts { needs: number; focusActive: boolean; napping: boolean }

export function pipMenu(facts: PipMenuFacts): PipMenuItem[] {
  return [
    { id: 'needs', label: 'Go to what needs me', badge: facts.needs > 0 ? String(facts.needs) : undefined, disabled: facts.needs === 0 },
    { id: 'start', label: 'Start a session', hint: 'Ctrl N' },
    { id: 'recap', label: 'Recap my day' },
    { id: 'focus', label: facts.focusActive ? 'Stop the focus timer' : 'Focus timer 25 min' },
    { id: 'pet', label: 'Pet Pip', separatorBefore: true },
    { id: 'nap', label: facts.napping ? 'Wake Pip up' : 'Nap until something happens' },
    { id: 'customize', label: 'Customize Pip…' },
    { id: 'hide', label: 'Hide Pip' }
  ]
}

/** Where Pip's feet go to stand at the bottom of a pane, kept inside the window. */
export function walkSpot(rect: { left: number; right: number; bottom: number; width: number; height: number }, viewport: { width: number; height: number }, size: number, pad = 8): { x: number; y: number } | null {
  if (rect.width < size || rect.height < size) return null
  const centre = (rect.left + rect.right) / 2
  return {
    x: Math.min(viewport.width - pad - size / 2, Math.max(pad + size / 2, centre)),
    y: Math.min(viewport.height - pad, Math.max(pad + size, rect.bottom - 6))
  }
}

/** The question Pip asks, from the prompt's tool and target. */
export function askText(tool: string, target: string, title: string): string {
  const shown = target.length > 60 ? `${target.slice(0, 59)}…` : target
  if (tool === 'Bash' && shown) return `Run ${shown}?`
  if (shown && /^(Edit|Write|NotebookEdit)$/.test(tool)) return `Change ${shown}?`
  if (shown) return `${tool} ${shown}?`
  return title ? `${title} needs you` : 'A session needs you'
}

export interface Nudge { key: string; paneId: string; text: string; from: string; to: string }

/** Whether a limit reading has reached the point where Pip suggests another agent; a reading that fell back re-arms it. */
export function nudgeDue(percent: number, alreadyNudged: boolean): { due: boolean; reset: boolean } {
  if (percent < NUDGE_RESET_PERCENT) return { due: false, reset: true }
  return { due: percent >= NUDGE_PERCENT && !alreadyNudged, reset: false }
}

export const nudgeText = (agent: string, percent: number, to: string): string => `${agent} is at ${Math.round(percent)}% of its 5-hour limit. Switch this relay to ${to}?`

/** The palette Pip wears: the owner's pick, or the one that goes with the accent. */
export function effectivePalette(settings: Pick<CompanionSettings, 'palette' | 'matchAccent'>, accent: string | undefined): CompanionPalette {
  if (!settings.matchAccent) return settings.palette
  return accent === 'ember' ? 'peach' : 'mint'
}
