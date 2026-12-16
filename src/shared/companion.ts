/** The Dawsha companion: an opt-in puppy along the bottom of the window that reacts to sessions. */
export const COMPANION_PALETTES = ['mint', 'sky', 'peach', 'lilac', 'graphite'] as const
export const COMPANION_ACCESSORIES = ['none', 'bow', 'cap', 'glasses', 'scarf', 'headphones', 'party-hat'] as const
export const COMPANION_SIZES = ['small', 'medium', 'large'] as const

export type CompanionPalette = (typeof COMPANION_PALETTES)[number]
export type CompanionAccessory = (typeof COMPANION_ACCESSORIES)[number]
export type CompanionSize = (typeof COMPANION_SIZES)[number]
export type CompanionMood = 'idle' | 'working' | 'waiting' | 'done' | 'sleeping' | 'held'

export interface CompanionSettings {
  enabled: boolean
  palette: CompanionPalette
  accessory: CompanionAccessory
  size: CompanionSize
  sound: boolean
  /** Reacts to sessions: working, needs you, done and sleep. Off leaves it sitting. */
  reacts: boolean
  /** Where it sits along the bottom edge, 0 (left) to 1 (right). */
  x: number
}

export const DEFAULT_COMPANION: CompanionSettings = { enabled: false, palette: 'mint', accessory: 'none', size: 'medium', sound: false, reacts: true, x: 0.92 }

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
  return {
    enabled: typeof value.enabled === 'boolean' ? value.enabled : d.enabled,
    palette: pick(COMPANION_PALETTES, value.palette, d.palette),
    accessory: pick(COMPANION_ACCESSORIES, value.accessory, d.accessory),
    size: pick(COMPANION_SIZES, value.size, d.size),
    sound: typeof value.sound === 'boolean' ? value.sound : d.sound,
    reacts: typeof value.reacts === 'boolean' ? value.reacts : d.reacts,
    x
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
