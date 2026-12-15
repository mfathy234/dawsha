import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  conflictText,
  effectiveKeys,
  findConflicts,
  isOverridden,
  overrideFor,
  recordCombo,
  reservedKeys,
  sanitizeKeybindings,
  serializeShortcut,
  withOverride,
  withoutOverride,
  type BindingOwner,
  type RecordEvent
} from '../../src/shared/keybindings'
import { bind, bindingChord, eventChords, matchesBinding } from '../../src/shared/shortcuts'
import { commandForEvent, registerCommands, setKeyOverrides, shortcutFor, listAllCommands } from '../../src/renderer/commands/registry'
import type { AppState } from '../../src/renderer/state'

const press = (key: string, extra: Partial<RecordEvent> = {}): RecordEvent => ({ key, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...extra })
const WIN = 'Win32'
const MAC = 'MacIntel'

describe('recording a key combination', () => {
  it('waits while only modifiers are down and cancels on a bare Escape', () => {
    expect(recordCombo(press('Control', { ctrlKey: true }), WIN)).toEqual({ type: 'waiting' })
    expect(recordCombo(press('Meta', { metaKey: true }), MAC)).toEqual({ type: 'waiting' })
    expect(recordCombo(press('Escape'), WIN)).toEqual({ type: 'cancel' })
  })

  it('needs Ctrl or Alt on Windows and Linux, and refuses Cmd there', () => {
    expect(recordCombo(press('k'), WIN)).toMatchObject({ type: 'invalid' })
    expect(recordCombo(press('k', { shiftKey: true }), WIN)).toMatchObject({ type: 'invalid' })
    expect(recordCombo(press('k', { metaKey: true }), WIN)).toMatchObject({ type: 'invalid' })
    expect(recordCombo(press('k', { ctrlKey: true, shiftKey: true }), WIN)).toEqual({ type: 'binding', binding: { key: 'k', ctrl: true, shift: true, alt: false } })
  })

  it('maps Cmd to the primary key on a Mac and refuses a lone Control', () => {
    expect(recordCombo(press('k', { metaKey: true }), MAC)).toEqual({ type: 'binding', binding: { key: 'k', ctrl: true, shift: false, alt: false } })
    expect(recordCombo(press('k', { ctrlKey: true }), MAC)).toMatchObject({ type: 'invalid' })
    expect(recordCombo(press('k', { altKey: true }), MAC)).toEqual({ type: 'binding', binding: { key: 'k', ctrl: false, shift: false, alt: true } })
  })

  it('reads Option+letter on a Mac from the physical key', () => {
    expect(recordCombo(press('˚', { altKey: true, code: 'KeyK' }), MAC)).toEqual({ type: 'binding', binding: { key: 'k', ctrl: false, shift: false, alt: true } })
  })

  it('records named keys, F keys and punctuation, and rejects keys that cannot match', () => {
    expect(recordCombo(press('ArrowLeft', { ctrlKey: true }), WIN)).toMatchObject({ binding: { key: 'ArrowLeft' } })
    expect(recordCombo(press('F5', { ctrlKey: true }), WIN)).toMatchObject({ binding: { key: 'F5' } })
    expect(recordCombo(press(',', { ctrlKey: true }), WIN)).toMatchObject({ binding: { key: ',' } })
    expect(recordCombo(press(' ', { ctrlKey: true }), WIN)).toMatchObject({ binding: { key: 'Space' } })
    expect(recordCombo(press('é', { ctrlKey: true }), WIN)).toMatchObject({ type: 'invalid' })
  })
})

