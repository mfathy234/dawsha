import { formatUptime, visiblePorts, type DevPort } from '../../shared/devPorts'
import {
  graphCeiling, HISTORY_RANGES, linePath, SAMPLE_INTERVAL_MS, seriesStats, SERIES_POINTS, ServiceHistory, sparkPoints, type Reading
} from '../../shared/serviceHistory'
import type { LiveSnapshot } from '../../shared/processSample'
import type { ServiceResources } from '../../shared/serviceResources'
import { api } from '../api'
import { selectMenu, syncSelectMenu } from '../components/selectMenu'
import { devPortsStore } from '../devPorts/devPortsStore'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { SERVICE_ICONS } from './serviceIcons'
import './servicesPerformance.css'

interface Item {
  key: string
  name: string
  kind: string
  port: number | null
  pid: number | null
  containerId: string | null
  startedAt: number | null
  detail: string
}

const SVG = 'http://www.w3.org/2000/svg'
const WIDTH = 450
const HEIGHT = 150
const DB_PORTS = new Set([1433, 5432, 3306, 27017])
const svgEl = <K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string> = {}): SVGElementTagNameMap[K] => {
  const node = document.createElementNS(SVG, tag)
  for (const [name, value] of Object.entries(attrs)) node.setAttribute(name, value)
  return node
}

interface Graph {
  el: HTMLElement
  latest: HTMLElement
  peak: HTMLElement
  average: HTMLElement
  area: SVGPathElement
  line: SVGPolylineElement
  dot: SVGCircleElement
  unit: string
  step: number
  digits: number
  pick(sample: { cpu: number | null; memoryMB: number }): number | null
}

function createGraph(kind: 'cpu' | 'memory'): Graph {
  const cpu = kind === 'cpu'
  const id = `svc-grad-${kind}`
  const area = svgEl('path', { fill: `url(#${id})` })
  const line = svgEl('polyline', { fill: 'none', stroke: 'currentColor', 'stroke-width': '2', 'vector-effect': 'non-scaling-stroke', 'stroke-linejoin': 'round' })
  const dot = svgEl('circle', { r: '3.2', fill: 'currentColor', cx: String(WIDTH), cy: String(HEIGHT) })
  const grid = svgEl('path', { d: [0, 1, 2, 3, 4].map((i) => `M0 ${4 + i * 35.25}H${WIDTH}`).join(''), fill: 'none', stroke: 'var(--line)', 'stroke-dasharray': '4 4', 'vector-effect': 'non-scaling-stroke' })
  const defs = svgEl('defs')
  const gradient = svgEl('linearGradient', { id, x2: '0', y2: '1' })
  gradient.append(svgEl('stop', { 'stop-color': 'currentColor', 'stop-opacity': '.34' }), svgEl('stop', { offset: '1', 'stop-color': 'currentColor', 'stop-opacity': '.018' }))
  defs.append(gradient)
  const plot = svgEl('svg', { class: 'svc-plot', viewBox: `0 0 ${WIDTH} ${HEIGHT}`, preserveAspectRatio: 'none', 'aria-hidden': 'true' })
  plot.append(defs, grid, area, line, dot)
  const latest = h('strong', {})
  const peak = h('span', { class: 'svc-mut' })
  const average = h('span', { class: 'svc-mut' })
  const el = h('div', { class: `svc-graph ${cpu ? 'cpu' : 'mem'}`, 'data-graph': kind },
    h('div', { class: 'svc-graph-head' }, icon(cpu ? SERVICE_ICONS.cpu : SERVICE_ICONS.memory), h('b', {}, cpu ? 'CPU usage' : 'Memory'), peak),
    h('div', { class: 'svc-graph-value' }, latest, average),
    h('div', { class: 'svc-chart' }, plot),
    h('div', { class: 'svc-axis' }))
  return {
    el, latest, peak, average, area, line, dot, unit: cpu ? '%' : ' MB', step: cpu ? 10 : 50, digits: cpu ? 1 : 0,
    pick: (sample) => (cpu ? sample.cpu : sample.memoryMB)
  }
}

