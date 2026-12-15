import type { KeyBinding, KeyEventLike } from '../../shared/shortcuts'
import { bindingChord, eventChords, formatShortcut, matchesBinding } from '../../shared/shortcuts'
import { effectiveKeys, isOverridden, type KeybindingOverrides } from '../../shared/keybindings'
import type { PaletteItem } from '../../shared/palette'
import type { AgentKind } from '../../shared/types'
import type { AppState } from '../state'

export interface Command extends PaletteItem {
  shortcut?: string
  keys?: KeyBinding[]
  scope?: 'grid'
  hint?: string
  mark?: AgentKind
  enabled?: (state: AppState) => boolean
  /** The keys only count when this says so (a key that means something else outside a terminal); the palette entry stays. */
  keyWhen?: () => boolean
  run(): void | Promise<void>
}

type Provider = (state: AppState) => Command[]

const statics = new Map<string, Command>()
const providers: Provider[] = []
let overrides: KeybindingOverrides = {}
let index: { state: AppState; version: number; chords: Map<string, Command[]> } | null = null
let version = 0

export function registerCommands(...commands: Command[]): void {
  for (const command of commands) statics.set(command.id, command)
  version += 1
}

export function registerProvider(provider: Provider): void {
  providers.push(provider)
  version += 1
}

/** The user's own keys; a command with an entry answers to that key alone (an empty entry means no key). */
export function setKeyOverrides(next: KeybindingOverrides): void {
  if (next === overrides) return
  overrides = next
  version += 1
}

function withOverride(command: Command): Command {
  if (!isOverridden(overrides, command.id)) return command
  const keys = effectiveKeys(command.keys, overrides[command.id])
  const { shortcut: _default, ...rest } = command
  return { ...rest, keys, ...(keys[0] ? { shortcut: formatShortcut(keys[0]) } : {}) }
}

// Every command, also those that are not usable right now: the shortcuts sheet is a reference.
export function listAllCommands(state: AppState): Command[] {
  return [...statics.values(), ...providers.flatMap((provider) => provider(state))].map(withOverride)
}

/** Commands with their own default keys, ignoring what the user changed. */
export const listRawCommands = (state: AppState): Command[] => [...statics.values(), ...providers.flatMap((provider) => provider(state))]

/** The commands that exist whatever the state, for the Settings list of shortcuts. */
export const listStaticCommands = (): Command[] => [...statics.values()].map(withOverride)

export function listCommands(state: AppState): Command[] {
  return listAllCommands(state).filter((command) => command.enabled?.(state) !== false)
}

export const shortcutFor = (id: string): string | undefined => {
  const command = statics.get(id)
  return command ? withOverride(command).shortcut : undefined
}

export function findCommand(state: AppState, id: string): Command | undefined {
  return listCommands(state).find((command) => command.id === id)
}

/** chord -> commands that have it; rebuilt only when the state, the registry or the bindings change, so a keystroke is one lookup. */
function chordIndex(state: AppState): Map<string, Command[]> {
  if (index && index.state === state && index.version === version) return index.chords
  const chords = new Map<string, Command[]>()
  for (const command of listAllCommands(state)) {
    for (const binding of command.keys ?? []) {
      const chord = bindingChord(binding)
      chords.set(chord, [...(chords.get(chord) ?? []), command])
    }
  }
  index = { state, version, chords }
  return chords
}

export function commandForEvent(event: KeyEventLike, state: AppState): Command | null {
  const chords = chordIndex(state)
  const gridView = state.view === 'grid'
  const matching = eventChords(event)
    .flatMap((chord) => chords.get(chord) ?? [])
    .filter((command) => (command.scope !== 'grid' || gridView) && command.enabled?.(state) !== false && (command.keys ?? []).some((binding) => matchesBinding(event, binding)))
  // A key that only counts in some places (inside a terminal) wins there over the same key meaning something else.
  return matching.find((command) => command.keyWhen?.() === true) ?? matching.find((command) => command.keyWhen === undefined) ?? null
}
