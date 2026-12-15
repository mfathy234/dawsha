import { h, icon } from '../dom'
import { HX } from './httpIcons'
import { httpUi, type HttpPage, type SideMode } from './httpState'
import { region } from './region'

const ITEMS: { id: string; label: string; svg: string; page: HttpPage; side?: SideMode }[] = [
  { id: 'collections', label: 'Collections', svg: HX.coll, page: 'workspace', side: 'collections' },
  { id: 'envs', label: 'Envs', svg: HX.env, page: 'env' },
  { id: 'history', label: 'History', svg: HX.hist, page: 'history' },
  { id: 'runner', label: 'Runner', svg: HX.run, page: 'runner' },
  { id: 'mocks', label: 'Mocks', svg: HX.mock, page: 'mocks' },
  { id: 'jwt', label: 'JWT', svg: HX.key, page: 'jwt' },
  { id: 'json', label: 'JSON', svg: HX.braces, page: 'json' },
  { id: 'encrypt', label: 'Encrypt', svg: HX.lock, page: 'encrypt' }
]

/** Where the one section tab row sits on a page; the HTTP view moves the row into the slot of the page it shows. */
export const sectionSlot = (): HTMLElement => h('div', { class: 'hx-sections-slot' })

/** The HTTP sections as a compact tab row: icons, with the open section's name beside its icon. */
export function sectionTabs(): HTMLElement {
  return region('nav', 'hx-tabs hx-sections', ['page', 'side'], (el) => {
    const { page, side } = httpUi.state
    el.setAttribute('aria-label', 'HTTP sections')
    el.replaceChildren(
      ...ITEMS.map((item) => {
        const on = item.page === page && (item.side === undefined || item.side === side)
        return h(
          'button',
          { class: `hx-tab${on ? ' on' : ''}`, type: 'button', 'data-rail': item.id, 'aria-label': item.label, title: item.label, 'aria-current': on ? 'page' : undefined, onClick: () => httpUi.set(item.side ? { page: item.page, side: item.side } : { page: item.page }, 'page', 'side', 'tabs', 'request', 'response', 'chrome') },
          icon(item.svg),
          on ? h('span', {}, item.label) : null
        )
      })
    )
  })
}
