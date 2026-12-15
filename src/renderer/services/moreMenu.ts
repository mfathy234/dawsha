import { h, icon, placeNearAnchor } from '../dom'
import { ICONS } from '../icons'

/** A tab-shaped button that opens a small menu of the pages that do not have a tab of their own. */
export function moreMenu(names: readonly string[], onPick: (name: string) => void): { el: HTMLButtonElement; mark(active: string | undefined): void } {
  const label = h('span', {}, 'More')
  const el = h('button', { type: 'button', class: 'btn small svc-more', 'aria-haspopup': 'menu', 'aria-expanded': 'false' }, label, icon(ICONS.chevronDown))
  let menu: HTMLElement | null = null
  let current: string | undefined

  const close = (): void => {
    menu?.remove()
    menu = null
    el.setAttribute('aria-expanded', 'false')
    document.removeEventListener('pointerdown', outside, true)
    document.removeEventListener('keydown', onKey, true)
  }
  const outside = (event: Event): void => { if (menu && !menu.contains(event.target as Node) && !el.contains(event.target as Node)) close() }
  const onKey = (event: KeyboardEvent): void => { if (event.key === 'Escape') { event.stopPropagation(); close(); el.focus() } }

  el.addEventListener('click', () => {
    if (menu) { close(); return }
    menu = h('div', { class: 'popover menu floating svc-more-menu', role: 'menu' },
      ...names.map((name) => h('button', {
        type: 'button', class: 'menu-item', role: 'menuitemradio', 'aria-checked': String(name === current),
        onClick: () => { close(); onPick(name) }
      }, name, name === current ? icon(ICONS.check) : null)))
    document.body.append(menu)
    placeNearAnchor(menu, el, 6)
    el.setAttribute('aria-expanded', 'true')
    document.addEventListener('pointerdown', outside, true)
    document.addEventListener('keydown', onKey, true)
    menu.querySelector<HTMLElement>('button')?.focus()
  })

  return {
    el,
    mark(active) {
      current = active
      label.textContent = active ?? 'More'
      el.setAttribute('aria-pressed', String(!!active))
    }
  }
}
