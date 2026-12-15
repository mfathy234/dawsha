import { DEFAULT_PALETTE_SHORTCUT } from '../../shared/settingsSchema'
import { conflictText, findConflicts, isOverridden, recordCombo, reservedKeys, type BindingOwner, type Conflict } from '../../shared/keybindings'
import { filterSheet, sheetGroupFor } from '../../shared/shortcutSheet'
import { formatShortcut, parseShortcut, type KeyBinding } from '../../shared/shortcuts'
import { clearKeybinding, resetAllKeybindings, resetKeybinding, setKeybinding } from '../keybindingActions'
import { listAllCommands, listRawCommands, listStaticCommands, type Command } from '../commands/registry'
import { setPaletteShortcut } from '../actions'
import { setShortcutRecording } from '../shortcutRecorder'
import { h } from '../dom'
import type { AppState } from '../state'
import { store } from '../state'
import { confirmDialog } from './dialogs'
import { keycaps } from './keycaps'
import './shortcutSettings.css'

const PALETTE_ID = 'app.palette-shortcut'
const platform = (): string => navigator.platform

interface Row {
  id: string
  title: string
  group: string
  keys: KeyBinding[]
  defaults: KeyBinding[]
  overridden: boolean
  owner: BindingOwner
}

interface Pending {
  id: string
  binding: KeyBinding
  conflicts: Conflict[]
}

/** One row for each command that has a key or can be given one, in the order the sheet groups them. */
export function shortcutRows(state: AppState): Row[] {
  const { keybindings, paletteShortcut } = state.settings
  const raw = new Map(listRawCommands(state).map((command) => [command.id, command]))
  const current = new Map([...listStaticCommands(), ...listAllCommands(state)].map((command) => [command.id, command]))
  const rows: Row[] = []
  for (const [id, command] of current) {
    const defaults = raw.get(id)?.keys ?? []
    if (!command.title || (defaults.length === 0 && !isOverridden(keybindings, id) && !listStaticCommands().some((item) => item.id === id))) continue
    rows.push(toRow(command, defaults, isOverridden(keybindings, id)))
  }
  const palette = parseShortcut(paletteShortcut)
  const paletteDefault = parseShortcut(DEFAULT_PALETTE_SHORTCUT)!
  const paletteRow: Row = {
    id: PALETTE_ID, title: 'Open the command palette', group: 'General', keys: palette ? [palette] : [], defaults: [paletteDefault],
    overridden: paletteShortcut !== DEFAULT_PALETTE_SHORTCUT, owner: { id: PALETTE_ID, title: 'Open the command palette', keys: palette ? [palette] : [] }
  }
  const order = ['General', 'Sessions', 'Panes', 'Terminal', 'Views']
  return [paletteRow, ...rows].sort((a, b) => order.indexOf(a.group) - order.indexOf(b.group) || Number(b.keys.length > 0) - Number(a.keys.length > 0) || a.title.localeCompare(b.title))
}

function toRow(command: Command, defaults: KeyBinding[], overridden: boolean): Row {
  const keys = command.keys ?? []
  return { id: command.id, title: command.title, group: sheetGroupFor(command.id), keys, defaults, overridden, owner: { id: command.id, title: command.title, keys, ...(command.scope ? { scope: command.scope } : {}), ...(command.keyWhen ? { keyWhen: true } : {}) } }
}

export class ShortcutSettings {
  private query = ''
  private recording: string | null = null
  private pending: Pending | null = null
  private notice: { id: string; text: string } | null = null
  private host: HTMLElement | null = null

  rows(state: AppState): HTMLElement[] {
    const list = h('div', { class: 'shortcut-list', id: 'shortcut-list' })
    const search = h('input', { class: 'text-input shortcut-search', type: 'search', id: 'shortcut-search', placeholder: 'Search actions', 'aria-label': 'Search actions', autocomplete: 'off', value: this.query })
    search.addEventListener('input', () => {
      this.query = search.value
      this.fill(list, store.state)
    })
    const restore = h('button', { class: 'btn', type: 'button', id: 'shortcut-restore-all', disabled: Object.keys(state.settings.keybindings).length === 0 && state.settings.paletteShortcut === DEFAULT_PALETTE_SHORTCUT, onClick: () => void this.restoreAll() }, 'Restore defaults')
    this.host = list
    this.fill(list, state)
    return [h('div', { class: 'shortcut-tools' }, search, restore), list]
  }

  private fill(list: HTMLElement, state: AppState): void {
    const rows = shortcutRows(state)
    const visible = this.query.trim() === '' ? rows : this.matching(rows)
    list.replaceChildren(...(visible.length === 0 ? [h('p', { class: 'shortcuts-empty', role: 'status' }, 'No shortcut matches.')] : visible.map((row) => this.row(row, state, rows))))
  }

  private matching(rows: Row[]): Row[] {
    const groups = filterSheet(rows.map((row) => ({ label: row.group, entries: [{ title: row.title, keys: row.keys.map((key) => formatShortcut(key, platform())).join(' ') }] })), this.query)
    const titles = new Set(groups.flatMap((group) => group.entries.map((entry) => `${group.label}|${entry.title}`)))
    return rows.filter((row) => titles.has(`${row.group}|${row.title}`))
  }

