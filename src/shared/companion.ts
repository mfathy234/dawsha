/** The Dawsha companion: Pip, a chibi puppy that sits in the window, watches the cursor and reacts to sessions. */
export const COMPANION_PALETTES = ['mint', 'sky', 'peach', 'lilac', 'graphite'] as const
export const COMPANION_ACCESSORIES = ['none', 'bow', 'cap', 'glasses', 'scarf', 'headphones', 'party-hat'] as const
export const COMPANION_SIZES = ['small', 'medium', 'large'] as const

export type CompanionPalette = (typeof COMPANION_PALETTES)[number]
export type CompanionAccessory = (typeof COMPANION_ACCESSORIES)[number]
export type CompanionSize = (typeof COMPANION_SIZES)[number]
export type CompanionMood = 'idle' | 'working' | 'waiting' | 'done' | 'sleeping' | 'held' | 'focused'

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
  /** Normalized position within the window, from top-left (0, 0) to bottom-right (1, 1). */
  x: number
  y: number
}

export const DEFAULT_COMPANION: CompanionSettings = { enabled: true, palette: 'mint', accessory: 'none', size: 'medium', sound: false, reacts: true, introSeen: false, defaultedOn: true, x: 0.92, y: 0.92 }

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
