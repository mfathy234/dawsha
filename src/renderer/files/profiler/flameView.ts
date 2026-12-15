import { FlameModel, type FlameBox } from '../../../shared/flameModel'
import { FRAME_KIND_LABEL, type FlameData, type FrameKind } from '../../../shared/speedscope'
import { h } from '../../dom'
import { fmtMs } from './format'

const ROW = 20
const TOKENS: Record<FrameKind, string> = { 0: '--accent', 1: '--st-working', 2: '--term-warn', 3: '--text-3' }

export interface FlameHooks {
  /** Opens the source of an app frame when it can be found. */
  source(frame: string): void
}

/** The flame graph, drawn natively on a canvas in the app's colours: zoom, search, details and keys. */
export class FlameView {
  readonly el = h('div', { class: 'prof-flame', id: 'files-prof-flame' })
  private readonly canvas = h('canvas', { class: 'prof-flame-canvas', id: 'files-prof-canvas', tabindex: '0', role: 'img', 'aria-label': 'Flame graph' })
  private readonly search = h('input', { class: 'prof-search', id: 'files-prof-search', type: 'search', placeholder: 'Search frames', 'aria-label': 'Search frames' })
  private readonly reset = h('button', { class: 'btn small', id: 'files-prof-reset', type: 'button', hidden: true, onClick: () => this.zoom(0) }, 'Reset zoom')
  private readonly info = h('div', { class: 'prof-flame-info', id: 'files-prof-info' })
  private readonly note = h('div', { class: 'prof-note', id: 'files-prof-truncated', hidden: true }, 'Small branches are folded to keep this view fast; the hot-spot table still lists the biggest methods.')
  private readonly buckets = new Map<number, FlameBox[]>()
  private model: FlameModel | null = null
  private root = 0
  private selected = -1
  private matches = new Set<number>()
  private searchTimer = 0
  private width = 0

  constructor(private readonly hooks: FlameHooks) {
    const legend = h('div', { class: 'prof-legend' }, ...([0, 1, 2, 3] as FrameKind[]).map((kind) => h('span', { class: `prof-legend-item k${kind}` }, FRAME_KIND_LABEL[kind])))
    this.el.append(h('div', { class: 'prof-flame-tools' }, legend, this.search, this.reset), this.note, this.canvas, this.info)
    this.search.addEventListener('input', () => {
      window.clearTimeout(this.searchTimer)
      this.searchTimer = window.setTimeout(() => this.applySearch(), 150)
    })
    this.canvas.addEventListener('click', (event) => this.pick(event, false))
    this.canvas.addEventListener('dblclick', (event) => this.pick(event, true))
    this.canvas.addEventListener('mousemove', (event) => { this.canvas.title = this.titleAt(event) })
    this.canvas.addEventListener('keydown', (event) => this.onKey(event))
    this.renderInfo()
  }

  setData(data: FlameData | null): void {
    this.model = data && data.rows.length > 0 ? new FlameModel(data) : null
    this.root = 0
    this.selected = -1
    this.matches = new Set()
    this.search.value = ''
    this.note.hidden = !data?.truncated
    this.reset.hidden = true
    this.draw()
    this.renderInfo()
  }

  /** Redraws at the current width; the pane calls it when it becomes visible or is resized. */
  draw(): void {
    const width = Math.max(200, Math.floor(this.el.clientWidth || this.width || 600))
    this.width = width
    const model = this.model
    const dpr = window.devicePixelRatio || 1
    const rows = model ? model.height(this.root) : 1
    const height = rows * ROW + 2
    this.canvas.width = Math.floor(width * dpr)
    this.canvas.height = Math.floor(height * dpr)
    this.canvas.style.width = `${width}px`
    this.canvas.style.height = `${height}px`
    const ctx = this.canvas.getContext('2d')
    if (!ctx || !model) return
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx.clearRect(0, 0, width, height)
    const style = getComputedStyle(this.canvas)
    const fills = ([0, 1, 2, 3] as FrameKind[]).map((kind) => style.getPropertyValue(TOKENS[kind]).trim() || '#888')
    const ink = style.getPropertyValue('--on-accent').trim() || '#04261b'
    const focus = style.getPropertyValue('--text').trim() || '#fff'
    ctx.font = `11px ${style.getPropertyValue('--font-ui').trim() || 'sans-serif'}`
    ctx.textBaseline = 'middle'
    const boxes = model.layout(this.root, width, 1)
    this.buckets.clear()
    const searching = this.matches.size > 0
    for (const box of boxes) {
      const list = this.buckets.get(box.depth)
      if (list) list.push(box)
      else this.buckets.set(box.depth, [box])
      const y = box.depth * ROW
      ctx.globalAlpha = searching && !this.matches.has(box.node) ? 0.25 : 1
      ctx.fillStyle = fills[model.kind(box.node)] ?? fills[3]
      ctx.fillRect(box.x, y, Math.max(0, box.w - 1), ROW - 1)
      const label = box.w > 24 ? fittingLabel(ctx, model.name(box.node), box.w - 8) : ''
      if (label) {
        ctx.fillStyle = ink
        ctx.fillText(label, box.x + 4, y + ROW / 2)
      }
      if (box.node === this.selected) {
        ctx.globalAlpha = 1
        ctx.strokeStyle = focus
        ctx.lineWidth = 2
        ctx.strokeRect(box.x + 1, y + 1, Math.max(0, box.w - 3), ROW - 3)
      }
    }
    ctx.globalAlpha = 1
    for (const list of this.buckets.values()) list.sort((a, b) => a.x - b.x)
  }