  private row(row: Row, state: AppState, all: Row[]): HTMLElement {
    const recording = this.recording === row.id
    const keyButton = h('button', {
      class: `btn shortcut-key${recording ? ' on' : ''}`, type: 'button', 'data-shortcut-id': row.id, 'aria-label': `${row.title} shortcut`, 'aria-pressed': String(recording),
      onClick: () => (recording ? this.stop() : this.start(row.id, state))
    }, recording ? 'Press keys…' : row.keys.length > 0 ? keycaps(formatShortcut(row.keys[0], platform())) : 'Not set')
    const reset = row.overridden ? h('button', { class: 'btn ghost small', type: 'button', 'data-shortcut-reset': row.id, 'aria-label': `Reset ${row.title} to its default`, onClick: () => this.reset(row) }, 'Reset') : null
    const message = this.pending?.id === row.id ? this.conflictLine(row, all) : this.notice?.id === row.id ? h('p', { class: 'field-error shortcut-note', role: 'alert' }, this.notice.text) : null
    return h('div', { class: 'shortcut-row', 'data-shortcut-row': row.id }, h('div', { class: 'shortcut-line' }, h('div', { class: 'set-main' }, h('div', { class: 'set-name' }, row.title), h('p', { class: 'hint' }, row.group)), reset, keyButton), message)
  }

  private conflictLine(row: Row, all: Row[]): HTMLElement {
    const pending = this.pending!
    const names = pending.conflicts.map((conflict) => conflict.title).join(' and ')
    const replaceable = pending.conflicts.every((conflict) => conflict.type === 'command')
    const text = conflictText(pending.conflicts, pending.binding, platform())
    void all
    return h('div', { class: 'shortcut-conflict', role: 'alert' },
      h('p', { class: 'field-error' }, text),
      replaceable ? h('button', { class: 'btn small', type: 'button', id: 'shortcut-replace', onClick: () => this.replace(row) }, `Use it for ${row.title}, remove it from ${names}`) : null,
      h('button', { class: 'btn ghost small', type: 'button', id: 'shortcut-conflict-cancel', onClick: () => this.cancelPending() }, 'Keep the old shortcut'))
  }

  private start(id: string, state: AppState): void {
    this.stop(false)
    this.pending = null
    this.notice = null
    this.recording = id
    setShortcutRecording(true)
    window.addEventListener('keydown', this.onKey, true)
    this.refresh(state)
  }

  private stop(refresh = true): void {
    if (this.recording === null) return
    this.recording = null
    setShortcutRecording(false)
    window.removeEventListener('keydown', this.onKey, true)
    if (refresh) this.refresh(store.state)
  }

  private refresh(state: AppState): void {
    if (this.host?.isConnected) this.fill(this.host, state)
  }

  private readonly onKey = (event: KeyboardEvent): void => {
    if (this.recording === null) return
    if (!this.host?.isConnected) return this.stop(false)
    event.preventDefault()
    event.stopPropagation()
    const id = this.recording
    const bare = !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey
    if (bare && (event.key === 'Backspace' || event.key === 'Delete')) {
      this.stop(false)
      this.remove(id)
      return
    }
    const result = recordCombo(event, platform())
    if (result.type === 'waiting') return
    if (result.type === 'cancel') return this.stop()
    if (result.type === 'invalid') {
      this.notice = { id, text: result.reason }
      return this.refresh(store.state)
    }
    this.stop(false)
    this.assign(id, result.binding)
  }

  private assign(id: string, binding: KeyBinding): void {
    const state = store.state
    const rows = shortcutRows(state)
    const row = rows.find((candidate) => candidate.id === id)
    if (!row) return
    const reserved = reservedKeys(state.settings.paletteShortcut).filter((item) => id !== PALETTE_ID || item.title !== 'Open the command palette')
    const conflicts = findConflicts(binding, row.owner, rows.filter((other) => other.id !== PALETTE_ID).map((other) => other.owner), reserved)
    this.notice = null
    if (conflicts.length > 0) {
      this.pending = { id, binding, conflicts }
      return this.refresh(state)
    }
    this.pending = null
    this.apply(row, binding)
  }

  private apply(row: Row, binding: KeyBinding): void {
    if (row.id === PALETTE_ID) setPaletteShortcut(formatShortcut({ ...binding, physicalCtrl: undefined }, 'Win32'))
    else setKeybinding(row.id, row.defaults, binding)
  }

  private remove(id: string): void {
    if (id === PALETTE_ID) {
      this.notice = { id, text: 'The command palette needs a shortcut.' }
      return this.refresh(store.state)
    }
    clearKeybinding(id)
  }

  private replace(row: Row): void {
    const pending = this.pending
    if (!pending) return
    this.pending = null
    for (const conflict of pending.conflicts) if (conflict.type === 'command') clearKeybinding(conflict.id)
    this.apply(row, pending.binding)
  }

  private cancelPending(): void {
    this.pending = null
    this.refresh(store.state)
  }

  private reset(row: Row): void {
    this.pending = null
    if (row.id === PALETTE_ID) setPaletteShortcut(DEFAULT_PALETTE_SHORTCUT)
    else resetKeybinding(row.id)
  }

  private async restoreAll(): Promise<void> {
    const { keybindings, paletteShortcut } = store.state.settings
    const count = Object.keys(keybindings).length + (paletteShortcut === DEFAULT_PALETTE_SHORTCUT ? 0 : 1)
    const noun = `${count} shortcut${count === 1 ? '' : 's'}`
    const confirmed = await confirmDialog({ title: 'Restore default shortcuts?', body: `${noun} you changed will go back to the defaults.`, confirmLabel: `Restore ${noun}` })
    if (!confirmed) return
    resetAllKeybindings()
    if (paletteShortcut !== DEFAULT_PALETTE_SHORTCUT) setPaletteShortcut(DEFAULT_PALETTE_SHORTCUT)
  }
}