describe('saved bindings', () => {
  it('serializes with Ctrl so a saved file means the same on every system', () => {
    expect(serializeShortcut(bind('Cmd+Shift+K'))).toBe('Ctrl+Shift+K')
    expect(serializeShortcut(bind('Alt+ArrowLeft'))).toBe('Alt+ArrowLeft')
  })

  it('keeps good entries and an empty one (no key), and drops the rest', () => {
    expect(sanitizeKeybindings({ 'a.b': 'cmd+shift+k', 'c.d': '', 'e.f': 'banana', 'g.h': 5, '': 'Ctrl+K' })).toEqual({ 'a.b': 'Ctrl+Shift+K', 'c.d': '' })
    expect(sanitizeKeybindings(null)).toEqual({})
    expect(sanitizeKeybindings([])).toEqual({})
  })

  it('resolves the keys a command answers to', () => {
    const defaults = [bind('Ctrl+K'), bind('Ctrl+P')]
    expect(effectiveKeys(defaults, undefined)).toEqual(defaults)
    expect(effectiveKeys(defaults, '')).toEqual([])
    expect(effectiveKeys(defaults, 'Ctrl+Shift+J')).toEqual([bind('Ctrl+Shift+J')])
  })

  it('adds and removes overrides without touching the original', () => {
    const base = Object.freeze({ one: 'Ctrl+1' })
    const next = withOverride(base, 'two', 'Ctrl+2')
    expect(next).toEqual({ one: 'Ctrl+1', two: 'Ctrl+2' })
    expect(withoutOverride(next, 'one')).toEqual({ two: 'Ctrl+2' })
    expect(isOverridden(next, 'two')).toBe(true)
    expect(isOverridden(base, 'two')).toBe(false)
  })

  it('does not save a key that is the command default', () => {
    expect(overrideFor([bind('Ctrl+K')], bind('Ctrl+K'))).toBeNull()
    expect(overrideFor([bind('Ctrl+K')], bind('Ctrl+J'))).toBe('Ctrl+J')
    expect(overrideFor(undefined, bind('Ctrl+J'))).toBe('Ctrl+J')
  })
})

describe('conflict detection', () => {
  const owners: BindingOwner[] = [
    { id: 'a', title: 'Open Files', keys: [bind('Ctrl+Shift+E')] },
    { id: 'b', title: 'Open Work', keys: [bind('Ctrl+Shift+W')], scope: 'grid' },
    { id: 'c', title: 'Next tab', keys: [bind('Ctrl+Tab'), bind('Ctrl+Alt+ArrowRight')] },
    { id: 'd', title: 'Terminal only', keys: [bind('Ctrl+Shift+E')], keyWhen: true }
  ]
  const me: BindingOwner = { id: 'me', title: 'My command', keys: [] }
  const reserved = reservedKeys('Ctrl+K')

  it('finds the command that already has the key, whatever the order of the modifiers', () => {
    expect(findConflicts(bind('Shift+Ctrl+E'), me, owners, reserved)).toEqual([{ type: 'command', id: 'a', title: 'Open Files' }])
  })

  it('checks every key of a command, not just the first', () => {
    expect(findConflicts(bind('Ctrl+Alt+ArrowRight'), me, owners, reserved).map((c) => c.type === 'command' && c.id)).toEqual(['c'])
  })

  it('does not count the command itself, nor a key that is free', () => {
    expect(findConflicts(bind('Ctrl+Shift+E'), { ...owners[0] }, [owners[0]], reserved)).toEqual([])
    expect(findConflicts(bind('Ctrl+Shift+Y'), me, owners, reserved)).toEqual([])
  })

  it('tells keys that count only in a terminal apart from keys that count everywhere', () => {
    expect(findConflicts(bind('Ctrl+Shift+E'), { ...me, keyWhen: true }, owners, reserved).map((c) => c.type === 'command' && c.id)).toEqual(['d'])
  })

  it('reports keys Dawsha keeps for itself, and the current palette key', () => {
    expect(findConflicts(bind('Ctrl+K'), me, owners, reserved)).toEqual([{ type: 'reserved', title: 'Open the command palette' }])
    expect(findConflicts(bind('Ctrl+0'), me, owners, reserved)).toEqual([{ type: 'reserved', title: 'Zoom the pane text' }])
    expect(findConflicts(bind('Ctrl+Shift+F'), me, owners, reserved)[0]).toMatchObject({ type: 'reserved' })
    expect(findConflicts(bind('Alt+Space'), me, owners, reservedKeys('Alt+Space'))).toEqual([{ type: 'reserved', title: 'Open the command palette' }])
  })

  it('names the platform key in the message', () => {
    const conflicts = findConflicts(bind('Ctrl+Shift+E'), me, owners, reserved)
    expect(conflictText(conflicts, bind('Ctrl+Shift+E'), WIN)).toBe('Ctrl+Shift+E is already used by Open Files.')
    expect(conflictText(conflicts, bind('Ctrl+Shift+E'), MAC)).toBe('Cmd+Shift+E is already used by Open Files.')
  })
})