  private at(event: MouseEvent): number {
    const rect = this.canvas.getBoundingClientRect()
    const x = event.clientX - rect.left
    const list = this.buckets.get(Math.floor((event.clientY - rect.top) / ROW))
    if (!list) return -1
    let low = 0
    let high = list.length - 1
    while (low <= high) {
      const mid = (low + high) >> 1
      if (x < list[mid].x) high = mid - 1
      else if (x >= list[mid].x + list[mid].w) low = mid + 1
      else return list[mid].node
    }
    return -1
  }

  private titleAt(event: MouseEvent): string {
    const node = this.at(event)
    return node < 0 || !this.model ? '' : `${this.model.name(node)} · ${fmtMs(this.model.total(node))} total, ${fmtMs(this.model.self(node))} self`
  }

  private pick(event: MouseEvent, zoom: boolean): void {
    const node = this.at(event)
    this.canvas.focus()
    if (node < 0) return
    this.select(node)
    if (zoom) this.zoom(node)
  }

  private select(node: number): void {
    this.selected = node
    this.draw()
    this.renderInfo()
  }

  private zoom(node: number): void {
    this.root = node
    this.reset.hidden = node === 0
    this.draw()
    this.renderInfo()
  }

  private applySearch(): void {
    this.matches = this.model ? this.model.search(this.search.value) : new Set()
    this.draw()
  }

  private onKey(event: KeyboardEvent): void {
    const model = this.model
    if (!model) return
    const current = this.selected < 0 ? this.root : this.selected
    let next: number | null = null
    if (event.key === 'ArrowLeft') next = model.sibling(current, -1)
    else if (event.key === 'ArrowRight') next = model.sibling(current, 1)
    else if (event.key === 'ArrowUp') next = current === this.root ? null : model.parent(current)
    else if (event.key === 'ArrowDown') next = model.firstChild(current)
    else if (event.key === 'Enter') { event.preventDefault(); this.zoom(current); return } else if (event.key === 'Escape') {
      if (this.root !== 0) { event.stopPropagation(); this.zoom(0) }
      return
    } else return
    event.preventDefault()
    if (next !== null) this.select(next)
  }

  private renderInfo(): void {
    const model = this.model
    if (!model) {
      this.info.replaceChildren(h('span', { class: 'prof-muted' }, 'Record CPU or pick a trace to see where the time goes.'))
      return
    }
    if (this.selected < 0) {
      this.info.replaceChildren(h('span', { class: 'prof-muted' }, 'Select a frame to see its time. Double-click or press Enter to zoom in.'))
      return
    }
    const node = this.selected
    const share = (model.total(node) / model.total(0)) * 100
    const parts: Array<HTMLElement | string> = [
      h('b', { id: 'files-prof-frame' }, model.name(node)),
      h('span', { class: 'prof-muted' }, `${fmtMs(model.total(node))} total · ${fmtMs(model.self(node))} self · ${share.toFixed(1)}% of samples · ${FRAME_KIND_LABEL[model.kind(node) as FrameKind]}`),
      h('span', { class: 'prof-grow' }),
      h('button', { class: 'btn small', type: 'button', id: 'files-prof-zoom', onClick: () => this.zoom(node) }, 'Zoom to frame')
    ]
    if (model.kind(node) === 0) parts.push(h('button', { class: 'btn small', type: 'button', id: 'files-prof-source', onClick: () => this.hooks.source(model.name(node)) }, 'Go to source'))
    this.info.replaceChildren(...parts)
  }
}

function fittingLabel(ctx: CanvasRenderingContext2D, name: string, room: number): string {
  if (ctx.measureText(name).width <= room) return name
  const method = name.replace(/\(.*$/, '')
  const short = method.slice(method.lastIndexOf('.') + 1)
  return short && ctx.measureText(short).width <= room ? short : ''
}
