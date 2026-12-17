import { dropdown } from './dropdown'
import type { EnvVariable, Environment } from '../../shared/http/types'
import { h, icon } from '../dom'
import { http } from './httpClient'
import { HX } from './httpIcons'
import { currentTab, httpUi } from './httpState'
import { deleteEnvironment, newEnvironment, setActiveEnvironment } from './httpWorkspace'
import { openImportMenu } from './importMenu'
import { openMenu } from './menus'
import { region } from './region'
import { sectionSlot } from './sectionTabs'
import { envMatrixView } from './envMatrixView'
import { hxCheck, hxGhost, hxIconButton, segment } from './ui'
import type { VariableContext } from './variableEdit'
import { variableField } from './variableField'

let reveal = false
let revealed: Record<string, string> = {}
let saveTimer = 0
let editing = ''
let vars: EnvVariable[] = []
let dirty = false

const selected = (): { id: string; environment: Environment | null } => {
  const { envEdit, workspace } = httpUi.state
  const environment = workspace?.environments.find((entry) => entry.id === envEdit) ?? null
  return { id: environment ? environment.id : 'globals', environment }
}

function persist(): void {
  window.clearTimeout(saveTimer)
  dirty = true
  saveTimer = window.setTimeout(() => {
    const { id, environment } = selected()
    const { projectDir } = httpUi.state
    const saved = vars
    const settle = (): void => { if (vars === saved) dirty = false }
    if (id === 'globals') {
      void http().saveGlobals(projectDir, saved).finally(settle)
      httpUi.set((state) => ({ workspace: state.workspace && { ...state.workspace, globals: saved } }), 'chrome')
    } else if (environment) {
      void http().saveEnvironment(projectDir, { ...environment, variables: saved }).finally(settle)
      httpUi.set((state) => ({ workspace: state.workspace && { ...state.workspace, environments: state.workspace.environments.map((entry) => (entry.id === environment.id ? { ...entry, variables: saved } : entry)) } }), 'chrome')
    } else dirty = false
  }, 350)
}

const update = (index: number, change: Partial<EnvVariable>): void => {
  vars = vars.map((entry, at) => (at === index ? { ...entry, ...change } : entry))
  persist()
}

async function toggleReveal(): Promise<void> {
  reveal = !reveal
  revealed = {}
  if (reveal) {
    const { id } = selected()
    for (const entry of vars) if (entry.type === 'secret' && entry.currentValue === '') revealed[entry.key] = await http().revealSecret(httpUi.state.projectDir, id, entry.key)
  }
  httpUi.set({}, 'page')
}

function cell(value: string, onInput: (value: string) => void, label: string, extra: Record<string, string> = {}): HTMLInputElement {
  const input = h('input', { class: 'hx-cell', type: 'text', value, spellcheck: 'false', autocomplete: 'off', dir: 'auto', 'aria-label': label, ...extra })
  input.addEventListener('input', () => onInput(input.value))
  return input
}

const pageContext = (): VariableContext => ({ collectionId: currentTab()?.collectionId ?? null, environmentId: selected().environment?.id ?? httpUi.state.workspace?.activeEnvironmentId ?? null })

const valueCell = (input: HTMLInputElement): HTMLElement => (input.type === 'password' ? input : variableField(input, pageContext))

