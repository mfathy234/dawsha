/** The Dawsha companion: Pip, a chibi puppy that sits in the window, watches the cursor and reacts to sessions. */
export const COMPANION_PALETTES = ['mint', 'sky', 'peach', 'lilac', 'graphite'] as const
export const COMPANION_ACCESSORIES = ['none', 'bow', 'cap', 'glasses', 'scarf', 'headphones', 'party-hat'] as const
export const COMPANION_SIZES = ['small', 'medium', 'large'] as const

export type CompanionPalette = (typeof COMPANION_PALETTES)[number]
export type CompanionAccessory = (typeof COMPANION_ACCESSORIES)[number]
export type CompanionSize = (typeof COMPANION_SIZES)[number]
export type CompanionMood = 'idle' | 'working' | 'waiting' | 'done' | 'sleeping' | 'held' | 'focused'

/** Today's counters, kept with the settings so the floating Pip, Home and the Mini window read the same numbers. */
export interface PipStats {
  /** Local day the counters belong to, as YYYY-MM-DD; they restart on a new day. */
  day: string
  cheers: number
  pets: number
  naps: number
  /** Days in a row with at least one cheer, up to lastCheerDay. */
  streak: number
  lastCheerDay: string
}

export const EMPTY_STATS: PipStats = { day: '', cheers: 0, pets: 0, naps: 0, streak: 0, lastCheerDay: '' }

export interface CompanionSettings {
  enabled: boolean
  palette: CompanionPalette
  accessory: CompanionAccessory
  size: CompanionSize
  sound: boolean
  /** Reacts to sessions: working, needs you, done and sleep. Off leaves it sitting. */
  reacts: boolean
  /** Pip has introduced itself; Replay introduction turns this off again. */
  introSeen: boolean
  /** The one-time move to "on by default" has run, so an explicit off is never overridden again. */
  defaultedOn: boolean
  /** Pip walks to the pane that needs an answer and offers Allow / Open. */
  walks: boolean
  /** A recap after the window was away for a while. */
  recap: boolean
  /** Hops and hearts for merged PRs, finished missions and relay handovers. */
  celebrates: boolean
  /** Suggestions such as switching a relay to another agent near a limit. */
  nudges: boolean
  /** The coat follows the accent (Emerald: mint, Ember: peach). */
  matchAccent: boolean
  /** Pip naps and stays quiet between these local times; only needs-you wakes it. */
  quietHours: boolean
  quietFrom: string
  quietTo: string
  /** End of the running focus timer, epoch ms; 0 when none runs. */
  focusUntil: number
  stats: PipStats
  /** Normalized position within the window, from top-left (0, 0) to bottom-right (1, 1). */
  x: number
  y: number
}

export const DEFAULT_COMPANION: CompanionSettings = { enabled: true, palette: 'mint', accessory: 'none', size: 'medium', sound: false, reacts: true, introSeen: false, defaultedOn: true, walks: true, recap: true, celebrates: true, nudges: true, matchAccent: false, quietHours: false, quietFrom: '22:00', quietTo: '07:00', focusUntil: 0, stats: EMPTY_STATS, x: 0.92, y: 0.92 }

export const COMPANION_PIXELS: Readonly<Record<CompanionSize, number>> = { small: 48, medium: 64, large: 88 }

/** Body, shade, accent, ink and cheek colours for each palette. */
export const PALETTE_COLOURS: Readonly<Record<CompanionPalette, readonly [string, string, string, string, string]>> = {
  mint: ['#34d399', '#22b07f', '#1f9e74', '#06281c', '#ff9fb2'],
  sky: ['#60a5fa', '#3b82f6', '#2563eb', '#0b1f3a', '#fda4af'],
  peach: ['#fdba74', '#fb923c', '#ea7a2b', '#3b1d0a', '#fb7185'],
  lilac: ['#c4b5fd', '#a78bfa', '#8b5cf6', '#221446', '#f9a8d4'],
  graphite: ['#9ca3af', '#6b7280', '#4b5563', '#111827', '#fca5a5']
}

const pick = <T extends string>(options: readonly T[], value: unknown, fallback: T): T => (options as readonly unknown[]).includes(value) ? value as T : fallback

const CLOCK = /^([01]\d|2[0-3]):[0-5]\d$/
const DAY = /^\d{4}-\d{2}-\d{2}$/
const count = (value: unknown): number => typeof value === 'number' && Number.isFinite(value) ? Math.min(99_999, Math.max(0, Math.floor(value))) : 0

function sanitizeStats(raw: unknown): PipStats {
  const value = raw && typeof raw === 'object' ? raw as Record<string, unknown> : {}
  const day = (key: unknown): string => typeof key === 'string' && DAY.test(key) ? key : ''
  return { day: day(value.day), cheers: count(value.cheers), pets: count(value.pets), naps: count(value.naps), streak: count(value.streak), lastCheerDay: day(value.lastCheerDay) }
}

