import type { ITheme } from '@xterm/xterm'
import { contrastRatio, shadowRgb, withAlpha } from '../shared/contrast'
import { applyAccent } from '../shared/accents'
import { findTheme, type Theme } from '../shared/themes'
import { EDITOR_COLORS } from '../shared/syntaxPalette'
import { needsColours } from '../shared/themeLadder'
import type { ThemeSettings } from '../shared/types'
import type { AccentChoice, Tone } from '../shared/appearance'
import { toneApp, toneTerminalBackground, warmTintKeep } from '../shared/tone'

export interface ThemeBundle {
  theme: Theme
  xterm: ITheme
  hostBackground: string
  imageActive: boolean
  minimumContrastRatio: number
}

type Listener = (bundle: ThemeBundle) => void

const listeners = new Set<Listener>()
let tone: Tone = 'cool'
let accentChoice: AccentChoice = 'emerald'
let current: ThemeBundle = buildBundle({ id: 'grid-dark', image: { enabled: false, path: null, dim: 60, blur: 0 } })
let imageVersion = 0

export function minimumContrastRatioForTheme(theme: Theme): number {
  return theme.kind === 'light' ? 9 : 4.5
}

function foundationTheme(theme: Theme): Theme {
  if (theme.id === 'grid-dark') {
    return {
      ...theme,
      app: { ...theme.app, background: '#121419', sidebar: '#16191f', surface: '#1b1f26', raised: '#20252d', overlay: '#272d37', well: '#0f1115', border: '#343b48', text: '#e8ebf1', muted: '#aab3c3', accent: '#34d399', onAccent: '#04261b', busy: '#ffa54f', idle: '#8c96a8', exited: '#ff8080', danger: '#ff8080', onDanger: '#ffffff' },
      term: { ...theme.term, background: '#0f1115', foreground: '#d9dee8', cursor: '#34d399', cursorAccent: '#0f1115', red: '#ff8f8f', green: '#4ade9f', yellow: '#f5b54a', blue: '#86bdff', white: '#d9dee8', brightBlack: '#8e98aa', brightRed: '#ff8f8f', brightGreen: '#4ade9f', brightYellow: '#f5b54a', brightBlue: '#86bdff' }
    }
  }
  if (theme.id === 'dawsha-daylight' || theme.id === 'dawsha-daylight-dark') {
    return {
      ...theme,
      app: { ...theme.app, background: '#dde2e9', sidebar: '#eaedf2', surface: '#f8f9fb', raised: '#edf0f4', overlay: '#fdfdfe', well: '#f1f4f8', border: '#aeb8c5', text: '#141a22', muted: '#414c5c', accent: '#0b7a52', onAccent: '#ffffff', busy: '#8c4300', idle: '#4a5870', exited: '#a8231b', danger: '#a8231b', onDanger: '#ffffff' },
      term: theme.id === 'dawsha-daylight' ? { ...theme.term, background: '#f1f4f8', foreground: '#1a212b', cursor: '#0b7a52', cursorAccent: '#f1f4f8', red: '#a8231b', green: '#0a6a40', yellow: '#765000', blue: '#1a5cb0', white: '#1a212b', brightBlack: '#1a212b', brightRed: '#a8231b', brightGreen: '#0a6a40', brightYellow: '#765000', brightBlue: '#1a5cb0', brightMagenta: '#7043a0', brightCyan: '#14616d', brightWhite: '#566377' } : theme.term
    }
  }
  return theme
}

const VARIABLES: Record<string, Exclude<keyof Theme['app'], 'faint' | 'done'>> = {
  '--bg': 'background',
  '--canvas': 'background',
  '--sidebar': 'sidebar',
  '--chrome': 'sidebar',
  '--surface': 'surface',
  '--pane': 'surface',
  '--raised': 'raised',
  '--surface-pop': 'overlay',
  '--overlay': 'overlay',
  '--well': 'well',
  '--border': 'border',
  '--text': 'text',
  '--muted': 'muted',
  '--accent': 'accent',
  '--on-accent': 'onAccent',
  '--busy': 'busy',
  '--idle': 'idle',
  '--exited': 'exited',
  '--danger': 'danger',
  '--on-danger': 'onDanger'
}

function toned(theme: Theme, tone: Tone): Theme {
  if (tone === 'cool') return theme
  const keep = warmTintKeep(theme.id)
  const background = toneTerminalBackground(theme.term.background, tone, theme.kind, keep)
  return { ...theme, app: toneApp(theme.app, theme.kind, tone, keep), term: { ...theme.term, background, cursorAccent: background } }
}

function buildBundle(settings: ThemeSettings): ThemeBundle {
  const theme = applyAccent(toned(foundationTheme(findTheme(settings.id)), tone), accentChoice === 'ember' ? 'ember' : settings.accent ?? '')
  const { image } = settings
  const imageActive = image.enabled && image.path !== null
  const background = imageActive ? withAlpha(theme.term.background, image.dim / 100) : theme.term.background
  return {
    theme,
    xterm: { ...theme.term, background },
    hostBackground: imageActive ? 'transparent' : theme.term.background,
    imageActive,
    minimumContrastRatio: minimumContrastRatioForTheme(theme)
  }
}

