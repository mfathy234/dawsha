import { h } from '../../dom'

/** A table whose rows keep their natural height, so a long name wraps in full; the browser skips layout and paint for the rows out of view. */
export class VirtualRows<T> {
  readonly el = h('div', { class: 'prof-vlist' })
  private readonly spacer = h('div', { class: 'prof-vlist-spacer' })
  private items: readonly T[] = []

  constructor(rowHeight: number, private readonly render: (item: T, index: number) => HTMLElement) {
    this.spacer.style.setProperty('--row-height', `${rowHeight}px`)
    this.el.append(this.spacer)
  }

  setItems(items: readonly T[]): void {
    this.items = items
    this.paint()
  }

  /** Rows in the DOM now, for tests. */
  get drawn(): number {
    return this.spacer.childElementCount
  }

  paint(): void {
    this.spacer.replaceChildren(...this.items.map((item, index) => this.render(item, index)))
  }
}