/**
 * Live CPU and memory per local service. Sampling runs only while this tab is on screen, the window is visible and the
 * view is not paused; each tick updates the existing nodes and one polyline per graph, and nothing is persisted.
 */
export class PerformanceTab {
  readonly el = h('div', { class: 'svc-monitor' })
  private readonly history = new ServiceHistory()
  private items: Item[] = []
  private selected = ''
  private range = 0
  private paused = false
  private running = false
  private timer: number | undefined
  private busy = false
  private snapshot: LiveSnapshot = { at: 0, processes: [], containers: [] }
  private containers: ServiceResources['containers'] = []
  private listKey = ''
  private filter = ''
  private readonly search = h('input', { type: 'search', placeholder: 'Filter services', 'aria-label': 'Filter services', onInput: () => { this.filter = this.search.value.trim().toLowerCase(); this.paintList() } })
  private readonly rangeSelect = h('select', { 'aria-label': 'Time range', onChange: () => { this.range = this.rangeSelect.selectedIndex; this.paintGraphs() } },
    ...HISTORY_RANGES.map((r) => h('option', { value: r.label }, r.label)))
  private readonly pause = h('button', { type: 'button', class: 'btn small', onClick: () => this.setPaused(!this.paused) })
  private readonly list = h('div', { class: 'svc-mon-list' })
  private readonly count = h('div', { class: 'svc-mon-label' })
  private readonly empty = h('p', { class: 'svc-note', role: 'status' })
  private readonly title = h('h3', {})
  private readonly sub = h('p', { class: 'svc-mut' })
  private readonly live = h('span', { class: 'svc-mut' })
  private readonly state = h('span', { class: 'svc-live' }, 'Listening')
  private readonly cpu = createGraph('cpu')
  private readonly memory = createGraph('memory')
  private readonly details = h('dl', { class: 'svc-mon-details' })
  private readonly open = h('button', { type: 'button', class: 'btn small', hidden: true }, icon(SERVICE_ICONS.database), 'Open database')
  private readonly main = h('div', { class: 'svc-mon-main' },
    h('div', { class: 'svc-mon-head' }, this.title, h('span', { class: 'svc-mon-live' }, this.state, this.live)),
    this.sub, h('div', { class: 'svc-graphs' }, this.cpu.el, this.memory.el),
    h('div', { class: 'svc-mon-row' }, h('h4', {}, 'Details'), this.open), this.details)
  private readonly onVisibility = (): void => {
    if (document.hidden) this.halt()
    else if (this.active) this.begin()
  }
  private active = false
  private readonly unlisten: () => void

  constructor(private readonly goToDatabases: () => void) {
    this.open.addEventListener('click', () => this.goToDatabases())
    this.el.append(
      h('div', { class: 'svc-tools svc-mon-tools' }, selectMenu(this.rangeSelect), this.pause,
        h('button', { type: 'button', class: 'btn small icon-only', 'aria-label': 'Refresh', title: 'Refresh', onClick: () => this.refreshList() }, icon(ICONS.refresh))),
      h('div', { class: 'svc-mon-body' },
        h('aside', { class: 'svc-mon-side' }, this.count, this.search, this.list, this.empty), this.main))
    this.cpu.el.querySelector('.svc-axis')!.append(...this.axis())
    this.memory.el.querySelector('.svc-axis')!.append(...this.axis())
    this.paintPause()
    this.unlisten = devPortsStore.listen(() => { if (this.active) this.refreshList() })
    document.addEventListener('visibilitychange', this.onVisibility)
  }

  private axis(): HTMLElement[] { return [...HISTORY_RANGES[this.range].ticks, 'Now'].map((tick) => h('span', {}, tick)) }