function applyCss(bundle: ThemeBundle, settings: ThemeSettings): void {
  const root = document.documentElement
  for (const [variable, key] of Object.entries(VARIABLES)) {
    root.style.setProperty(variable, bundle.theme.app[key])
  }
  for (const [variable, value] of [['--faint', bundle.theme.app.faint], ['--done', bundle.theme.app.done]] as const) {
    if (value !== undefined) root.style.setProperty(variable, value)
    else root.style.removeProperty(variable)
  }
  const light = bundle.theme.kind === 'light'
  const app = bundle.theme.app
  const needs = needsColours(bundle.theme.kind)
  const text2 = [app.background, app.sidebar, app.surface, app.raised, app.overlay].every((surface) => contrastRatio(app.muted, surface) >= 4.5) ? app.muted : app.text
  const semantic: Record<string, string> = {
    '--text-2': text2,
    '--text-3': text2,
    '--line': `color-mix(in srgb, ${app.border} ${light ? '75%' : '82%'}, transparent)`,
    '--line-strong': `color-mix(in srgb, ${app.border} ${light ? '100%' : '100%'}, transparent)`,
    '--focus': light ? app.accent : `color-mix(in srgb, ${app.accent} 72%, white)`,
    '--st-working': light ? '#1a5cb0' : '#72b4ff',
    '--st-needs': needs.text,
    '--st-done': app.done ?? app.accent,
    '--st-idle': app.muted,
    '--st-error': app.danger,
    '--on-needs-fill': '#111827',
    '--ag-claude-bg': light ? '#b94b25' : '#d97757',
    '--ag-claude-fg': light ? '#ffffff' : '#1d0f09',
    '--ag-codex-bg': light ? '#2b3340' : '#cfd5e1',
    '--ag-codex-fg': light ? '#f1f3f7' : '#11151c',
    '--accent-ink': light ? `color-mix(in srgb, ${app.accent} 86%, black)` : `color-mix(in srgb, ${app.accent} 84%, white)`,
    '--danger-fill': app.danger,
    '--on-danger-fill': app.onDanger,
    '--scrim': light ? 'rgb(21 27 35 / .38)' : 'rgb(5 7 10 / .62)',
    '--e3': `0 24px 64px rgb(var(--shadow-rgb) / .46), 0 0 0 1px var(--line-strong)`
  }
  for (const [variable, value] of Object.entries(semantic)) root.style.setProperty(variable, value)
  const term = bundle.theme.term
  root.style.setProperty('--fam-opus', term.magenta)
  root.style.setProperty('--fam-sonnet', term.cyan)
  root.style.setProperty('--fam-haiku', term.blue)
  root.style.setProperty('--fam-fable', bundle.theme.kind === 'dark' ? term.brightWhite : term.foreground)
  root.style.setProperty('--shadow-rgb', shadowRgb(bundle.theme.app.background, bundle.theme.app.text, bundle.theme.kind))
  root.style.setProperty('--needs-ring', needs.fill)
  root.style.setProperty('--needs', needs.text)
  root.style.setProperty('--needs-ink', needs.text)
  root.style.setProperty('--editor-bg', EDITOR_COLORS[bundle.theme.kind].background)
  root.dataset.theme = bundle.theme.id
  root.dataset.kind = bundle.theme.kind
  root.dataset.accent = accentChoice
  root.style.setProperty('--term-bg', term.background)
  root.classList.toggle('has-image', bundle.imageActive)
  root.style.setProperty('--image-blur', `${settings.image.blur}px`)
  const url = bundle.imageActive ? `url("dawsha-image://current/?v=${imageVersion}")` : 'none'
  root.style.setProperty('--image-url', url)
}

export function applyTheme(settings: ThemeSettings, imageChanged = false): ThemeBundle {
  if (imageChanged) imageVersion += 1
  current = buildBundle(settings)
  applyCss(current, settings)
  for (const listener of listeners) listener(current)
  return current
}

/** Switches the surface tone and repaints at once; the theme and its accent are untouched. */
export function setTone(next: Tone, settings?: ThemeSettings): void {
  if (next === tone && !settings) return
  tone = next
  if (settings) applyTheme(settings)
}

/** Switches Emerald/Ember and repaints at once, over whatever theme is on. */
export function setAccentChoice(next: AccentChoice, settings?: ThemeSettings): void {
  if (next === accentChoice && !settings) return
  accentChoice = next
  if (settings) applyTheme(settings)
}

export const currentAccentChoice = (): AccentChoice => accentChoice

export const currentTone = (): Tone => tone

export const currentBundle = (): ThemeBundle => current

export function onThemeChange(listener: Listener): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}
