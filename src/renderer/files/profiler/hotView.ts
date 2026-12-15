import { FRAME_KIND_LABEL, type FlameData, type HotSpot } from '../../../shared/speedscope'
import { h } from '../../dom'
import { breakable } from '../breakable'
import { fmtMs } from './format'
import { VirtualRows } from './virtualRows'

type SortKey = 'self' | 'total' | 'name'
const ROW = 26

/** Methods by time: sortable, and only the rows in view are drawn. */
export class HotView {
  readonly el = h('div', { class: 'prof-hot', id: 'files-prof-hot' })
  private readonly list = new VirtualRows<HotSpot>(ROW, (spot) => this.row(spot))
  private readonly head = h('div', { class: 'prof-hot-row head', role: 'row' })
  private spots: HotSpot[] = []
  private total = 1
  private sort: SortKey = 'self'

  constructor(private readonly source: (frame: string) => void) {
    this.el.append(this.head, this.list.el)
    this.renderHead()
  }

  setData(data: FlameData | null): void {
    this.spots = data?.hot ?? []
    this.total = data?.totalMs || 1
    this.apply()
  }

  repaint(): void {
    this.list.paint()
  }

  private apply(): void {
    const sorted = [...this.spots].sort((a, b) => this.sort === 'name' ? a.name.localeCompare(b.name) : b[this.sort] - a[this.sort])
    this.list.setItems(sorted)
  }

  private renderHead(): void {
    const cell = (key: SortKey, label: string, right = false): HTMLElement => h('button', {
      type: 'button', class: `prof-sort${right ? ' r' : ''}`, 'data-sort': key, 'aria-sort': this.sort === key ? 'descending' : 'none',
      onClick: () => { this.sort = key; this.renderHead(); this.apply() }
    }, label)
    this.head.replaceChildren(cell('name', 'Method'), cell('self', 'Self', true), h('span', { class: 'r' }, 'Self %'), cell('total', 'Total', true), h('span', {}, 'Kind'), h('span', {}))
  }

  private row(spot: HotSpot): HTMLElement {
    return h('div', { class: 'prof-hot-row', role: 'row', 'data-hot': spot.name },
      h('span', { class: 'prof-mono', title: spot.name }, ...breakable(spot.name)),
      h('span', { class: 'r' }, fmtMs(spot.self)),
      h('span', { class: 'r' }, `${((spot.self / this.total) * 100).toFixed(1)}%`),
      h('span', { class: 'r' }, fmtMs(spot.total)),
      h('span', { class: 'prof-muted' }, FRAME_KIND_LABEL[spot.kind]),
      spot.kind === 0 ? h('button', { class: 'btn small', type: 'button', onClick: () => this.source(spot.name) }, 'Source') : h('span', {}))
  }
}
