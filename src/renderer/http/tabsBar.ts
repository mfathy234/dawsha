import type { EnvVariable } from '../../shared/http/types'
import { h, icon } from '../dom'
import { methodClass, methodShort } from './format'
import { activate, closeById } from './httpActions'
import { HX } from './httpIcons'
import { activeEnvironmentName, httpUi } from './httpState'
import { openBlankTab, setActiveEnvironment } from './httpWorkspace'
import { openMenu, openPopover, type MenuEntry } from './menus'
import { region } from './region'
import { isDirty } from './tabsModel'
import { hxIconButton } from './ui'
import { httpReturn, leaveHttp } from './httpReturn'
import { ICONS } from '../icons'

function varRow(entry: EnvVariable): HTMLElement {
  return h('div', { class: 'hx-look-row' }, h('span', { class: 'hx-muted' }, entry.key), h('span', {}, entry.type === 'secret' ? '••••••••' : entry.currentValue))
}

export function openEnvMenu(anchor: Element): void {
  const workspace = httpUi.state.workspace
  if (!workspace) return
  const entries: MenuEntry[] = [
    ...workspace.environments.map((environment): MenuEntry => ({ label: environment.name, tick: environment.id === workspace.activeEnvironmentId, hint: environment.variables.find((entry) => entry.key === 'baseUrl')?.currentValue.replace(/^https?:\/\//, ''), onSelect: () => void setActiveEnvironment(environment.id) })),
    { label: 'No environment', tick: workspace.activeEnvironmentId === null, onSelect: () => void setActiveEnvironment(null) },
    { separator: true },
    { label: 'Manage environments…', onSelect: () => httpUi.set({ page: 'env' }, 'page', 'side') }
  ]
  openMenu(anchor, entries, 300)
}

export function openQuickLook(anchor: Element): void {
  const workspace = httpUi.state.workspace
  const environment = workspace?.environments.find((entry) => entry.id === workspace.activeEnvironmentId)
  openPopover(
    anchor,
    h(
      'div',
      { class: 'hx-look' },
      h('div', { class: 'hx-menu-title' }, `${environment?.name ?? 'No environment'} · environment`),
      ...(environment?.variables ?? []).map(varRow),
      h('div', { class: 'pv-menu-sep', role: 'separator' }),
      h('div', { class: 'hx-menu-title' }, 'Globals'),
      ...(workspace?.globals ?? []).map(varRow)
    ),
    340
  )
}

export function envPicker(): HTMLElement {
  const pick = h('button', { class: 'hx-env-btn', type: 'button', id: 'hx-env', 'aria-haspopup': 'menu', 'aria-expanded': 'false', 'aria-label': `Environment: ${activeEnvironmentName()}`, onClick: () => openEnvMenu(pick) }, icon(HX.env), h('b', {}, activeEnvironmentName()), icon(HX.chev))
  const look = hxIconButton('Environment quick look', HX.eye, () => openQuickLook(look))
  return h('div', { class: 'hx-right' }, pick, look)
}

export function tabsBar(): HTMLElement {
  return region('div', 'hx-reqtabs', ['tabs'], (el) => {
    const { tabs } = httpUi.state
    const list = h(
      'div',
      { class: 'hx-tablist', role: 'tablist', 'aria-label': 'Open requests' },
      ...tabs.tabs.map((tab) => {
        const active = tab.id === tabs.activeId
        const dirty = isDirty(tab) && !(tab.collectionId === null && tab.draft.url === '' && tab.baseline !== null)
        return h(
          'div',
          { class: `hx-rtab${active ? ' on' : ''}`, role: 'tab', tabindex: active ? '0' : '-1', 'aria-selected': String(active), 'data-tab': tab.id, title: tab.draft.name, onClick: () => activate(tab.id), onAuxclick: (event: Event) => { if ((event as MouseEvent).button === 1) void closeById(tab.id) } },
          h('span', { class: `hx-mt ${methodClass(tab.draft.kind === 'graphql' ? 'GQL' : tab.draft.kind === 'websocket' ? 'WS' : tab.draft.method)}` }, methodShort(tab.draft.method, tab.draft.kind)),
          h('span', { class: 'hx-nm', dir: 'auto' }, tab.draft.name),
          dirty ? h('span', { class: 'hx-dirty', title: 'Unsaved', role: 'img', 'aria-label': 'Unsaved changes' }) : null,
          h('span', { class: 'hx-x', role: 'button', 'aria-label': `Close ${tab.draft.name}`, title: 'Close (Ctrl+W)', onClick: (event: Event) => { event.stopPropagation(); void closeById(tab.id) } }, icon(HX.x))
        )
      })
    )
    const back = httpReturn()
    const backButton = back ? h('button', { class: 'hx-ghost hx-back', type: 'button', id: 'hx-back', title: `Back to the ${back.label} session`, onClick: leaveHttp }, icon(ICONS.chevronLeft), h('span', { dir: 'auto' }, `Back to ${back.label}`)) : null
    el.replaceChildren(...(backButton ? [backButton] : []), list, hxIconButton('New request (Ctrl+T)', HX.plus, () => openBlankTab()), envPicker())
  })
}
