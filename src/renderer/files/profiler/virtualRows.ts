import { h } from '../../dom'

/** A list of fixed-height rows that draws only the rows in view, for tables that can pass 200 rows. */
export class VirtualRows<T> {
  readonly el = h('div', { class: 'prof-vlist' })
  private readonly spacer = h('div', { class: 'prof-vlist-spacer' })
  private items: readonly T[] = []
  private first = -1
  private last = -1

  constructor(private readonly rowHeight: number, private readonly render: (item: T, index: number) => HTMLElement) {
    this.el.append(this.spacer)
    this.el.addEventListener('scroll', () => this.paint())
  }

  setItems(items: readonly T[]): void {
    this.items = items
    this.spacer.style.height = `${items.length * this.rowHeight}px`
    this.first = -1
    this.paint()
  }

  /** Rows in the DOM now, for tests. */
  get drawn(): number {
    return this.spacer.childElementCount
  }

  paint(): void {
    const viewport = this.el.clientHeight || 240
    const first = Math.max(0, Math.floor(this.el.scrollTop / this.rowHeight) - 4)
    const last = Math.min(this.items.length, Math.ceil((this.el.scrollTop + viewport) / this.rowHeight) + 4)
    if (first === this.first && last === this.last) return
    this.first = first
    this.last = last
    const rows: HTMLElement[] = []
    for (let i = first; i < last; i++) {
      const row = this.render(this.items[i], i)
      row.style.position = 'absolute'
      row.style.top = `${i * this.rowHeight}px`
      row.style.height = `${this.rowHeight}px`
      rows.push(row)
    }
    this.spacer.replaceChildren(...rows)
  }
}
