import type { CounterSample } from '../../../shared/dotnetCounters'
import { h } from '../../dom'

const POINTS = 60
const W = 450
const H = 90
const NS = 'http://www.w3.org/2000/svg'

interface Chart {
  root: HTMLElement
  paths: SVGPathElement[]
  max: HTMLElement
  value: HTMLElement
}

/** Live CPU, working set and GC charts. Each sample moves existing paths and text; no node is rebuilt. */
export class CountersView {
  readonly el = h('div', { class: 'prof-counters', id: 'files-prof-counters' })
  private readonly status = h('span', { class: 'prof-muted', id: 'files-prof-counter-status' }, 'Pick a process to see live counters.')
  readonly pause = h('button', { class: 'btn small', type: 'button', id: 'files-prof-pause' }, 'Pause')
  private readonly kpis = new Map<string, HTMLElement>()
  private readonly charts: Record<'cpu' | 'memory' | 'gc', Chart>
  private samples: CounterSample[] = []

  constructor() {
    const kpi = (key: string, label: string): HTMLElement => {
      const value = h('strong', { id: `files-prof-kpi-${key}` }, '–')
      this.kpis.set(key, value)
      return h('div', { class: 'prof-kpi' }, h('small', {}, label), value)
    }
    this.charts = {
      cpu: this.chart('CPU', 'cpu', 1),
      memory: this.chart('Working set', 'memory', 1),
      gc: this.chart('GC collections per second', 'gc', 3)
    }
    this.el.append(
      h('div', { class: 'prof-counters-head' }, this.status, h('span', { class: 'prof-grow' }), this.pause),
      h('div', { class: 'prof-kpis' }, kpi('cpu', 'CPU'), kpi('memory', 'Working set'), kpi('gc2', 'Gen 2 GCs'), kpi('alloc', 'Allocations')),
      h('div', { class: 'prof-plots' }, ...Object.values(this.charts).map((chart) => chart.root))
    )
  }

  private chart(title: string, key: string, lines: number): Chart {
    const svg = document.createElementNS(NS, 'svg')
    svg.setAttribute('viewBox', `0 0 ${W} ${H}`)
    svg.setAttribute('preserveAspectRatio', 'none')
    svg.setAttribute('role', 'img')
    svg.setAttribute('aria-label', title)
    const paths: SVGPathElement[] = []
    for (let i = 0; i < lines; i++) {
      const path = document.createElementNS(NS, 'path')
      path.setAttribute('class', `prof-line l${i}`)
      path.setAttribute('fill', 'none')
      svg.append(path)
      paths.push(path)
    }
    const value = h('strong', { id: `files-prof-chart-${key}` }, '–')
    const max = h('span', {}, '')
    const root = h('div', { class: 'prof-plot' }, h('div', { class: 'prof-plot-head' }, h('b', {}, title), h('span', { class: 'prof-grow' }), value), svg as unknown as Node, h('div', { class: 'prof-axis' }, h('span', {}, '60 s ago'), max, h('span', {}, 'now')))
    return { root, paths, max, value }
  }

  setStatus(text: string): void {
    this.status.textContent = text
  }

  setPaused(paused: boolean): void {
    this.pause.textContent = paused ? 'Resume' : 'Pause'
  }

  clear(): void {
    this.samples = []
    this.render()
  }

  push(fresh: readonly CounterSample[]): void {
    if (fresh.length === 0) return
    this.samples = [...this.samples, ...fresh].slice(-POINTS)
    this.render()
  }

  private line(values: number[], max: number): string {
    return values.map((v, i) => `${i === 0 ? 'M' : 'L'}${(i * W / Math.max(1, POINTS - 1)).toFixed(1)} ${(H - 4 - (H - 8) * Math.min(1, v / max)).toFixed(1)}`).join(' ')
  }

  private render(): void {
    const last = this.samples[this.samples.length - 1]
    const series = (key: 'cpu' | 'memory' | 'gc0' | 'gc1' | 'gc2' | 'alloc'): number[] => this.samples.map((s) => s[key] ?? 0)
    const top = (values: number[], floor: number): number => Math.max(floor, ...values) * 1.15
    const cpu = series('cpu')
    const memory = series('memory')
    const cpuMax = top(cpu, 10)
    const memMax = top(memory, 50)
    const gc = [series('gc0'), series('gc1'), series('gc2')]
    const gcMax = top(gc.flat(), 2)
    this.charts.cpu.paths[0].setAttribute('d', this.line(cpu, cpuMax))
    this.charts.memory.paths[0].setAttribute('d', this.line(memory, memMax))
    gc.forEach((values, i) => this.charts.gc.paths[i].setAttribute('d', this.line(values, gcMax)))
    this.charts.cpu.max.textContent = `max ${cpuMax.toFixed(0)}%`
    this.charts.memory.max.textContent = `max ${memMax.toFixed(0)} MB`
    this.charts.gc.max.textContent = `max ${gcMax.toFixed(0)}/s`
    const text = (value: number | undefined, unit: string, digits = 0): string => (value === undefined ? '–' : `${value.toFixed(digits)}${unit}`)
    this.kpis.get('cpu')!.textContent = text(last?.cpu, '%')
    this.kpis.get('memory')!.textContent = text(last?.memory, ' MB')
    this.kpis.get('gc2')!.textContent = last ? `${this.samples.slice(-60).reduce((sum, sample) => sum + (sample.gc2 ?? 0), 0).toFixed(0)} / min` : '\u2013'
    this.kpis.get('alloc')!.textContent = text(last?.alloc, ' MB/s', 0)
    this.charts.cpu.value.textContent = this.kpis.get('cpu')!.textContent
    this.charts.memory.value.textContent = this.kpis.get('memory')!.textContent
    this.charts.gc.value.textContent = last ? `${text(last.gc0, '')} / ${text(last.gc1, '')} / ${text(last.gc2, '')}` : '–'
  }
}