function row(entry: EnvVariable, index: number, redraw: () => void): HTMLElement {
  const secret = entry.type === 'secret'
  const current = secret && entry.currentValue === '' ? (revealed[entry.key] ?? '') : entry.currentValue
  const type = dropdown<EnvVariable['type']>(`${entry.key || 'Variable'} type`, '', [{ id: 'default', label: 'default' }, { id: 'secret', label: 'secret' }], secret ? 'secret' : 'default', (value) => { update(index, { type: value, sharedValue: '' }); redraw() }, 140)
  return h(
    'tr',
    { class: entry.enabled ? '' : 'off' },
    h('td', { class: 'c' }, hxCheck(entry.enabled, `Enable ${entry.key}`, (value) => { update(index, { enabled: value }); redraw() })),
    h('td', {}, cell(entry.key, (value) => update(index, { key: value }), 'Variable name')),
    h('td', { class: 't' }, type),
    h('td', {}, secret ? h('span', { class: 'hx-muted hx-not-shared' }, 'not shared') : valueCell(cell(entry.sharedValue, (value) => update(index, { sharedValue: value, currentValue: entry.currentValue === entry.sharedValue ? value : entry.currentValue }), 'Shared value'))),
    h('td', {}, secret && !reveal ? h('div', { class: 'hx-secret' }, cell(current, (value) => update(index, { currentValue: value }), 'Current value', { type: 'password', placeholder: entry.currentValue === '' ? '••••••••' : '' }), h('span', { class: 'hx-muted hx-keychain' }, 'keychain')) : valueCell(cell(current, (value) => update(index, { currentValue: value }), 'Current value'))),
    h('td', { class: 'x' }, h('button', { class: 'hx-del', type: 'button', 'aria-label': `Delete ${entry.key || 'variable'}`, onClick: () => { vars = vars.filter((_, at) => at !== index); persist(); redraw() } }, icon(HX.x)))
  )
}

function table(): HTMLElement {
  const body = h('tbody')
  const draw = (): void => {
    body.replaceChildren(...vars.map((entry, index) => row(entry, index, draw)), h('tr', { class: 'add' }, h('td', { class: 'c' }), h('td', { colspan: '5' }, h('button', { class: 'btn ghost small', type: 'button', id: 'hx-add-var', onClick: () => { vars = [...vars, { key: '', type: 'default', sharedValue: '', currentValue: '', enabled: true }]; persist(); draw(); body.querySelector<HTMLInputElement>('tr:nth-last-child(2) input')?.focus() } }, icon(HX.plus), 'Add variable'))))
  }
  draw()
  return h('table', { class: 'hx-kv env', 'aria-label': 'Variables' }, h('thead', {}, h('tr', {}, h('th', { class: 'c' }), h('th', {}, 'Variable'), h('th', { class: 't' }, 'Type'), h('th', {}, 'Shared value ', h('span', { class: 'hx-muted' }, '(in git)')), h('th', {}, 'Current value ', h('span', { class: 'hx-muted' }, '(this machine)')), h('th', { class: 'x' }))), body)
}

function envMenu(environment: Environment, anchor: Element, isActive: boolean): void {
  openMenu(anchor, [
    { label: isActive ? 'Active' : 'Make active', disabled: isActive, onSelect: () => void setActiveEnvironment(environment.id) },
    { separator: true },
    { label: `Delete ${environment.name}…`, tone: 'danger', id: 'hx-delete-env', onSelect: () => void deleteEnvironment(environment) }
  ], 220)
}

function envNode(environment: Environment, on: boolean, isActive: boolean): HTMLElement {
  const more = h('span', { class: 'hx-node-more', role: 'button', tabindex: '0', 'aria-label': `Actions for ${environment.name}`, title: 'Actions', onClick: (event: Event) => { event.stopPropagation(); envMenu(environment, event.currentTarget as Element, isActive) }, onKeydown: (event: Event) => { const key = (event as KeyboardEvent).key; if (key === 'Enter' || key === ' ') { event.preventDefault(); event.stopPropagation(); envMenu(environment, event.currentTarget as Element, isActive) } } }, icon(HX.more))
  const node = h('div', { class: `hx-node${on ? ' on' : ''}`, role: 'button', tabindex: '0', 'data-env': environment.id, onClick: () => httpUi.set({ envEdit: environment.id }, 'page'), onKeydown: (event: Event) => { const key = (event as KeyboardEvent).key; if (event.target === node && (key === 'Enter' || key === ' ')) { event.preventDefault(); httpUi.set({ envEdit: environment.id }, 'page') } }, onContextmenu: (event: Event) => { event.preventDefault(); envMenu(environment, node, isActive) } },
    h('span', { class: 'hx-nm', dir: 'auto' }, environment.name), more, isActive ? h('span', { class: 'hx-meta' }, 'active') : null)
  return node
}

