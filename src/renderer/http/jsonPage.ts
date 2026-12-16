import { MAX_DIFF_ROWS, formatJson, MAX_JSON_BYTES, WORKER_THRESHOLD, describeJsonError, parseJson, showValue, summariseChanges, type JsonChange, type JsonJob, type JsonJobResult } from '../../shared/jsonTools'
import { toast } from '../components/toast'
import { h } from '../dom'
import { codeEditor, type CodeEditor } from './codeEditor'
import { currentResponse } from './httpState'
import { startJsonJob, type RunningJob } from './jsonJobs'
import { debounced } from './toolPage'

const ROW_HEIGHT = 28
const VIRTUAL_FROM = 200
const KIND_LABEL = { added: 'added', removed: 'removed', changed: 'changed' } as const

function diffRow(change: JsonChange): HTMLElement {
  const before = change.kind === 'added' ? '' : showValue(change.before)
  const after = change.kind === 'removed' ? '' : showValue(change.after)
  return h('div', { class: 'hx-tool-diff-row', role: 'row', 'data-kind': change.kind, 'data-path': change.path },
    h('span', { title: change.path }, change.path),
    h('span', { class: 'before', title: before }, change.kind === 'added' ? '—' : before),
    h('span', { class: 'after', title: after }, change.kind === 'removed' ? '—' : after))
}

/** The changed paths, side by side. Past 200 rows only the rows in view are in the document. */
function diffTable(changes: readonly JsonChange[]): HTMLElement {
  const head = h('div', { class: 'hx-tool-diff-head', role: 'row' }, h('span', {}, 'Path'), h('span', {}, 'Original'), h('span', {}, 'Modified'))
  if (changes.length <= VIRTUAL_FROM) return h('div', { class: 'hx-tool-diff', role: 'table', 'aria-label': 'Differences' }, head, ...changes.map(diffRow))
  const windowEl = h('div', { class: 'hx-tool-diff-window' })
  const spacer = h('div', { class: 'hx-tool-diff-spacer', style: `height:${changes.length * ROW_HEIGHT}px` }, windowEl)
  const scroller = h('div', { class: 'hx-tool-diff-scroll' }, spacer)
  const paint = (): void => {
    const first = Math.max(0, Math.floor(scroller.scrollTop / ROW_HEIGHT) - 5)
    const last = Math.min(changes.length, first + Math.ceil((scroller.clientHeight || 360) / ROW_HEIGHT) + 10)
    windowEl.style.top = `${first * ROW_HEIGHT}px`
    windowEl.replaceChildren(...changes.slice(first, last).map(diffRow))
  }
  scroller.addEventListener('scroll', paint)
  queueMicrotask(paint)
  return h('div', { class: 'hx-tool-diff', role: 'table', 'aria-label': 'Differences', 'data-virtual': 'true' }, head, scroller)
}