  /** Called whenever the Services view or its tab changes, and when the container list refreshes. */
  show(visible: boolean, containers?: ServiceResources['containers']): void {
    if (containers) this.containers = containers
    if (visible === this.active) { if (visible) this.refreshList(); return }
    this.active = visible
    if (visible) {
      this.refreshList()
      this.begin()
    } else this.halt()
  }

  dispose(): void {
    this.halt()
    this.unlisten()
    document.removeEventListener('visibilitychange', this.onVisibility)
  }

  private begin(): void {
    if (this.running || this.paused || document.hidden || !this.active) return
    this.running = true
    void this.tick()
  }

  private halt(): void {
    this.running = false
    window.clearTimeout(this.timer)
    this.timer = undefined
  }

  private setPaused(paused: boolean): void {
    this.paused = paused
    this.paintPause()
    if (paused) this.halt()
    else this.begin()
    this.paintHeader()
  }

  private paintPause(): void {
    this.pause.replaceChildren(icon(this.paused ? ICONS.play : ICONS.pause), this.paused ? 'Resume' : 'Pause')
  }

  private readonly itemsOf = (): Item[] => {
    const ports = devPortsStore.result?.ok ? visiblePorts(devPortsStore.result.ports, false) : []
    const seen = new Set<number>()
    const processes = ports.filter((p) => !seen.has(p.pid) && seen.add(p.pid)).map((p: DevPort): Item => ({
      key: `${p.pid}-${p.startedAt ?? 0}`, name: p.name, kind: p.run?.name ?? (p.tabId ? 'Terminal' : 'External'), port: p.port,
      pid: p.pid, containerId: null, startedAt: p.startedAt, detail: p.command
    }))
    const boxes = this.containers.filter((c) => c.state === 'running').map((c): Item => ({
      key: c.id, name: c.name, kind: c.image, port: Number(/(\d+)->/.exec(c.ports)?.[1]) || null, pid: null, containerId: c.id, startedAt: null, detail: c.ports
    }))
    return [...processes, ...boxes]
  }

  private refreshList(): void {
    this.items = this.itemsOf()
    this.paintList()
  }

  private paintList(): void {
    const shown = this.items.filter((item) => !this.filter || `${item.name} ${item.kind} ${item.port ?? ''}`.toLowerCase().includes(this.filter))
    if (!shown.some((item) => item.key === this.selected)) this.selected = shown[0]?.key ?? ''
    const key = JSON.stringify([shown.map((item) => item.key), this.selected])
    this.count.textContent = `Local services · ${this.items.length}`
    this.empty.hidden = shown.length > 0
    this.empty.textContent = this.items.length ? 'No services found.' : devPortsStore.result && !devPortsStore.result.ok
      ? devPortsStore.result.error : 'No local services detected. Start a server or a container to watch it here.'
    this.main.hidden = !this.selected
    if (key !== this.listKey) {
      this.listKey = key
      this.list.replaceChildren(...shown.map((item) => h('button', {
        type: 'button', class: 'svc-mon-item', 'data-key': item.key, 'aria-pressed': String(item.key === this.selected),
        onClick: () => { this.selected = item.key; this.listKey = ''; this.paintList(); this.paintHeader(); this.paintGraphs() }
      }, icon(item.containerId ? SERVICE_ICONS.database : SERVICE_ICONS.cpu),
      h('span', {}, h('b', {}, item.name), h('small', {}, item.kind + (item.port ? '  :' + item.port : ''))))))
    }
    this.paintHeader()
    this.paintGraphs()
  }

  private current(): Item | undefined { return this.items.find((item) => item.key === this.selected) }

