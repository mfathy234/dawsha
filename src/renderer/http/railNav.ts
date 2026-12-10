import { h, icon } from '../dom'
import { HX } from './httpIcons'
import { httpUi, type HttpPage, type SideMode } from './httpState'
import { region } from './region'

const ITEMS: { id: string; label: string; svg: string; page: HttpPage; side?: SideMode }[] = [
  { id: 'collections', label: 'Collections', svg: HX.coll, page: 'workspace', side: 'collections' },
  { id: 'envs', label: 'Envs', svg: HX.env, page: 'env' },
  { id: 'history', label: 'History', svg: HX.hist, page: 'workspace', side: 'history' },
  { id: 'runner', label: 'Runner', svg: HX.run, page: 'runner' },
  { id: 'mocks', label: 'Mocks', svg: HX.mock, page: 'mocks' }
]

export function railNav(): HTMLElement {
  return region('nav', 'hx-rail', ['page', 'side'], (el) => {
    const { page, side } = httpUi.state
    el.setAttribute('aria-label', 'HTTP sections')
    el.replaceChildren(
      ...ITEMS.map((item) => {
        const on = item.page === page && (item.side === undefined || item.side === side)
        return h(
          'button',
          { class: `hx-rail-btn${on ? ' on' : ''}`, type: 'button', 'data-rail': item.id, 'aria-label': item.label, 'aria-current': on ? 'page' : undefined, onClick: () => httpUi.set(item.side ? { page: item.page, side: item.side } : { page: item.page }, 'page', 'side', 'tabs', 'request', 'response', 'chrome') },
          icon(item.svg),
          item.label
        )
      })
    )
  })
}