function buildJsonPage(): HTMLElement {
  const sides = ['Original', 'Modified'] as const
  const errors = sides.map((side) => h('p', { class: 'hx-tool-error', 'data-side': side.toLowerCase(), role: 'alert' }))
  const notes = sides.map((side) => h('span', { class: 'hx-tool-note hx-json-note', 'data-side': side.toLowerCase() }))
  const editors: CodeEditor[] = sides.map((side, index) => codeEditor({ text: '', kind: 'json', wrap: true, label: `${side} JSON`, placeholder: index === 0 ? 'Paste the original JSON' : 'Paste the modified JSON', onChange: () => { validateLater(); compareLater() } }))
  editors.forEach((editor) => editor.el.addEventListener('paste', () => window.setTimeout(() => {
    const text = editor.text()
    if (text.length > WORKER_THRESHOLD || !parseJson(text).ok) return
    const pretty = formatJson(text)
    if (pretty.ok && pretty.text !== text) editor.setText(pretty.text)
    editor.scrollToStart()
  }, 0)))
  const output = h('div', { id: 'hx-json-diff' })
  const status = h('p', { class: 'hx-tool-note', id: 'hx-json-status', role: 'status' })
  let running: RunningJob | null = null
  let token = 0

  const stop = (): void => {
    running?.cancel()
    running = null
    token++
  }

  const showError = (side: 'before' | 'after' | 'text', message: string, line: number, column: number, label?: number): void => {
    const target = side === 'before' ? 0 : side === 'after' ? 1 : label ?? 0
    errors[target].textContent = `Line ${line}, column ${column}: ${message}`
  }

  function validate(): void {
    editors.forEach((editor, index) => {
      const text = editor.text()
      notes[index].textContent = ''
      if (text.length > WORKER_THRESHOLD) errors[index].textContent = text.length > MAX_JSON_BYTES ? 'This document is larger than 20 MB, so it is not processed.' : ''
      else if (text.trim() === '') errors[index].textContent = ''
      else {
        const parsed = parseJson(text)
        errors[index].textContent = parsed.ok ? '' : describeJsonError(parsed)
        if (parsed.ok) notes[index].textContent = `Valid · ${editor.text().split('\n').length} lines`
      }
    })
  }
  const validateLater = debounced(validate)

  async function runDiff(): Promise<void> {
    stop()
    const [before, after] = editors.map((editor) => editor.text())
    if (before.trim() === '' || after.trim() === '') {
      output.replaceChildren()
      status.textContent = 'Paste two documents to compare them.'
      return
    }
    const mine = token
    status.textContent = 'Comparing...'
    running = startJsonJob({ op: 'diff', before, after })
    const result = await running.result
    if (result === null || mine !== token) return
    running = null
    if (!result.ok) {
      output.replaceChildren()
      status.textContent = ''
      showError(result.side, result.message, result.line, result.column)
      return
    }
    if (!('diff' in result)) return
    const { changes, truncated } = result.diff
    status.textContent = `${summariseChanges(changes)}${truncated ? `. Only the first ${MAX_DIFF_ROWS} differences are shown.` : ''}`
    output.replaceChildren(...(changes.length > 0 ? [diffTable(changes)] : []))
  }
  const compareLater = debounced(() => void runDiff(), 300)

  async function rewrite(op: 'format' | 'minify'): Promise<void> {
    let changed = 0
    for (const [index, editor] of editors.entries()) {
      const text = editor.text()
      if (text.trim() === '') continue
      const job: JsonJob = { op, text }
      const result: JsonJobResult | null = await startJsonJob(job).result
      if (!result) continue
      if (!result.ok) showError('text', result.message, result.line, result.column, index)
      else if ('text' in result) {
        errors[index].textContent = ''
        editor.setText(result.text)
        editor.scrollToStart()
        changed++
      }
    }
    if (changed === 0) status.textContent = 'There is nothing to rewrite yet.'
  }

  function withLastResponse(): void {
    const response = currentResponse()
    if (response.kind !== 'done') return toast('Send a request first.', 'info')
    if (response.response.bodyText === null) return toast('The last response was saved to a file, so it cannot be compared here.', 'info')
    const body = response.response.bodyText
    const pretty = body.length <= WORKER_THRESHOLD ? formatJson(body) : null
    editors[0].setText(pretty?.ok ? pretty.text : body)
    editors[0].scrollToStart()
    status.textContent = 'The last response is in Original. Paste the document to compare it with in Modified.'
    validate()
    if (editors[1].text().trim() !== '') void runDiff()
    else editors[1].focus()
  }

  const column = (side: string, index: number): HTMLElement => h('div', { class: 'hx-tool-col' }, h('div', { class: 'hx-tool-sub' }, h('h3', {}, side), notes[index]), h('div', { class: 'hx-tool-editor', 'data-side': side.toLowerCase() }, editors[index].el), errors[index])

  return h('div', { class: 'hx-tool hx-page' },
    h('div', { class: 'hx-page-head hx-tool-head' }, h('h2', {}, 'JSON tools'), h('span', { class: 'hx-muted hx-tool-sub-note' }, 'format two documents and compare their values by path'), h('span', { class: 'hx-grow' }),
      h('button', { class: 'btn', type: 'button', id: 'hx-json-format', onClick: () => void rewrite('format') }, 'Format both'),
      h('button', { class: 'btn', type: 'button', id: 'hx-json-minify', onClick: () => void rewrite('minify') }, 'Minify both'),
      h('button', { class: 'btn', type: 'button', id: 'hx-json-last', onClick: withLastResponse }, 'Compare with last response'),
      h('button', { class: 'hx-primary', type: 'button', id: 'hx-json-compare', onClick: () => void runDiff() }, 'Compare')),
    h('div', { class: 'hx-page-body hx-tool-body' }, h('div', { class: 'hx-tool-two hx-json-cols' }, column('Original', 0), column('Modified', 1)), status, output))
}

export const jsonPage = (): HTMLElement => h('div', { class: 'hx-json-page hx-sectioned' }, buildJsonPage())
