import { convertEncoding, describeCron, parseTimestamp, type EncodingDirection, type EncodingMode } from '../../shared/devTools'
import { h } from '../dom'
import { copyToClipboard } from './toolCopy'
import { debounced } from './toolPage'

const MODES: ReadonlyArray<{ id: EncodingMode; label: string }> = [
  { id: 'base64', label: 'Base64' }, { id: 'base64url', label: 'Base64URL' }, { id: 'url', label: 'URL' }, { id: 'hex', label: 'Hex' }
]
const MAX_ENCODE_CHARS = 1_000_000

const field = (id: string, label: string, placeholder: string): HTMLInputElement => h('input', { class: 'hx-enc-input hx-enc-mono', id, type: 'text', spellcheck: 'false', 'aria-label': label, placeholder, dir: 'auto' })
const card = (title: string, ...kids: Array<Node | string>): HTMLElement => h('div', { class: 'hx-tool-card hx-cv-card' }, h('h3', {}, title), ...kids)

function timestampCard(): HTMLElement {
  const input = field('hx-cv-ts', 'Timestamp', 'Unix seconds, milliseconds or a date, or "now"')
  const error = h('p', { class: 'hx-tool-error', role: 'alert' })
  const out = h('dl', { class: 'hx-tool-times hx-cv-out', id: 'hx-cv-ts-out' })
  function run(): void {
    const result = parseTimestamp(input.value)
    if (input.value.trim() === '' || !result.ok) {
      error.textContent = input.value.trim() === '' || result.ok ? '' : result.error
      out.replaceChildren()
      return
    }
    error.textContent = ''
    const rows: Array<[string, string]> = [['ISO 8601', result.iso], ['UTC', result.utc], ['Local', result.local], ['Relative', result.relative], ['Unix seconds', String(result.seconds)], ['Unix ms', String(result.ms)]]
    out.replaceChildren(...rows.flatMap(([k, v]) => [h('dt', {}, k), h('dd', { title: 'Click to copy', onClick: () => void copyToClipboard(v, `${k} copied.`) }, v)]))
  }
  input.addEventListener('input', debounced(run, 100))
  return card('Timestamps',
    h('div', { class: 'hx-tool-actions' }, input, h('button', { class: 'btn', type: 'button', id: 'hx-cv-now', onClick: () => { input.value = 'now'; run() } }, 'Now')),
    error, out)
}

function cronCard(): HTMLElement {
  const input = field('hx-cv-cron', 'Cron expression', 'min hour day month weekday, for example */15 9-17 * * 1-5')
  const error = h('p', { class: 'hx-tool-error', role: 'alert' })
  const desc = h('p', { class: 'hx-tool-state valid', id: 'hx-cv-cron-desc' })
  const out = h('ol', { class: 'hx-cv-runs', id: 'hx-cv-cron-out' })
  function run(): void {
    out.replaceChildren()
    desc.textContent = ''
    if (input.value.trim() === '') { error.textContent = ''; return }
    const result = describeCron(input.value, new Date(), 5)
    if (!result.ok) { error.textContent = result.error; return }
    error.textContent = ''
    desc.textContent = result.description
    out.replaceChildren(...result.runs.map((r) => h('li', { title: r.iso }, h('span', {}, r.local), h('span', { class: 'hx-muted' }, r.iso))))
  }
  input.addEventListener('input', debounced(run, 100))
  return card('Cron expression', input, error, desc, out, h('p', { class: 'hx-tool-note' }, 'Five fields, evaluated in UTC. Local time is shown beside each run.'))
}

function encodingCard(): HTMLElement {
  let mode: EncodingMode = 'base64'
  let direction: EncodingDirection = 'encode'
  const input = h('textarea', { class: 'hx-tool-area', id: 'hx-cv-enc-in', spellcheck: 'false', 'aria-label': 'Input', placeholder: 'Text to encode or decode', dir: 'auto', maxlength: String(MAX_ENCODE_CHARS) })
  const output = h('textarea', { class: 'hx-tool-area', id: 'hx-cv-enc-out', spellcheck: 'false', readonly: 'true', 'aria-label': 'Output', placeholder: 'Result', dir: 'auto' })
  const error = h('p', { class: 'hx-tool-error', role: 'alert' })
  const segment = <T extends string>(items: ReadonlyArray<{ id: T; label: string }>, label: string, pick: (id: T) => void, initial: T): HTMLElement => {
    const buttons = items.map((item) => h('button', { type: 'button', 'data-value': item.id, 'aria-pressed': String(item.id === initial), onClick: () => { pick(item.id); buttons.forEach((b) => b.setAttribute('aria-pressed', String(b === buttons[items.indexOf(item)]))); run() } }, item.label))
    return h('div', { class: 'hx-chip-seg', role: 'group', 'aria-label': label }, ...buttons)
  }
  function run(): void {
    const result = convertEncoding(mode, direction, input.value)
    error.textContent = result.ok ? '' : result.error
    output.value = result.ok ? result.output : ''
  }
  input.addEventListener('input', debounced(run, 100))
  return card('Encode and decode',
    h('div', { class: 'hx-tool-actions' },
      segment(MODES, 'Format', (id) => { mode = id }, mode),
      segment([{ id: 'encode' as EncodingDirection, label: 'Encode' }, { id: 'decode' as EncodingDirection, label: 'Decode' }], 'Direction', (id) => { direction = id }, direction),
      h('button', { class: 'btn', type: 'button', id: 'hx-cv-enc-use', onClick: () => { if (error.textContent === '' && output.value !== '') { input.value = output.value; output.value = ''; run() } } }, 'Use result as input'),
      h('button', { class: 'btn', type: 'button', id: 'hx-cv-enc-copy', onClick: () => void copyToClipboard(output.value, 'Result copied.') }, 'Copy result')),
    h('div', { class: 'hx-tool-two' }, input, output), error)
}

function buildConverterPage(): HTMLElement {
  return h('div', { class: 'hx-tool hx-page' },
    h('div', { class: 'hx-page-head hx-tool-head' }, h('h2', {}, 'Dev converter'), h('span', { class: 'hx-muted hx-tool-sub-note' }, 'timestamps, cron schedules and encodings, all local')),
    h('div', { class: 'hx-page-body hx-tool-body hx-cv-body' }, timestampCard(), cronCard(), encodingCard()))
}

export const converterPage = (): HTMLElement => h('div', { class: 'hx-converter-page hx-sectioned' }, buildConverterPage())
