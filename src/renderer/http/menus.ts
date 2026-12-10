import { h } from '../dom'
import { placeNearAnchor } from '../dom'

export type MenuEntry =
  | { label: string; onSelect: () => void; tick?: boolean; hint?: string; tone?: string; disabled?: boolean; id?: string }
  | { separator: true }
  | { title: string }

let open: { el: HTMLElement; anchor: Element | null; cleanup: () => void } | null = null

export function closeMenu(): void {
  if (!open) return
  const current = open
  open = null
  current.cleanup()
  current.el.remove()
  if (current.anchor instanceof HTMLElement && current.anchor.isConnected) current.anchor.setAttribute('aria-expanded', 'false')
}

export const menuOpenFor = (anchor: Element | null): boolean => open !== null && open.anchor === anchor

export function openMenu(anchor: Element | null, entries: readonly MenuEntry[], width = 220): void {
  const wasSame = menuOpenFor(anchor)
  closeMenu()
  if (wasSame) return
  const el = h('div', { class: 'popover menu floating hx-menu', role: 'menu', style: `min-width:${width}px` })
  for (const entry of entries) {
    if ('separator' in entry) el.append(h('div', { class: 'pv-menu-sep', role: 'separator' }))
    else if ('title' in entry) el.append(h('div', { class: 'hx-menu-title' }, entry.title))
    else {
      el.append(
        h(
          'button',
          { class: `menu-item hx-menu-item${entry.tone ? ` ${entry.tone}` : ''}`, type: 'button', role: 'menuitem', disabled: entry.disabled === true, 'data-menu-id': entry.id, onClick: () => { closeMenu(); entry.onSelect() } },
          h('span', { class: 'hx-tick', 'aria-hidden': 'true' }, entry.tick ? '✓' : ''),
          h('span', { class: 'menu-label' }, entry.label),
          entry.hint ? h('span', { class: 'menu-kbd' }, entry.hint) : null
        )
      )
    }
  }
  document.body.append(el)
  placeNearAnchor(el, anchor)
  anchor?.setAttribute('aria-expanded', 'true')
  const onDown = (event: Event): void => {
    const target = event.target as Node
    if (!el.contains(target) && !(anchor?.contains(target) ?? false)) closeMenu()
  }
  const onKey = (event: KeyboardEvent): void => {
    if (event.key === 'Escape') {
      event.preventDefault()
      event.stopPropagation()
      closeMenu()
      return
    }
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return
    event.preventDefault()
    const items = [...el.querySelectorAll<HTMLElement>('.hx-menu-item:not([disabled])')]
    const at = items.indexOf(document.activeElement as HTMLElement)
    items[(at + (event.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length]?.focus()
  }
  document.addEventListener('pointerdown', onDown, true)
  document.addEventListener('keydown', onKey, true)
  window.addEventListener('blur', closeMenu)
  open = {
    el,
    anchor,
    cleanup: () => {
      document.removeEventListener('pointerdown', onDown, true)
      document.removeEventListener('keydown', onKey, true)
      window.removeEventListener('blur', closeMenu)
    }
  }
  el.querySelector<HTMLElement>('.hx-menu-item:not([disabled])')?.focus()
}

export function openPopover(anchor: Element | null, content: Node, width = 300): void {
  const wasSame = menuOpenFor(anchor)
  closeMenu()
  if (wasSame) return
  const el = h('div', { class: 'popover menu floating hx-menu hx-pop-card', role: 'dialog', style: `width:${width}px` }, content)
  document.body.append(el)
  placeNearAnchor(el, anchor)
  const onDown = (event: Event): void => {
    if (!el.contains(event.target as Node) && !(anchor?.contains(event.target as Node) ?? false)) closeMenu()
  }
  const onKey = (event: KeyboardEvent): void => {
    if (event.key !== 'Escape') return
    event.stopPropagation()
    closeMenu()
  }
  document.addEventListener('pointerdown', onDown, true)
  document.addEventListener('keydown', onKey, true)
  open = { el, anchor, cleanup: () => { document.removeEventListener('pointerdown', onDown, true); document.removeEventListener('keydown', onKey, true) } }
}