export function sanitizeCompanion(raw: unknown): CompanionSettings {
  const value = raw && typeof raw === 'object' ? raw as Record<string, unknown> : {}
  const d = DEFAULT_COMPANION
  const x = typeof value.x === 'number' && Number.isFinite(value.x) ? Math.min(1, Math.max(0, value.x)) : d.x
  const y = typeof value.y === 'number' && Number.isFinite(value.y) ? Math.min(1, Math.max(0, value.y)) : d.y
  return {
    enabled: typeof value.enabled === 'boolean' ? value.enabled : d.enabled,
    palette: pick(COMPANION_PALETTES, value.palette, d.palette),
    accessory: pick(COMPANION_ACCESSORIES, value.accessory, d.accessory),
    size: pick(COMPANION_SIZES, value.size, d.size),
    sound: typeof value.sound === 'boolean' ? value.sound : d.sound,
    reacts: typeof value.reacts === 'boolean' ? value.reacts : d.reacts,
    introSeen: typeof value.introSeen === 'boolean' ? value.introSeen : d.introSeen,
    defaultedOn: typeof value.defaultedOn === 'boolean' ? value.defaultedOn : d.defaultedOn,
    walks: typeof value.walks === 'boolean' ? value.walks : d.walks,
    recap: typeof value.recap === 'boolean' ? value.recap : d.recap,
    celebrates: typeof value.celebrates === 'boolean' ? value.celebrates : d.celebrates,
    nudges: typeof value.nudges === 'boolean' ? value.nudges : d.nudges,
    matchAccent: typeof value.matchAccent === 'boolean' ? value.matchAccent : d.matchAccent,
    quietHours: typeof value.quietHours === 'boolean' ? value.quietHours : d.quietHours,
    quietFrom: typeof value.quietFrom === 'string' && CLOCK.test(value.quietFrom) ? value.quietFrom : d.quietFrom,
    quietTo: typeof value.quietTo === 'string' && CLOCK.test(value.quietTo) ? value.quietTo : d.quietTo,
    focusUntil: typeof value.focusUntil === 'number' && Number.isFinite(value.focusUntil) && value.focusUntil > 0 ? Math.floor(value.focusUntil) : 0,
    stats: sanitizeStats(value.stats),
    x,
    y
  }
}

export interface CompanionViewport { readonly width: number; readonly height: number }
export interface CompanionPoint { readonly x: number; readonly y: number }
export interface CompanionPixels { readonly left: number; readonly top: number }

const companionBounds = (viewport: CompanionViewport, size: number, padding = 8): CompanionPixels => ({
  left: Math.max(padding, viewport.width - size - padding),
  top: Math.max(padding, viewport.height - size - padding)
})

export function positionCompanion(point: CompanionPoint, viewport: CompanionViewport, size: number, padding = 8): CompanionPixels {
  const bounds = companionBounds(viewport, size, padding)
  return {
    left: Math.round(padding + Math.min(1, Math.max(0, point.x)) * (bounds.left - padding)),
    top: Math.round(padding + Math.min(1, Math.max(0, point.y)) * (bounds.top - padding))
  }
}

export function normalizeCompanionPoint(pixels: CompanionPixels, viewport: CompanionViewport, size: number, padding = 8): CompanionPoint {
  const bounds = companionBounds(viewport, size, padding)
  return {
    x: bounds.left === padding ? 0 : Math.min(1, Math.max(0, (pixels.left - padding) / (bounds.left - padding))),
    y: bounds.top === padding ? 0 : Math.min(1, Math.max(0, (pixels.top - padding) / (bounds.top - padding)))
  }
}

export interface CompanionSessionView { readonly id: string; readonly busy: boolean; readonly needsYou: boolean }

/** Nothing has run for this long: it curls up. */
export const SLEEP_AFTER_MS = 4 * 60_000

/** The lasting mood from the sessions; "done" and "held" are moments the component layers on top. */
export function moodFor(sessions: readonly CompanionSessionView[], lastActiveAt: number, now: number): CompanionMood {
  if (sessions.some((s) => s.needsYou)) return 'waiting'
  if (sessions.some((s) => s.busy)) return 'working'
  return now - lastActiveAt >= SLEEP_AFTER_MS ? 'sleeping' : 'idle'
}

const UNTOUCHED = ['palette', 'accessory', 'size', 'sound', 'reacts', 'x', 'y'] as const

/**
 * Turns the companion on once for a profile saved while it was off by default. A profile where anything about
 * the companion was changed was set up by its owner, so an off there is kept. Runs on the raw file, before sanitizing.
 */
export function companionOnByDefault(raw: unknown): unknown {
  if (typeof raw !== 'object' || raw === null) return raw
  const data = raw as Record<string, unknown>
  const saved = data.companion
  if (typeof saved !== 'object' || saved === null) return raw
  const companion = saved as Record<string, unknown>
  if (companion.defaultedOn === true) return raw
  const untouched = UNTOUCHED.every((key) => companion[key] === undefined || companion[key] === DEFAULT_COMPANION[key]) && (companion.followCursor === undefined || companion.followCursor === false)
  const wasOn = companion.enabled === true
  return { ...data, companion: { ...companion, defaultedOn: true, enabled: wasOn || untouched, introSeen: wasOn ? true : companion.introSeen } }
}
