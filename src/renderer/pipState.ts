import type { CompanionMood, CompanionSessionView, PipStats } from '../shared/companion'
import { moodFor } from '../shared/companion'
import { bumpStat, dayKey, focusLeft, inQuietHours, minuteOfDay, rollStats, streakNow, type PipEvent, type StatKind } from '../shared/pip'
import { saveSettings } from './actions'
import { derivePanes } from './derive'
import { store, type AppState } from './state'

/**
 * Pip's shared state. One place for the floating Pip, Home's Pip card and the Mini window:
 *   pipSnapshot(state)        the mood, how many sessions need you, today's counters, the focus timer and quiet hours
 *   subscribePip(listener)    called when the mood or a counter changes
 *   bumpPip(kind)             counts a cheer, a pet or a nap (saved with the settings, a moment later)
 *   logPipEvent / pipEvents   what happened lately, for the recap
 * Counters live in settings.companion.stats, never in localStorage.
 */
export interface PipSnapshot {
  mood: CompanionMood
  needs: number
  working: number
  stats: PipStats
  streak: number
  focusLeftMs: number
  quiet: boolean
}

const SAVE_DELAY_MS = 1500
const MAX_EVENTS = 200
const listeners = new Set<() => void>()
let published: CompanionMood | null = null
let lastActiveAt = Date.now()
let saveTimer: number | undefined
let events: readonly PipEvent[] = []

const notify = (): void => { for (const listener of [...listeners]) listener() }

export function subscribePip(listener: () => void): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

/** The floating Pip reports the mood it wears, so every other view shows the same face. */
export function publishPipMood(mood: CompanionMood | null): void {
  if (published === mood) return
  published = mood
  notify()
}

export function pipSnapshot(state: AppState, now = Date.now()): PipSnapshot {
  const settings = state.settings.companion
  const sessions: CompanionSessionView[] = derivePanes(state).filter((view) => view.agent !== 'shell').map((view) => ({ id: view.pane.id, busy: view.status === 'busy', needsYou: view.attention === 'needs' }))
  if (sessions.some((s) => s.busy || s.needsYou)) lastActiveAt = now
  const date = new Date(now)
  const quiet = inQuietHours(settings, minuteOfDay(date))
  const lasting = moodFor(sessions, lastActiveAt, now)
  const mood = published ?? (quiet && lasting !== 'waiting' ? 'sleeping' : lasting)
  const today = dayKey(date)
  return {
    mood, needs: sessions.filter((s) => s.needsYou).length, working: sessions.filter((s) => s.busy).length,
    stats: rollStats(settings.stats, today), streak: streakNow(settings.stats, today), focusLeftMs: focusLeft(settings.focusUntil, now), quiet
  }
}

export function bumpPip(kind: StatKind, now = Date.now()): void {
  const companion = store.state.settings.companion
  const stats = bumpStat(companion.stats, kind, dayKey(new Date(now)))
  store.set((s) => ({ ...s, settings: { ...s.settings, companion: { ...s.settings.companion, stats } } }))
  window.clearTimeout(saveTimer)
  saveTimer = window.setTimeout(() => { saveTimer = undefined; void saveSettings({ companion: store.state.settings.companion }) }, SAVE_DELAY_MS)
  notify()
}

export const pipEvents = (): readonly PipEvent[] => events

const eventListeners = new Set<(event: PipEvent) => void>()

export function onPipEvent(listener: (event: PipEvent) => void): () => void {
  eventListeners.add(listener)
  return () => eventListeners.delete(listener)
}

export function logPipEvent(event: PipEvent): void {
  events = [...events, event].slice(-MAX_EVENTS)
  for (const listener of [...eventListeners]) listener(event)
}

