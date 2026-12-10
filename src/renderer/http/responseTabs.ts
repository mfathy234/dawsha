import type { HttpResponse } from '../../shared/http/types'
import { h } from '../dom'
import { formatBytes } from './format'
import { clearCookiesFlow } from './httpClear'
import { readOnlyTable } from './kvTable'
import { segment } from './ui'

const shade = (percent: number): string => `color-mix(in srgb, var(--text) ${percent}%, transparent)`

export const TIMING_PARTS: { label: string; pick: (response: HttpResponse) => number; color: string }[] = [
  { label: 'Socket', pick: (r) => r.timing.socketMs, color: shade(14) },
  { label: 'DNS', pick: (r) => r.timing.dnsMs, color: shade(24) },
  { label: 'TCP', pick: (r) => r.timing.tcpMs, color: shade(34) },
  { label: 'TLS', pick: (r) => r.timing.tlsMs, color: shade(44) },
  { label: 'Waiting (TTFB)', pick: (r) => r.timing.ttfbMs, color: shade(30) },
  { label: 'Download', pick: (r) => r.timing.downloadMs, color: shade(54) }
]

export function timingBar(response: HttpResponse): HTMLElement {
  const total = TIMING_PARTS.reduce((sum, part) => sum + part.pick(response), 0) || 1
  return h('span', { class: 'hx-timing', title: TIMING_PARTS.map((part) => `${part.label} ${Math.round(part.pick(response) * 10) / 10} ms`).join(' · '), role: 'img', 'aria-label': `Timing, ${Math.round(response.timing.totalMs)} ms in total` }, ...TIMING_PARTS.map((part) => h('i', { style: `width:${(part.pick(response) / total) * 100}%;background:${part.color}` })))
}

export function timingTab(response: HttpResponse): HTMLElement {
  const total = TIMING_PARTS.reduce((sum, part) => sum + part.pick(response), 0) || 1
  let at = 0
  const rows = TIMING_PARTS.map((part) => {
    const ms = part.pick(response)
    const left = (at / total) * 100
    at += ms
    return h('div', { class: 'hx-timing-row' }, h('span', { style: 'color:var(--text-2)' }, part.label), h('span', { style: 'position:relative;height:6px' }, h('i', { style: `position:absolute;inset-inline-start:${left}%;width:${Math.max(1, (ms / total) * 100)}%;height:6px;border-radius:3px;background:${part.color}` })), h('span', { class: 'hx-mono', style: 'text-align:end;color:var(--text-2)' }, `${Math.round(ms * 10) / 10} ms`))
  })
  return h('div', { class: 'hx-scroll', style: 'padding:12px 14px;display:grid;gap:10px;align-content:start' }, ...rows, h('div', { class: 'hx-timing-row', style: 'border-top:1px solid var(--line);padding-top:8px' }, h('span', {}, 'Total'), h('span'), h('span', { class: 'hx-mono', style: 'text-align:end' }, `${Math.round(response.timing.totalMs)} ms`)), h('div', { class: 'hx-muted', style: 'font-size:12px' }, `${response.httpVersion} · response ${formatBytes(response.bodyBytes)}`))
}

export function headersTab(response: HttpResponse): HTMLElement {
  return h('div', { class: 'hx-scroll', style: 'user-select:text' }, readOnlyTable(response.headers.map((row) => [row.key, row.value, '']), ['Key', 'Value', '']))
}

export function cookiesTab(response: HttpResponse): HTMLElement {
  return h(
    'div',
    { class: 'hx-scroll', style: 'user-select:text' },
    h('table', { class: 'hx-kv', 'aria-label': 'Cookies' }, h('thead', {}, h('tr', {}, ...['Name', 'Value', 'Domain', 'Path', 'Expires', 'Flags'].map((text) => h('th', {}, text)))), h('tbody', {}, ...response.cookies.map((c) => h('tr', {}, ...[c.name, c.value, c.domain, c.path, c.expires ?? 'Session', [c.httpOnly ? 'HttpOnly' : '', c.secure ? 'Secure' : ''].filter(Boolean).join(', ')].map((text) => h('td', { class: 'ro' }, text)))))),
    response.cookies.length === 0 ? h('p', { class: 'hx-hint' }, 'This response set no cookies.') : null,
    h('div', { style: 'padding:8px 10px' }, h('button', { class: 'hx-ghost small', type: 'button', onClick: () => void clearCookiesFlow() }, 'Clear cookie jar…'))
  )
}

let testFilter: 'all' | 'passed' | 'failed' = 'all'

export function testsTab(response: HttpResponse, redraw: () => void): HTMLElement {
  const shown = response.tests.filter((test) => testFilter === 'all' || (testFilter === 'passed') === test.passed)
  return h(
    'div',
    { style: 'display:flex;flex-direction:column;flex:1;min-height:0' },
    h('div', { class: 'hx-subbar' }, segment([{ id: 'all', label: 'All' }, { id: 'passed', label: 'Passed' }, { id: 'failed', label: 'Failed' }] as const, testFilter, (id) => { testFilter = id; redraw() })),
    h('div', { class: 'hx-scroll', style: 'padding:6px 10px' }, ...shown.map((test) => h('div', { class: 'hx-trow' }, h('span', { class: `r ${test.passed ? 'ok' : 'bad'}` }, test.passed ? 'PASS' : 'FAIL'), h('div', {}, h('div', {}, test.name), test.error ? h('div', { class: 'msg' }, `AssertionError: ${test.error}`) : null))), response.tests.length === 0 ? h('p', { class: 'hx-hint' }, 'No tests ran. Add pm.test calls in the Scripts tab.') : null)
  )
}
