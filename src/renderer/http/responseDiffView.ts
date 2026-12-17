import { diffHttpResponses, type BodyDiffLine } from '../../shared/http/diff'
import type { HttpResponse } from '../../shared/http/types'
import { h } from '../dom'
import { formatBytes, formatMs } from './format'
import { segment } from './ui'

type Show = 'changes' | 'all'
let show: Show = 'changes'
const CONTEXT = 3

function visibleLines(lines: readonly BodyDiffLine[], mode: Show): Array<BodyDiffLine | null> {
  if (mode === 'all') return [...lines]
  const keep = new Set<number>()
  lines.forEach((line, index) => {
    if (line.type === 'same') return
    for (let at = Math.max(0, index - CONTEXT); at <= Math.min(lines.length - 1, index + CONTEXT); at++) keep.add(at)
  })
  const out: Array<BodyDiffLine | null> = []
  lines.forEach((line, index) => {
    if (keep.has(index)) out.push(line)
    else if (out[out.length - 1] !== null) out.push(null)
  })
  return out
}

const stat = (label: string, value: string, tone = ''): HTMLElement => h('div', { class: 'hx-diff-stat' }, h('span', { class: 'hx-muted' }, label), h('b', { class: tone }, value))

export function diffTab(baseline: HttpResponse, current: HttpResponse, redraw: () => void): HTMLElement {
  const diff = diffHttpResponses(baseline, current)
  const summary = h('div', { class: 'hx-diff-summary', id: 'hx-diff-summary' },
    stat('Status', diff.status.label, diff.status.changed ? 'bad' : ''),
    stat('Time', `${formatMs(diff.timing.afterMs)} (${diff.timing.label})`),
    stat('Size', `${formatBytes(diff.size.after)} (${diff.size.label})`),
    stat('Headers', diff.headers.length === 0 ? 'unchanged' : `${diff.headers.length} changed`, diff.headers.length > 0 ? 'bad' : ''),
    stat('Body', diff.body.available ? (diff.body.added + diff.body.removed === 0 ? 'unchanged' : `+${diff.body.added} -${diff.body.removed}`) : 'not compared', diff.body.added + diff.body.removed > 0 ? 'bad' : ''))
  const headers = diff.headers.length === 0 ? null : h('table', { class: 'hx-kv hx-diff-headers', 'aria-label': 'Changed headers' },
    h('thead', {}, h('tr', {}, h('th', {}, 'Header'), h('th', {}, 'Baseline'), h('th', {}, 'Now'))),
    h('tbody', {}, ...diff.headers.map((change) => h('tr', { 'data-kind': change.kind }, h('td', { class: 'ro' }, change.name), h('td', { class: 'ro before' }, change.before ?? '—'), h('td', { class: 'ro after' }, change.after ?? '—')))))
  const lines = visibleLines(diff.body.lines, show)
  const body = !diff.body.available
    ? h('p', { class: 'hx-hint' }, diff.body.note ?? '')
    : h('div', { class: 'hx-diff-body hx-mono', role: 'table', 'aria-label': 'Body changes' },
      ...(diff.body.added + diff.body.removed === 0 && show === 'changes' ? [h('p', { class: 'hx-hint' }, 'The body is the same as the baseline.')] : lines.map((line) => line === null
        ? h('div', { class: 'hx-diff-gap' }, '…')
        : h('div', { class: 'hx-diff-line', 'data-kind': line.type }, h('span', { class: 'hx-diff-mark', 'aria-hidden': 'true' }, line.type === 'add' ? '+' : line.type === 'del' ? '-' : ' '), h('span', { class: 'hx-diff-text', dir: 'auto' }, line.line === '' ? ' ' : line.line)))))
  return h('div', { class: 'hx-scroll hx-diff', id: 'hx-diff' },
    summary,
    headers,
    h('div', { class: 'hx-subbar' }, h('span', {}, 'Body, compared with the pinned baseline'), h('span', { class: 'hx-grow' }), segment([{ id: 'changes', label: 'Changes only' }, { id: 'all', label: 'Show unchanged' }] as const, show, (id) => { show = id; redraw() })),
    diff.body.available && diff.body.note ? h('p', { class: 'hx-hint' }, diff.body.note) : null,
    body)
}