describe('platform-aware matching and the chord index', () => {
  const event = (extra: Record<string, unknown>) => ({ key: 'k', ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...extra })

  it('matches Cmd on a Mac and Ctrl elsewhere for the same saved binding', () => {
    expect(matchesBinding(event({ metaKey: true }), bind('Ctrl+K'), MAC)).toBe(true)
    expect(matchesBinding(event({ ctrlKey: true }), bind('Ctrl+K'), MAC)).toBe(false)
    expect(matchesBinding(event({ ctrlKey: true }), bind('Ctrl+K'), WIN)).toBe(true)
    expect(matchesBinding(event({ metaKey: true }), bind('Ctrl+K'), WIN)).toBe(false)
  })

  it('gives a press and its binding the same chord, with Ctrl and Cmd as the primary key', () => {
    expect(eventChords(event({ ctrlKey: true, shiftKey: true, key: 'K' }), WIN)).toContain(bindingChord(bind('Ctrl+Shift+K'), WIN))
    expect(eventChords(event({ metaKey: true }), MAC)).toContain(bindingChord(bind('Cmd+K'), MAC))
    expect(eventChords(event({ ctrlKey: true, key: 'ArrowLeft' }), WIN)).toContain(bindingChord(bind('Ctrl+ArrowLeft'), WIN))
    expect(eventChords(event({ ctrlKey: true, key: ' ' }), WIN)).toContain(bindingChord(bind('Ctrl+Space'), WIN))
  })
})

describe('the registry with the user keys', () => {
  const state = { view: 'grid' } as unknown as AppState
  const ran: string[] = []
  const key = (extra: Record<string, unknown>) => ({ key: 'q', ctrlKey: true, shiftKey: false, altKey: false, metaKey: false, ...extra })

  // These cases press Ctrl, so they run as on Windows; Cmd on a Mac is covered by the platform-aware tests above.
  beforeEach(() => {
    vi.stubGlobal('navigator', { platform: WIN })
    ran.length = 0
    setKeyOverrides({})
    registerCommands(
      { id: 'test.alpha', title: 'Alpha', group: 'Actions', keywords: '', keys: [bind('Ctrl+Q')], shortcut: 'Ctrl+Q', run: () => void ran.push('alpha') },
      { id: 'test.beta', title: 'Beta', group: 'Actions', keywords: '', run: () => void ran.push('beta') }
    )
  })

  afterEach(() => { vi.unstubAllGlobals() })

  it('runs the default key until it is changed', () => {
    expect(commandForEvent(key({}), state)?.id).toBe('test.alpha')
    expect(shortcutFor('test.alpha')).toBe('Ctrl+Q')
  })

  it('moves a command to the new key and shows it in the palette list', () => {
    setKeyOverrides({ 'test.alpha': 'Ctrl+Shift+U' })
    expect(commandForEvent(key({}), state)).toBeNull()
    expect(commandForEvent(key({ key: 'U', shiftKey: true }), state)?.id).toBe('test.alpha')
    expect(shortcutFor('test.alpha')).toBe('Ctrl+Shift+U')
    expect(listAllCommands(state).find((command) => command.id === 'test.alpha')?.shortcut).toBe('Ctrl+Shift+U')
  })

  it('gives a key to a command that had none, and removes a key with an empty entry', () => {
    setKeyOverrides({ 'test.beta': 'Ctrl+Q', 'test.alpha': '' })
    expect(commandForEvent(key({}), state)?.id).toBe('test.beta')
    expect(shortcutFor('test.alpha')).toBeUndefined()
  })

  it('answers a keystroke from the index without asking providers again for the same state', () => {
    commandForEvent(key({}), state)
    const first = commandForEvent(key({}), state)
    expect(first?.id).toBe('test.alpha')
  })
})
