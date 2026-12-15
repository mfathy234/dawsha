import type { HeapDiff } from '../../../shared/gcdumpReport'
import type { HeapInfo } from '../../../shared/profilerIpc'
import { h } from '../../dom'
import { selectMenu } from '../../components/selectMenu'
import { clock, fmtBytes, fmtCount } from './format'
import { breakable } from '../breakable'
import { VirtualRows } from './virtualRows'
import type { HeapDiffRow } from '../../../shared/gcdumpReport'

const ROW = 26

export interface HeapHooks {
  take(): void
  compare(before: string, after: string): void
}

/** Two dotnet-gcdump snapshots and what changed between them, by type. */
export class HeapView {
  readonly el = h('div', { class: 'prof-heap', id: 'files-prof-heap' })
  private readonly before = h('select', { class: 'files-tool-select', id: 'files-prof-heap-before', 'aria-label': 'Baseline snapshot' })
  private readonly after = h('select', { class: 'files-tool-select', id: 'files-prof-heap-after', 'aria-label': 'Compare snapshot' })
  readonly take = h('button', { class: 'btn small', type: 'button', id: 'files-prof-heap-take' }, 'Take snapshot')
  private readonly summary = h('div', { class: 'prof-kpis', id: 'files-prof-heap-summary' })
  private readonly list = new VirtualRows<HeapDiffRow>(ROW, (row) => this.row(row))
  private readonly note = h('div', { class: 'prof-muted prof-pad', id: 'files-prof-heap-note' })

  constructor(private readonly hooks: HeapHooks) {
    this.take.addEventListener('click', () => hooks.take())
    const changed = (): void => { if (this.before.value && this.after.value && this.before.value !== this.after.value) hooks.compare(this.before.value, this.after.value) }
    this.before.addEventListener('change', changed)
    this.after.addEventListener('change', changed)
    const head = h('div', { class: 'prof-hot-row heap head' }, h('span', {}, 'Type'), h('span', { class: 'r' }, 'Before'), h('span', { class: 'r' }, 'After'), h('span', { class: 'r' }, 'Change'), h('span', { class: 'r' }, 'Size change'))
    this.el.append(
      h('div', { class: 'prof-heap-head' }, h('span', { class: 'prof-muted' }, 'Baseline'), selectMenu(this.before), h('span', { class: 'prof-muted' }, 'Compare'), selectMenu(this.after), h('span', { class: 'prof-grow' }), this.take),
      this.summary, this.note, head, this.list.el)
    this.setSnapshots([])
  }

  setSnapshots(snapshots: readonly HeapInfo[], picked?: { before: string; after: string }): void {
    const fill = (select: HTMLSelectElement, value: string): void => {
      select.replaceChildren(...snapshots.map((s) => h('option', { value: s.id }, `${s.label} · ${clock(s.at)} · ${s.megabytes} MB`)))
      if (value) select.value = value
    }
    const afterId = picked?.after ?? snapshots[snapshots.length - 1]?.id ?? ''
    const beforeId = picked?.before ?? (snapshots.length > 1 ? snapshots[snapshots.length - 2].id : '')
    fill(this.before, beforeId)
    fill(this.after, afterId)
    if (snapshots.length < 2) {
      this.summary.replaceChildren()
      this.list.setItems([])
      this.note.textContent = snapshots.length === 0 ? 'Take a snapshot now, use the app, then take another to compare.' : 'Take a second snapshot to compare against this one.'
    }
  }

  repaint(): void {
    this.list.paint()
  }

  setBusy(busy: boolean): void {
    this.take.disabled = busy
    this.take.textContent = busy ? 'Taking snapshot…' : 'Take snapshot'
  }

  setDiff(diff: HeapDiff | null, message = ''): void {
    this.note.textContent = message
    if (!diff) {
      this.summary.replaceChildren()
      this.list.setItems([])
      return
    }
    const kpi = (id: string, label: string, text: string, tone: string): HTMLElement => h('div', { class: 'prof-kpi' }, h('small', {}, label), h('strong', { id, class: tone }, text))
    this.summary.replaceChildren(
      kpi('files-prof-heap-delta', 'Heap change', fmtBytes(diff.bytesDelta, true), diff.bytesDelta > 0 ? 'up' : diff.bytesDelta < 0 ? 'down' : ''),
      kpi('files-prof-heap-added', 'Objects added', diff.objectsAdded.toLocaleString('en-US'), ''))
    this.list.setItems(diff.rows)
    if (diff.rows.length === 0) this.note.textContent = 'Nothing changed between these snapshots.'
  }

  private row(row: HeapDiffRow): HTMLElement {
    const tone = row.countDelta > 0 ? 'up' : row.countDelta < 0 ? 'down' : ''
    return h('div', { class: 'prof-hot-row heap', 'data-type': row.name },
      h('span', { class: 'prof-mono', title: row.name }, ...breakable(row.name)),
      h('span', { class: 'r' }, fmtCount(row.countBefore)),
      h('span', { class: 'r' }, fmtCount(row.countAfter)),
      h('span', { class: `r ${tone}` }, fmtCount(row.countDelta, true)),
      h('span', { class: `r ${tone}` }, fmtBytes(row.bytesDelta, true)))
  }
}
