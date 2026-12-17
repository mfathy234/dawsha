import { computeTextDiff, type TextDiffLine } from '../../shared/devTools'
import { h } from '../dom'
import { copyToClipboard } from './toolCopy'
import { debounced } from './toolPage'

const MAX_TEXT_CHARS = 2_000_000
const MARK = { same: ' ', del: '-', add: '+' } as const

function row(line: TextDiffLine): HTMLElement {
  return h('div', { class: 'hx-df-row', 'data-kind': line.type },
    h('span', { class: 'hx-df-num' }, line.leftNumber === null ? '' : String(line.leftNumber)),
    h('span', { class: 'hx-df-num' }, line.rightNumber === null ? '' : String(line.rightNumber)),
    h('span', { class: 'hx-df-mark', 'aria-hidden': 'true' }, MARK[line.type]),
    h('span', { class: 'hx-df-text', dir: 'auto' }, line.line === '' ? ' ' : line.line))
}

function buildDiffPage(): HTMLElement {
  const options = { ignoreWhitespace: false, ignoreCase: false }
  const area = (id: string, label: string): HTMLTextAreaElement => h('textarea', { class: 'hx-tool-area hx-df-area', id, spellcheck: 'false', 'aria-label': label, placeholder: label, dir: 'auto', maxlength: String(MAX_TEXT_CHARS) })
  const left = area('hx-df-left', 'Left text')
  const right = area('hx-df-right', 'Right text')
  const summary = h('p', { class: 'hx-tool-note', id: 'hx-df-summary', role: 'status' })
  const output = h('div', { class: 'hx-df-out', id: 'hx-df-out', role: 'table', 'aria-label': 'Differences' })
  const toggle = (id: string, label: string, key: keyof typeof options): HTMLButtonElement => {
    const b = h('button', { class: 'btn', type: 'button', id, 'aria-pressed': 'false', onClick: () => { options[key] = !options[key]; b.setAttribute('aria-pressed', String(options[key])); run() } }, label)
    return b
  }

  function run(): void {
    if (left.value === '' && right.value === '') {
      summary.textContent = 'Paste text on both sides to compare it.'
      output.replaceChildren()
      return
    }
    const result = computeTextDiff(left.value, right.value, options)
    summary.textContent = result.added === 0 && result.removed === 0 ? 'The two texts are the same.' : `+${result.added} added, -${result.removed} removed, ${result.unchanged} unchanged`
    output.replaceChildren(...result.lines.map(row))
  }
  const later = debounced(run, 200)
  left.addEventListener('input', later)
  right.addEventListener('input', later)
  const unified = (): string => computeTextDiff(left.value, right.value, options).lines.map((l) => `${MARK[l.type]}${l.line}`).join('\n')

  const column = (title: string, el: HTMLTextAreaElement): HTMLElement => h('div', { class: 'hx-tool-col' }, h('div', { class: 'hx-tool-sub' }, h('h3', {}, title)), el)

  return h('div', { class: 'hx-tool hx-page' },
    h('div', { class: 'hx-page-head hx-tool-head' }, h('h2', {}, 'Text diff'), h('span', { class: 'hx-muted hx-tool-sub-note' }, 'compare two texts line by line'), h('span', { class: 'hx-grow' }),
      toggle('hx-df-ws', 'Ignore whitespace', 'ignoreWhitespace'),
      toggle('hx-df-case', 'Ignore case', 'ignoreCase'),
      h('button', { class: 'btn', type: 'button', id: 'hx-df-swap', onClick: () => { const t = left.value; left.value = right.value; right.value = t; run() } }, 'Swap'),
      h('button', { class: 'btn', type: 'button', id: 'hx-df-copy', onClick: () => void copyToClipboard(unified(), 'Diff copied.') }, 'Copy diff'),
      h('button', { class: 'btn ghost', type: 'button', id: 'hx-df-clear', onClick: () => { left.value = ''; right.value = ''; run(); left.focus() } }, 'Clear')),
    h('div', { class: 'hx-page-body hx-tool-body' }, h('div', { class: 'hx-tool-two' }, column('Left', left), column('Right', right)), summary, output))
}

export const diffPage = (): HTMLElement => h('div', { class: 'hx-diff-page hx-sectioned' }, buildDiffPage())
