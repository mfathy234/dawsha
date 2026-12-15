import { h, icon } from '../dom'
import { ICONS } from '../icons'

export interface RailItem {
  id: string
  label: string
  icon: string
}

/** The vertical strip of views on the left of Files: one button per view in the left column. */
export class ActivityRail {
  readonly el = h('nav', { class: 'files-rail', id: 'files-rail', 'aria-label': 'Activity' })
  private buttons = new Map<string, HTMLButtonElement>()
  private badges = new Map<string, number>()

  constructor(private readonly onPick: (id: string) => void) {}

  setItems(items: readonly RailItem[]): void {
    this.buttons = new Map(items.map((item) => [item.id, h('button', {
      class: 'files-rail-btn', type: 'button', id: `files-rail-${item.id}`, 'aria-label': item.label, title: item.label, 'aria-pressed': 'false', onClick: () => this.onPick(item.id)
    }, icon(item.icon))]))
    this.el.replaceChildren(...this.buttons.values())
  }

  has(id: string): boolean {
    return this.buttons.has(id)
  }

  setActive(id: string, panelOpen: boolean): void {
    for (const [key, button] of this.buttons) {
      const on = panelOpen && key === id
      button.setAttribute('aria-pressed', String(on))
      on ? button.setAttribute('aria-current', 'true') : button.removeAttribute('aria-current')
    }
  }

  setBadge(id: string, count: number): void {
    if (this.badges.get(id) === count) return
    this.badges.set(id, count)
    const button = this.buttons.get(id)
    if (!button) return
    button.querySelector('.files-rail-badge')?.remove()
    if (count > 0) button.append(h('span', { class: 'files-rail-badge' }, String(Math.min(count, 99))))
    button.setAttribute('aria-label', count > 0 ? `${button.title}, ${count}` : button.title)
  }
}

export const RAIL_ICONS = { files: ICONS.file, search: ICONS.search, review: ICONS.branch, fallback: ICONS.layout }
