import { ENGINE_LABELS } from '../../shared/dbConnections'
import { h, icon, placeNearAnchor } from '../dom'
import { ICONS } from '../icons'
import { addConnection, removeConnection } from './dbDialogs'
import { dbState } from './dbState'
import { SERVICE_ICONS } from './serviceIcons'

/** The connection picker and New connection button shown above the Databases and SQL tabs. */
export function connectionBar(): { el: HTMLElement; dispose(): void } {
  const label = h('span', { class: 'db-connection-name' })
  const picker = h('button', { type: 'button', class: 'btn small db-picker', 'aria-haspopup': 'menu', 'aria-expanded': 'false' }, icon(SERVICE_ICONS.database), label, icon(ICONS.chevronDown))
  const add = h('button', { type: 'button', class: 'btn small', onClick: () => void addConnection('new') }, icon(ICONS.plus), 'New connection')
  let menu: HTMLElement | null = null

  const close = (): void => {
    menu?.remove()
    menu = null
    picker.setAttribute('aria-expanded', 'false')
    document.removeEventListener('pointerdown', outside, true)
    document.removeEventListener('keydown', onKey, true)
  }
  const outside = (event: Event): void => { if (menu && !menu.contains(event.target as Node) && !picker.contains(event.target as Node)) close() }
  const onKey = (event: KeyboardEvent): void => { if (event.key === 'Escape') { event.stopPropagation(); close(); picker.focus() } }

  function open(): void {
    close()
    const rows = dbState.connections.map((c) => h('div', { class: 'db-menu-row' },
      h('button', { type: 'button', class: 'menu-item db-menu-pick', role: 'menuitemradio', 'aria-checked': String(c.id === dbState.currentId), onClick: () => { dbState.select(c.id); close() } },
        h('span', {}, h('b', {}, c.name), h('small', {}, `${ENGINE_LABELS[c.engine]}   ·   ${c.address}`)), c.id === dbState.currentId ? icon(ICONS.check) : null),
      h('button', { type: 'button', class: 'icon-btn small', 'aria-label': `Remove ${c.name}`, title: `Remove ${c.name}`, onClick: () => { close(); void removeConnection(c) } }, icon(SERVICE_ICONS.trash))))
    menu = h('div', { class: 'popover menu floating db-menu', role: 'menu' },
      dbState.connections.length ? h('div', { class: 'db-label' }, 'Connections') : null, ...rows,
      h('div', { class: 'db-label' }, 'Add connection'),
      h('button', { type: 'button', class: 'menu-item', role: 'menuitem', onClick: () => { close(); void addConnection('new') } }, icon(ICONS.plus), 'New connection'),
      h('button', { type: 'button', class: 'menu-item', role: 'menuitem', onClick: () => { close(); void addConnection('discover') } }, icon(ICONS.search), 'Discover local databases'))
    document.body.append(menu)
    placeNearAnchor(menu, picker, 6)
    picker.setAttribute('aria-expanded', 'true')
    document.addEventListener('pointerdown', outside, true)
    document.addEventListener('keydown', onKey, true)
    menu.querySelector<HTMLElement>('button')?.focus()
  }
  picker.addEventListener('click', () => (menu ? close() : open()))

  const paint = (): void => {
    label.textContent = dbState.current?.name ?? 'No connection'
    picker.setAttribute('aria-label', `Connection: ${label.textContent}`)
  }
  paint()
  const unlisten = dbState.listen(paint)
  return { el: h('div', { class: 'svc-tools db-bar' }, picker, add), dispose() { close(); unlisten() } }
}
