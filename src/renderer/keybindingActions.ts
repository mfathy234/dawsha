import { overrideFor, serializeShortcut, withOverride, withoutOverride, type KeybindingOverrides } from '../shared/keybindings'
import type { KeyBinding } from '../shared/shortcuts'
import { setKeyOverrides } from './commands/registry'
import { saveSettings } from './actions'
import { store } from './state'

function commit(keybindings: KeybindingOverrides): void {
  store.set((state) => ({ ...state, settings: { ...state.settings, keybindings } }))
  setKeyOverrides(keybindings)
  void saveSettings({ keybindings })
}

/** Gives a command the recorded key. A key equal to the command's own default just clears the override. */
export function setKeybinding(id: string, defaults: readonly KeyBinding[] | undefined, binding: KeyBinding): void {
  const saved = overrideFor(defaults, binding)
  const current = store.state.settings.keybindings
  commit(saved === null ? withoutOverride(current, id) : withOverride(current, id, saved))
}

/** Removes a command's key altogether. */
export const clearKeybinding = (id: string): void => commit(withOverride(store.state.settings.keybindings, id, ''))

export const resetKeybinding = (id: string): void => commit(withoutOverride(store.state.settings.keybindings, id))

export const resetAllKeybindings = (): void => commit({})

export const bindingText = serializeShortcut

/** Applies the saved keys now, and again whenever Settings or an import changes them. */
export function installKeybindings(): void {
  setKeyOverrides(store.state.settings.keybindings)
  store.subscribe((state) => setKeyOverrides(state.settings.keybindings))
}
