import { contrastRatio, luminance } from './contrast'
import type { Theme } from './themes'
import { mix, type ThemeKind } from './themeLadder'

export interface AccentSwatch {
  id: string
  name: string
  /** The colour on dark themes. */
  dark: string
  /** The colour on light themes: darker, so text and fills still read on white. */
  light: string
}

export const ACCENTS: readonly AccentSwatch[] = [
  { id: 'mint', name: 'Mint', dark: '#34d399', light: '#007451' },
  { id: 'sky', name: 'Sky', dark: '#74b6ff', light: '#1266ac' },
  { id: 'violet', name: 'Violet', dark: '#b59aff', light: '#6947ae' },
  { id: 'amber', name: 'Amber', dark: '#f9b765', light: '#915500' },
  { id: 'rose', name: 'Rose', dark: '#ff859c', light: '#ac3452' },
  { id: 'teal', name: 'Teal', dark: '#54d5dc', light: '#00727b' }
]

/** The Ember accent of Settings > Appearance. Kept out of the swatch row; its colours are used as they are, with the label colour chosen for contrast. */
export const EMBER: AccentSwatch = { id: 'ember', name: 'Ember', dark: '#e2713a', light: '#d9622b' }

const MIN_TEXT = 4.5
const DARK_INK = '#07130f'
const LIGHT_INK = '#ffffff'

/** The saved accent id when it names a swatch, otherwise empty (the theme's own accent). */
export function resolveAccentId(value: unknown): string {
  return typeof value === 'string' && ACCENTS.some((accent) => accent.id === value) ? value : ''
}

export const findAccent = (id: string): AccentSwatch | undefined => (id === EMBER.id ? EMBER : ACCENTS.find((accent) => accent.id === id))

const surfacesOf = (theme: Theme): string[] => {
  const { background, sidebar, surface, raised, overlay, well } = theme.app
  return [background, sidebar, surface, raised, overlay, well]
}

const worst = (colour: string, surfaces: readonly string[]): number => Math.min(...surfaces.map((surface) => contrastRatio(colour, surface)))

/** Moves a colour toward white (dark themes) or black (light themes) until it reads at 4.5:1 on every surface. */
function readable(colour: string, kind: ThemeKind, surfaces: readonly string[]): string {
  const toward = kind === 'dark' ? '#ffffff' : '#000000'
  for (let step = 0; step <= 20; step += 1) {
    const candidate = step === 0 ? colour : mix(colour, toward, step * 0.05)
    if (worst(candidate, surfaces) >= MIN_TEXT) return candidate
  }
  return mix(colour, toward, 1)
}

/** The label colour for a fill: whichever of dark and white ink reads better on it. */
export const inkOn = (fill: string): string => (contrastRatio(DARK_INK, fill) >= contrastRatio(LIGHT_INK, fill) ? DARK_INK : LIGHT_INK)

export interface ResolvedAccent {
  accent: string
  onAccent: string
  cursor: string
  selectionBackground: string
}

/** A selection tinted by the accent that the terminal text still reads on. */
function selectionFor(accent: string, term: Theme['term']): string {
  for (let share = 0.32; share > 0.04; share -= 0.04) {
    const candidate = mix(term.background, accent, share)
    if (contrastRatio(term.foreground, candidate) >= MIN_TEXT) return candidate
  }
  return term.selectionBackground
}

export function resolveAccent(theme: Theme, accentId: string): ResolvedAccent | null {
  const swatch = findAccent(accentId)
  if (!swatch) return null
  const base = theme.kind === 'dark' ? swatch.dark : swatch.light
  const accent = swatch.id === EMBER.id ? base : readable(base, theme.kind, surfacesOf(theme))
  // A dark terminal inside a light app (or the reverse) needs its own shade for the cursor.
  const termKind: ThemeKind = luminance(theme.term.background) > 0.4 ? 'light' : 'dark'
  const cursor = readable(termKind === 'dark' ? swatch.dark : swatch.light, termKind, [theme.term.background])
  return { accent, onAccent: inkOn(accent), cursor, selectionBackground: selectionFor(cursor, theme.term) }
}

/** The theme with the chosen accent in every place the app and the terminal draw it; the same theme when none is chosen. */
export function applyAccent(theme: Theme, accentId: string): Theme {
  const resolved = resolveAccent(theme, accentId)
  if (!resolved) return theme
  return {
    ...theme,
    app: { ...theme.app, accent: resolved.accent, onAccent: resolved.onAccent },
    term: { ...theme.term, cursor: resolved.cursor, selectionBackground: resolved.selectionBackground }
  }
}
