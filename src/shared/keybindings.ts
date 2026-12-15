import { formatShortcut, parseShortcut, type KeyBinding } from './shortcuts'

/** Your own keys by command id. An empty text means the command has no shortcut; no entry keeps the default. */
export type KeybindingOverrides = Record<string, string>

const MAX_OVERRIDES = 400
const MAX_ID_LENGTH = 120
const MODIFIER_KEYS = new Set(['Control', 'Shift', 'Alt', 'Meta', 'AltGraph', 'OS', 'CapsLock'])

export interface RecordEvent {
  key: string
  code?: string
  ctrlKey: boolean
  shiftKey: boolean
  altKey: boolean
  metaKey: boolean
}

export type Recorded = { type: 'waiting' } | { type: 'cancel' } | { type: 'invalid'; reason: string } | { type: 'binding'; binding: KeyBinding }

const isMac = (platform: string): boolean => platform.toLowerCase().includes('mac') || platform === 'darwin'

/** The saved form of a binding. "Ctrl" always means the primary key (Cmd on a Mac), so a saved file travels between systems. */
export function serializeShortcut(binding: KeyBinding): string {
  const key = binding.key.length === 1 ? binding.key.toUpperCase() : binding.key
  return [binding.ctrl && 'Ctrl', binding.shift && 'Shift', binding.alt && 'Alt', key].filter(Boolean).join('+')
}

export const signature = (binding: KeyBinding): string => `${binding.ctrl ? 'c' : ''}${binding.shift ? 's' : ''}${binding.alt ? 'a' : ''}|${binding.key.toLowerCase()}`

export function sanitizeKeybindings(raw: unknown): KeybindingOverrides {
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) return {}
  const out: KeybindingOverrides = {}
  for (const [id, value] of Object.entries(raw)) {
    if (Object.keys(out).length >= MAX_OVERRIDES) break
    if (id === '' || id.length > MAX_ID_LENGTH || typeof value !== 'string') continue
    if (value.trim() === '') {
      out[id] = ''
      continue
    }
    const binding = parseShortcut(value)
    if (binding) out[id] = serializeShortcut(binding)
  }
  return out
}

/** What one key press means while a shortcut is being recorded. Modifiers alone keep waiting; Esc cancels. */
export function recordCombo(event: RecordEvent, platform: string): Recorded {
  if (MODIFIER_KEYS.has(event.key)) return { type: 'waiting' }
  const bare = !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey
  if (event.key === 'Escape' && bare) return { type: 'cancel' }
  const mac = isMac(platform)
  // On a Mac the primary key is Cmd; a lone Control press is not a shortcut Dawsha can match.
  const primary = mac ? event.metaKey : event.ctrlKey
  if (mac ? event.ctrlKey : event.metaKey) return { type: 'invalid', reason: mac ? 'Use Cmd or Option with a key.' : 'Use Ctrl or Alt with a key.' }
  if (!primary && !event.altKey) return { type: 'invalid', reason: mac ? 'Use Cmd or Option with a key.' : 'Use Ctrl or Alt with a key.' }
  const key = event.key === ' ' ? 'Space' : event.key
  const parsed = parseShortcut(`Ctrl+${key.length === 1 && key === '+' ? '' : key}`)
  const fromCode = event.altKey && event.code ? /^(?:Key([A-Z])|Digit([0-9]))$/.exec(event.code) : null
  const name = parsed?.key ?? (fromCode ? (fromCode[1] ?? fromCode[2]).toLowerCase() : null)
  if (!name) return { type: 'invalid', reason: 'That key cannot be used. Try a letter, a number, an arrow or an F key.' }
  return { type: 'binding', binding: { key: name, ctrl: primary, shift: event.shiftKey, alt: event.altKey } }
}

/** The keys a command answers to now: the user's own, none when removed, or the defaults. */
export function effectiveKeys(defaults: readonly KeyBinding[] | undefined, override: string | undefined): KeyBinding[] {
  if (override === undefined) return [...(defaults ?? [])]
  const binding = override === '' ? null : parseShortcut(override)
  return binding ? [binding] : []
}

export const isOverridden = (overrides: KeybindingOverrides, id: string): boolean => Object.prototype.hasOwnProperty.call(overrides, id)

export function withOverride(overrides: KeybindingOverrides, id: string, shortcut: string): KeybindingOverrides {
  return { ...overrides, [id]: shortcut }
}

export function withoutOverride(overrides: KeybindingOverrides, id: string): KeybindingOverrides {
  const { [id]: _removed, ...rest } = overrides
  return rest
}

/** The saved text for a command's key, or the default when the key is the one it already has. */
export function overrideFor(defaults: readonly KeyBinding[] | undefined, binding: KeyBinding): string | null {
  const first = defaults?.[0]
  return first && defaults?.length === 1 && signature(first) === signature(binding) ? null : serializeShortcut(binding)
}

export interface BindingOwner {
  id: string
  title: string
  keys: readonly KeyBinding[]
  scope?: string
  /** The keys only count in some places; they can share a key with a command that has no such limit. */
  keyWhen?: boolean
}

export interface ReservedKey {
  title: string
  keys: readonly KeyBinding[]
}

export type Conflict = { type: 'command'; id: string; title: string } | { type: 'reserved'; title: string }

const sharesPlace = (a: BindingOwner, b: BindingOwner): boolean => (!a.scope || !b.scope || a.scope === b.scope) && !!a.keyWhen === !!b.keyWhen

/** Everything that already answers to `candidate`: other commands first, then keys Dawsha keeps for itself. */
export function findConflicts(candidate: KeyBinding, owner: BindingOwner, others: readonly BindingOwner[], reserved: readonly ReservedKey[]): Conflict[] {
  const wanted = signature(candidate)
  const commands: Conflict[] = others
    .filter((other) => other.id !== owner.id && sharesPlace(owner, other) && other.keys.some((key) => signature(key) === wanted))
    .map((other) => ({ type: 'command', id: other.id, title: other.title }))
  const fixed: Conflict[] = reserved.filter((item) => item.keys.some((key) => signature(key) === wanted)).map((item) => ({ type: 'reserved', title: item.title }))
  return [...fixed, ...commands]
}

export function conflictText(conflicts: readonly Conflict[], binding: KeyBinding, platform: string): string {
  const names = conflicts.map((conflict) => conflict.title)
  return `${formatShortcut(binding, platform)} is already used by ${names.join(' and ')}.`
}

const key = (name: string, extra: Partial<KeyBinding> = {}): KeyBinding => ({ key: name, ctrl: true, shift: false, alt: false, ...extra })

/** Keys the app handles itself, before any command: they cannot be given to another command. */
export function reservedKeys(paletteShortcut: string): ReservedKey[] {
  const palette = parseShortcut(paletteShortcut)
  return [
    ...(palette ? [{ title: 'Open the command palette', keys: [palette] }] : []),
    { title: 'Open the command palette', keys: [key('p', { shift: true })] },
    { title: 'Zoom the pane text', keys: [key('='), key('+'), key('-'), key('0')] },
    { title: 'Show or hide the shell drawer', keys: [key('`')] },
    { title: 'Project command history in a shell', keys: [key('r', { alt: true })] },
    { title: 'Search all sessions or the terminal', keys: [key('f', { shift: true })] },
    { title: 'Next or previous terminal tab', keys: [key('PageDown'), key('PageUp')] }
  ]
}