  private paintHeader(): void {
    const item = this.current()
    if (!item) return
    this.title.replaceChildren(item.name, item.port ? h('span', { class: 'svc-mon-port' }, ' :' + item.port) : '')
    this.sub.textContent = [item.kind, item.pid ? `PID ${item.pid}` : item.containerId ? `Container ${item.containerId.slice(0, 12)}` : '', item.startedAt ? `Up ${formatUptime(Date.now() - item.startedAt)}` : '']
      .filter(Boolean).join('   ·   ')
    this.live.textContent = this.paused ? 'Paused' : `Live · ${SAMPLE_INTERVAL_MS / 1000}s interval`
    this.state.textContent = item.containerId ? 'Running' : 'Listening'
    this.open.hidden = !(item.port && DB_PORTS.has(item.port))
    this.details.replaceChildren(
      h('dt', {}, item.containerId ? 'Ports' : 'Command'), h('dd', {}, h('code', {}, item.detail || '—')),
      h('dt', {}, 'Source'), h('dd', {}, item.kind))
  }

  private async tick(): Promise<void> {
    if (!this.running || this.busy) return
    this.busy = true
    try { await this.sample() } finally {
      this.busy = false
      if (this.running) this.timer = window.setTimeout(() => void this.tick(), SAMPLE_INTERVAL_MS)
    }
  }

  private async sample(): Promise<void> {
    if (!this.active || this.paused || document.hidden) return
    const pids = this.items.flatMap((item) => (item.pid ? [item.pid] : []))
    const boxes = this.items.flatMap((item) => (item.containerId ? [item.containerId] : []))
    try { this.snapshot = await api.serviceMetrics(pids, boxes) } catch { return }
    const readings: Reading[] = []
    for (const item of this.items) {
      const found = item.pid ? this.snapshot.processes.find((p) => p.pid === item.pid) : this.snapshot.containers.find((c) => item.containerId && item.containerId.startsWith(c.id.slice(0, 12)))
      if (found) readings.push({ key: item.key, memoryMB: found.memoryMB, cpu: found.cpu })
    }
    this.history.record(Date.now(), readings, this.items.map((item) => item.key))
    this.paintGraphs()
    this.paintHeaderTime()
  }

  private paintHeaderTime(): void {
    const item = this.current()
    if (item?.startedAt) this.sub.textContent = this.sub.textContent?.replace(/Up .*$/, `Up ${formatUptime(Date.now() - item.startedAt)}`) ?? ''
  }

  private paintGraphs(): void {
    const item = this.current()
    const range = HISTORY_RANGES[this.range]
    const samples = item ? this.history.window(item.key, range.seconds, Date.now()) : []
    const slots = Math.min(SERIES_POINTS, Math.round((range.seconds * 1000) / (range.seconds > 300 ? SAMPLE_INTERVAL_MS * 3 : SAMPLE_INTERVAL_MS)))
    for (const graph of [this.cpu, this.memory]) {
      const values = samples.flatMap((s) => { const v = graph.pick(s); return v === null ? [] : [v] })
      const stats = seriesStats(values)
      const ceiling = graphCeiling(stats?.peak ?? 0, graph.step)
      const points = sparkPoints(values, WIDTH, HEIGHT - 5, ceiling, slots).map(([x, y]) => [x, y + 2.5] as [number, number])
      graph.line.setAttribute('points', points.map(([x, y]) => `${x},${y}`).join(' '))
      graph.area.setAttribute('d', points.length ? `${linePath(points)} V${HEIGHT}H${points[0][0]}Z` : '')
      const last = points[points.length - 1]
      graph.dot.setAttribute('cx', String(last?.[0] ?? WIDTH))
      graph.dot.setAttribute('cy', String(last?.[1] ?? HEIGHT))
      graph.dot.style.display = last ? '' : 'none'
      graph.latest.replaceChildren(stats ? stats.latest.toFixed(graph.digits) : '—', h('span', { class: 'svc-unit' }, stats ? graph.unit : ''))
      graph.peak.textContent = stats ? `Peak ${Math.round(stats.peak)}${graph.unit}` : ''
      graph.average.textContent = stats ? `Avg ${Math.round(stats.average)}${graph.unit}` : ''
      const axis = graph.el.querySelector('.svc-axis')
      if (axis) [...axis.children].forEach((node, i) => { node.textContent = [...range.ticks, 'Now'][i] ?? '' })
    }
    syncSelectMenu(this.rangeSelect)
  }
}
