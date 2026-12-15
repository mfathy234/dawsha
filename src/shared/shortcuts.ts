export interface KeyBinding {
  key: string
  ctrl: boolean
  shift: boolean
  alt: boolean
  /** Use the physical Control key, including on macOS. */
  physicalCtrl?: boolean
}

export interface KeyEventLike {
  key: string
  code?: string
  ctrlKey: boolean
  shiftKey: boolean
  altKey: boolean
  metaKey: boolean
}

const NAMED_KEYS = ['Enter', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Tab', 'Space', 'Home', 'End']
const FUNCTION_KEY = /^F([1-9]|1[0-2])$/i
const runtimePlatform = (): string => typeof navigator === 'undefined' ? '' : navigator.platform
const isMac = (platform = runtimePlatform()): boolean => platform.toLowerCase().includes('mac') || platform === 'darwin'

/** What a US keyboard reports for a punctuation key while Shift is held, so Ctrl+Shift+. still matches '.'. */
const SHIFTED: Readonly<Record<string, string>> = { _: '-', '>': '.' }

function normalizeKey(raw: string): string | null {
  if (raw.length === 1) return /[a-z0-9.,/;'`=\-[\]\\]/i.test(raw) ? raw.toLowerCase() : null
  const named = NAMED_KEYS.find((name) => name.toLowerCase() === raw.toLowerCase())
  if (named) return named
  return FUNCTION_KEY.test(raw) ? raw.toUpperCase() : null
}

export function parseShortcut(text: string): KeyBinding | null {
  const parts = text.split('+').map((part) => part.trim())
  const rawKey = parts.pop()
  if (!rawKey) return null
  const binding: KeyBinding = { key: '', ctrl: false, shift: false, alt: false }
  for (const part of parts) {
    const word = part.toLowerCase()
    if (word === 'ctrl' || word === 'control' || word === 'cmd' || word === 'command' || word === 'meta') binding.ctrl = true
    else if (word === 'shift') binding.shift = true
    else if (word === 'alt') binding.alt = true
    else return null
  }
  const key = normalizeKey(rawKey)
  if (!key || (!binding.ctrl && !binding.alt)) return null
  return { ...binding, key }
}

export function formatShortcut(binding: KeyBinding, platform = runtimePlatform()): string {
  const key = binding.key.length === 1 ? binding.key.toUpperCase() : binding.key
  return [binding.ctrl && (isMac(platform) && !binding.physicalCtrl ? 'Cmd' : 'Ctrl'), binding.shift && 'Shift', binding.alt && 'Alt', key].filter(Boolean).join('+')
}

/** The key a press stands for. Shift+_ is the "-" key; Option on a Mac types symbols, so a letter or digit key is read from its physical code. */
export function eventKeyName(event: KeyEventLike): string {
  if (event.key === ' ') return 'Space'
  if (event.shiftKey && SHIFTED[event.key]) return SHIFTED[event.key]
  if (event.altKey && event.code && event.key.length === 1 && !/^[a-z0-9]$/i.test(event.key)) {
    const physical = /^(?:Key([A-Z])|Digit([0-9]))$/.exec(event.code)
    if (physical) return (physical[1] ?? physical[2]).toLowerCase()
  }
  return event.key.length === 1 ? event.key.toLowerCase() : event.key
}

/** Keys that index a binding or a press; the same text for both, so one Map lookup finds the commands to check. */
export const chordKey = (ctrl: boolean, shift: boolean, alt: boolean, key: string, physical = false): string =>
  `${physical ? 'p' : ''}${ctrl ? 'c' : ''}${shift ? 's' : ''}${alt ? 'a' : ''}|${key.toLowerCase()}`

export const bindingChord = (binding: KeyBinding, platform = runtimePlatform()): string => chordKey(binding.ctrl, binding.shift, binding.alt, binding.key, binding.physicalCtrl === true && isMac(platform))

/** The chords a press could be: the primary one, and on a Mac also the physical Control one. */
export function eventChords(event: KeyEventLike, platform = runtimePlatform()): string[] {
  const key = eventKeyName(event)
  if (!isMac(platform)) return [chordKey(event.ctrlKey && !event.metaKey, event.shiftKey, event.altKey, key)]
  return [chordKey(event.metaKey && !event.ctrlKey, event.shiftKey, event.altKey, key), chordKey(event.ctrlKey && !event.metaKey, event.shiftKey, event.altKey, key, true)]
}

export function matchesBinding(event: KeyEventLike, binding: KeyBinding, platform = runtimePlatform()): boolean {
  const mac = isMac(platform) && !binding.physicalCtrl
  const primary = mac ? event.metaKey : event.ctrlKey
  if (primary !== binding.ctrl || (mac ? event.ctrlKey : event.metaKey) || event.shiftKey !== binding.shift || event.altKey !== binding.alt) return false
  const pressed = eventKeyName(event)
  return binding.key.length === 1 ? pressed.toLowerCase() === binding.key : pressed === binding.key
}

export function primaryModifierPressed(event: Pick<KeyEventLike, 'ctrlKey' | 'metaKey'>, platform = runtimePlatform()): boolean {
  return isMac(platform) ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey
}

export const bind = (text: string): KeyBinding => {
  const binding = parseShortcut(text)
  if (!binding) throw new Error(`Invalid shortcut: ${text}`)
  return binding
}