export function envSide(): HTMLElement {
  return h('aside', { class: 'hx-side' }, sectionSlot(), region('div', 'hx-side-body', ['page'], (el) => {
    const { workspace, envEdit } = httpUi.state
    const active = workspace?.activeEnvironmentId
    el.replaceChildren(
      h('div', { class: 'hx-side-head' }, h('b', {}, 'Environments'), hxIconButton('New environment', HX.plus, () => void newEnvironment()), hxGhost('Import', (event) => openImportMenu(event.currentTarget as Element))),
      h('div', { class: 'hx-tree' },
        h('button', { class: `hx-node${envEdit === 'globals' ? ' on' : ''}`, type: 'button', onClick: () => httpUi.set({ envEdit: 'globals' }, 'page') }, h('span', { class: 'hx-nm' }, 'Globals')),
        h('div', { class: 'hx-day' }, 'Environments'),
        ...(workspace?.environments ?? []).map((environment) => envNode(environment, envEdit === environment.id, environment.id === active))),
      h('div', { class: 'hx-side-foot' }, 'Ctrl+E switches the active one')
    )
  }))
}

export function envBody(): HTMLElement {
  return region('div', 'hx-page', ['page'], (el) => {
    const { workspace } = httpUi.state
    const { id, environment } = selected()
    if (editing !== id) {
      editing = id
      reveal = false
      revealed = {}
      dirty = false
    }
    if (!dirty) vars = [...((id === 'globals' ? workspace?.globals : environment?.variables) ?? [])]
    const isActive = environment !== null && environment.id === workspace?.activeEnvironmentId
    const matrix = httpUi.state.envMode === 'matrix'
    const mode = segment([{ id: 'editor', label: 'Editor' }, { id: 'matrix', label: 'Matrix' }] as const, httpUi.state.envMode, (id) => httpUi.set({ envMode: id }, 'page'))
    mode.id = 'hx-env-mode'
    mode.setAttribute('aria-label', 'Environment view')
    if (matrix) {
      return el.replaceChildren(
        h('div', { class: 'hx-page-head' }, h('h2', {}, 'Variable matrix'), h('span', { class: 'hx-muted hx-env-sub' }, 'compare every environment side by side'), h('span', { class: 'hx-grow' }), mode),
        h('div', { class: 'hx-page-body' }, envMatrixView(() => httpUi.set({}, 'page'))))
    }
    el.replaceChildren(
      h('div', { class: 'hx-page-head' }, h('h2', {}, environment?.name ?? 'Globals'), h('span', { class: 'hx-muted hx-env-sub' }, environment ? `.dawsha/http/environments/${environment.name}.json` : 'available in every environment'), h('span', { class: 'hx-grow' }), mode,
        hxGhost([icon(HX.eye), reveal ? 'Hide secrets' : 'Show secrets'], () => void toggleReveal(), '', { id: 'hx-reveal' }),
        environment ? h('button', { class: 'btn', type: 'button', disabled: isActive, id: 'hx-make-active', onClick: () => void setActiveEnvironment(environment.id) }, isActive ? 'Active' : 'Make active') : null),
      h('div', { class: 'hx-page-body' }, h('div', { class: 'hx-card hx-table-card' }, table()), h('p', { class: 'hx-muted hx-env-note' }, 'Variables resolve in this order: local (set by a script), data file (runner), environment, collection, globals. Agents can read names and shared values, and can use secrets only by sending a request through Dawsha; they never see the value.'))
    )
  })
}

export function envPage(): HTMLElement {
  return h('div', { class: 'hx-env-page', style: 'display:flex;flex:1;min-width:0;min-height:0' }, envSide(), envBody())
}
