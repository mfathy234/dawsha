import { h } from '../dom'

const SVG = 'http://www.w3.org/2000/svg'
const reduced = (): boolean => window.matchMedia('(prefers-reduced-motion: reduce)').matches

function svg<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string | number>, ...children: SVGElement[]): SVGElementTagNameMap[K] {
  const node = document.createElementNS(SVG, tag)
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, String(value))
  node.append(...children)
  return node
}

export interface Column {
  value: number
  label: string
  title: string
}

/** Columns that grow in from the baseline; `highlight` marks one (today, this hour). */
export function columnChart(columns: readonly Column[], options: { highlight?: number; height?: number; ariaLabel: string }): HTMLElement {
  const max = Math.max(1, ...columns.map(column => column.value))
  return h('div', { class: 'hc-columns', role: 'img', 'aria-label': options.ariaLabel, style: `--hc-height:${options.height ?? 120}px` },
    ...columns.map((column, index) => h('div', { class: `hc-col${index === options.highlight ? ' on' : ''}${column.value === 0 ? ' zero' : ''}`, title: column.title },
      h('div', { class: 'hc-track' }, h('div', { class: 'hc-bar', style: `height:${Math.max(column.value > 0 ? 4 : 0, (column.value / max) * 100).toFixed(1)}%;--i:${index}` })),
      h('span', { class: 'hc-label', 'aria-hidden': 'true' }, column.label))))
}

/** A tiny line of the day's activity for a stat tile. */
export function sparkline(values: readonly number[], ariaLabel: string): SVGSVGElement {
  const width = 120
  const height = 28
  const max = Math.max(1, ...values)
  const step = values.length > 1 ? width / (values.length - 1) : width
  const points = values.map((value, index) => `${(index * step).toFixed(1)},${(height - 2 - (value / max) * (height - 4)).toFixed(1)}`)
  const line = svg('polyline', { points: points.join(' '), class: 'hc-spark-line', fill: 'none' })
  const area = svg('polygon', { points: `0,${height} ${points.join(' ')} ${width},${height}`, class: 'hc-spark-area' })
  const chart = svg('svg', { viewBox: `0 0 ${width} ${height}`, class: 'hc-spark', preserveAspectRatio: 'none', role: 'img', 'aria-label': ariaLabel }, area, line)
  return chart
}

export interface Slice {
  label: string
  value: number
  color: string
}

/** A ring split by share, drawn in on first show, with a figure in the middle. */
export function donut(slices: readonly Slice[], center: { value: string; caption: string }, ariaLabel: string): HTMLElement {
  const radius = 42
  const length = 2 * Math.PI * radius
  const total = slices.reduce((sum, slice) => sum + slice.value, 0)
  const gap = slices.length > 1 ? 2 : 0
  let offset = 0
  const arcs = slices.map((slice, index) => {
    const part = total > 0 ? (slice.value / total) * length : 0
    const arc = svg('circle', {
      cx: 50, cy: 50, r: radius, fill: 'none', stroke: slice.color, 'stroke-width': 12, class: 'hc-arc',
      'stroke-dasharray': `${Math.max(0, part - gap).toFixed(2)} ${length.toFixed(2)}`, 'stroke-dashoffset': (-offset).toFixed(2),
      style: `--len:${length.toFixed(2)};--i:${index}`
    })
    offset += part
    return arc
  })
  const base = svg('circle', { cx: 50, cy: 50, r: radius, fill: 'none', class: 'hc-ring-base', 'stroke-width': 12 })
  return h('div', { class: 'hc-donut', role: 'img', 'aria-label': ariaLabel },
    svg('svg', { viewBox: '0 0 100 100', class: 'hc-donut-svg' }, base, ...arcs),
    h('div', { class: 'hc-donut-center' }, h('strong', {}, center.value), h('span', {}, center.caption)))
}

/** A progress ring, 0 to 1, for the focus timer. */
export function progressRing(progress: number, size = 132): { el: SVGSVGElement; set(progress: number): void } {
  const radius = 44
  const length = 2 * Math.PI * radius
  const bar = svg('circle', { cx: 50, cy: 50, r: radius, fill: 'none', class: 'hc-ring-bar', 'stroke-width': 7, 'stroke-linecap': 'round', 'stroke-dasharray': length.toFixed(2), transform: 'rotate(-90 50 50)' })
  const el = svg('svg', { viewBox: '0 0 100 100', width: size, height: size, class: 'hc-ring', 'aria-hidden': 'true' },
    svg('circle', { cx: 50, cy: 50, r: radius, fill: 'none', class: 'hc-ring-base', 'stroke-width': 7 }), bar)
  const set = (value: number): void => bar.setAttribute('stroke-dashoffset', (length * (1 - Math.max(0, Math.min(1, value)))).toFixed(2))
  set(progress)
  return { el, set }
}

// Keyed by name, not element: widgets rebuild their nodes, and a figure should count on from what it last showed.
const shown = new Map<string, number>()

/** Writes a number into `el`, counting from what `key` showed before (or 0) unless motion is reduced. */
export function countUp(el: HTMLElement, key: string, value: number, format: (value: number) => string): void {
  const from = shown.get(key) ?? 0
  shown.set(key, value)
  if (reduced() || from === value) { el.textContent = format(value); return }
  const start = performance.now()
  const duration = 700
  const tick = (now: number): void => {
    const t = Math.min(1, (now - start) / duration)
    const eased = 1 - (1 - t) ** 3
    el.textContent = format(from + (value - from) * eased)
    if (t < 1 && shown.get(key) === value) requestAnimationFrame(tick)
    else if (shown.get(key) === value) el.textContent = format(value)
  }
  requestAnimationFrame(tick)
}
