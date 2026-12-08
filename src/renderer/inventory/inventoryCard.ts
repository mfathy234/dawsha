/**
 * One card of the In this chat tab: an icon, a title, a count and a chevron in the header, and a body that folds
 * with an animation. The card stays in the page; folding toggles it in place and the body is redrawn only when
 * what it shows changed, so focus, scroll and animations survive the live updates.
 */
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { INVENTORY_TEXT } from './inventoryText'

export class InventoryCard {
  readonly el: HTMLElement
  /** The header strip: the fold button, with the drag handle over the icon and the card menu beside it. */
  readonly bar: HTMLElement
  readonly grip: HTMLButtonElement
  readonly more: HTMLButtonElement
  private readonly head: HTMLButtonElement
  private readonly count = h('span', { class: 'inv-card-count' })
  /** The amber mark a folded card keeps when something in it needs a look. */
  private readonly warn = h('span', { class: 'inv-card-warn', role: 'img', hidden: true }, icon(ICONS.linkDropped))
  private readonly body: HTMLElement
  private readonly inner = h('div', { class: 'inv-card-inner' })
  private key: string | null = null

  constructor(readonly id: string, title: string, glyph: string, onToggle: () => void) {
    this.grip = h('button', { class: 'inv-card-grip', type: 'button', 'aria-label': INVENTORY_TEXT.reorder(title), 'aria-haspopup': 'menu', 'aria-keyshortcuts': 'Alt+ArrowUp Alt+ArrowDown', title: INVENTORY_TEXT.reorderHint, 'data-inv-grip': id }, icon(ICONS.grip))
    this.more = h('button', { class: 'inv-card-more', type: 'button', 'aria-haspopup': 'menu', 'aria-label': INVENTORY_TEXT.cardActions(title), 'data-inv-more': id }, icon(ICONS.more))
    const bodyId = `inv-body-${id}`
    this.head = h(
      'button',
      { class: 'inv-card-head', type: 'button', 'aria-expanded': 'true', 'aria-controls': bodyId, 'data-inv-section': id, onClick: onToggle },
      h('span', { class: `inv-card-icon inv-icon-${id}`, 'aria-hidden': 'true' }, icon(glyph)),
      h('span', { class: 'inv-card-title' }, title),
      this.warn,
      this.count,
      h('span', { class: 'inv-card-chevron', 'aria-hidden': 'true' }, icon(ICONS.chevronRight))
    )
    this.body = h('div', { class: 'inv-card-body', id: bodyId, role: 'region', 'aria-label': title }, this.inner)
    this.bar = h('div', { class: 'inv-card-bar' }, this.head, this.grip, this.more)
    this.el = h('section', { class: 'inv-card', 'data-inv-card': id }, this.bar, this.body)
  }

  setFolded(folded: boolean): void {
    if (this.el.classList.contains('folded') === folded) return
    this.el.classList.toggle('folded', folded)
    this.head.setAttribute('aria-expanded', String(!folded))
    // A folded body stays in the page for the animation, but out of the tab order and the accessibility tree.
    this.body.toggleAttribute('inert', folded)
  }

  setCount(text: string): void {
    if (this.count.textContent !== text) this.count.textContent = text
    this.count.hidden = text === ''
  }

  /** Says what needs a look, or nothing. The mark shows only while the card is folded, since the body says it otherwise. */
  setWarn(text: string): void {
    this.warn.hidden = text === ''
    this.warn.title = text
    if (text) this.warn.setAttribute('aria-label', text)
    else this.warn.removeAttribute('aria-label')
  }

  /** Redraws the body when its key changed, and puts focus back on the element that had it. */
  setBody(key: string, build: () => Node[]): boolean {
    if (key === this.key) return false
    this.key = key
    const active = document.activeElement instanceof HTMLElement && this.inner.contains(document.activeElement) ? document.activeElement : null
    const focusKey = active?.dataset.invFocus
    this.inner.replaceChildren(...build())
    if (focusKey) {
      const again = this.inner.querySelector<HTMLElement>(`[data-inv-focus="${CSS.escape(focusKey)}"]`)
      if (again) {
        if (again.getAttribute('role') === 'treeitem') again.tabIndex = 0
        again.focus({ preventScroll: true })
      }
    }
    return true
  }

  /** Forgets the drawn body, so the next setBody draws it again. */
  reset(): void {
    this.key = null
    this.inner.replaceChildren()
  }

  /** The rows marked as items in the body, for entrance animations. */
  items(): HTMLElement[] {
    return [...this.inner.querySelectorAll<HTMLElement>('[data-inv-item]')]
  }

  reveal(): void {
    this.el.scrollIntoView({ block: 'nearest', behavior: window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' })
    this.head.focus({ preventScroll: true })
  }
}
