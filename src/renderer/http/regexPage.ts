import { startRegexJob, type RunningRegex } from './regexJobs'
import { REGEX_ALLOWED_FLAGS, REGEX_PRESETS, type RegexEvalResult, type RegexMatch } from '../../shared/devTools'
import { h } from '../dom'
import { copyToClipboard } from './toolCopy'
import { debounced } from './toolPage'

const FLAG_HINT: Record<string, string> = { g: 'global', i: 'ignore case', m: 'multiline', s: 'dot matches newline', u: 'unicode' }
const MAX_INPUT_CHARS = 200_000

function highlighted(input: string, matches: readonly RegexMatch[]): Node[] {
  const out: Node[] = []
  let cursor = 0
  for (const m of matches) {
    if (m.end === m.start || m.start < cursor) continue
    if (m.start > cursor) out.push(document.createTextNode(input.slice(cursor, m.start)))
    out.push(h('mark', { class: 'hx-rx-hit', 'data-index': String(m.index) }, input.slice(m.start, m.end)))
    cursor = m.end
  }
  out.push(document.createTextNode(input.slice(cursor)))
  return out
}

function matchRow(m: RegexMatch): HTMLElement {
  const named = Object.entries(m.namedGroups)
  return h('li', { class: 'hx-rx-row', 'data-index': String(m.index) },
    h('div', { class: 'hx-rx-line' }, h('span', { class: 'hx-muted' }, `#${m.index + 1}`), h('code', { dir: 'auto' }, m.match === '' ? '(empty match)' : m.match), h('span', { class: 'hx-muted' }, `${m.start}-${m.end}`)),
    ...(m.groups.length > 0 ? [h('dl', { class: 'hx-tool-times' }, ...m.groups.flatMap((value, i) => {
      const name = named.find(([, v]) => v === value && value !== undefined)?.[0]
      return [h('dt', {}, name ? `${i + 1} ${name}` : String(i + 1)), h('dd', { dir: 'auto' }, value ?? '(not captured)')]
    }))] : []))
}

function buildRegexPage(): HTMLElement {
  const flags = new Set<string>(['g'])
  const pattern = h('input', { class: 'hx-enc-input hx-enc-mono', id: 'hx-rx-pattern', type: 'text', spellcheck: 'false', 'aria-label': 'Pattern', placeholder: 'Pattern, without slashes', dir: 'auto' })
  const input = h('textarea', { class: 'hx-tool-area', id: 'hx-rx-input', spellcheck: 'false', 'aria-label': 'Test text', placeholder: 'Text to test against', dir: 'auto', maxlength: String(MAX_INPUT_CHARS) })
  const replacement = h('input', { class: 'hx-enc-input hx-enc-mono', id: 'hx-rx-replacement', type: 'text', spellcheck: 'false', 'aria-label': 'Replacement', placeholder: 'Replacement, for example $1-$<name>', dir: 'auto' })
  const status = h('p', { class: 'hx-tool-note', id: 'hx-rx-status', role: 'status' })
  const error = h('p', { class: 'hx-tool-error', id: 'hx-rx-error', role: 'alert' })
  const preview = h('div', { class: 'hx-tool-pre hx-rx-preview', id: 'hx-rx-preview', dir: 'auto' })
  const list = h('ul', { class: 'hx-rx-list', id: 'hx-rx-matches' })
  const replaced = h('pre', { class: 'hx-tool-pre', id: 'hx-rx-replaced', dir: 'auto' })
  const replacedCard = h('div', { class: 'hx-tool-card', hidden: true }, h('h3', {}, 'Replace preview'), replaced)
  const flagButtons = REGEX_ALLOWED_FLAGS.map((flag) => h('button', {
    class: 'hx-rx-flag', type: 'button', 'data-flag': flag, 'aria-pressed': String(flags.has(flag)), title: FLAG_HINT[flag],
    onClick: () => { flags.has(flag) ? flags.delete(flag) : flags.add(flag); sync(); run() }
  }, flag))

  function sync(): void {
    flagButtons.forEach((b) => b.setAttribute('aria-pressed', String(flags.has(b.dataset.flag ?? ''))))
  }

  function show(result: RegexEvalResult, text: string): void {
    if (!result.ok) {
      error.textContent = result.error
      status.textContent = ''
      preview.replaceChildren(document.createTextNode(text))
      list.replaceChildren()
      replacedCard.hidden = true
      return
    }
    error.textContent = ''
    status.textContent = pattern.value === '' ? 'Enter a pattern to test.' : `${result.matches.length}${result.truncated ? '+' : ''} ${result.matches.length === 1 ? 'match' : 'matches'}${result.truncated ? '. Only the first 500 are shown.' : ''}`
    preview.replaceChildren(...highlighted(text, result.matches))
    list.replaceChildren(...result.matches.map(matchRow))
    replacedCard.hidden = result.replaced === undefined
    replaced.textContent = result.replaced ?? ''
  }

  let running: RunningRegex | null = null
  function run(): void {
    const text = input.value
    running?.cancel()
    const job = startRegexJob({ pattern: pattern.value, flags: [...flags].join(''), input: text, replacement: replacement.value === '' ? undefined : replacement.value })
    running = job
    void job.result.then((result) => { if (running === job) show(result, text) })
  }
  const later = debounced(run, 100)
  for (const el of [pattern, input, replacement]) el.addEventListener('input', later)

  const apply = (id: string): void => {
    const preset = REGEX_PRESETS.find((entry) => entry.id === id)
    if (!preset) return
    pattern.value = preset.pattern
    input.value = preset.sample
    flags.clear()
    for (const f of preset.flags) flags.add(f)
    sync()
    run()
  }
  const clear = (): void => {
    pattern.value = ''
    input.value = ''
    replacement.value = ''
    run()
    pattern.focus()
  }

  return h('div', { class: 'hx-tool hx-page' },
    h('div', { class: 'hx-page-head hx-tool-head' }, h('h2', {}, 'Regex tester'), h('span', { class: 'hx-muted hx-tool-sub-note' }, 'JavaScript syntax, evaluated in this window'), h('span', { class: 'hx-grow' }),
      h('button', { class: 'btn', type: 'button', id: 'hx-rx-copy', onClick: () => void copyToClipboard(`/${pattern.value}/${[...flags].join('')}`, 'Pattern copied.') }, 'Copy pattern'),
      h('button', { class: 'btn ghost', type: 'button', id: 'hx-rx-clear', onClick: clear }, 'Clear')),
    h('div', { class: 'hx-page-body hx-tool-body' },
      h('div', { class: 'hx-rx-bar' }, pattern, h('div', { class: 'hx-rx-flags', role: 'group', 'aria-label': 'Flags' }, ...flagButtons)),
      h('div', { class: 'hx-rx-presets', role: 'group', 'aria-label': 'Presets' }, ...REGEX_PRESETS.map((p) => h('button', { class: 'btn ghost', type: 'button', 'data-preset': p.id, onClick: () => apply(p.id) }, p.label))),
      error,
      h('div', { class: 'hx-tool-two' },
        h('div', { class: 'hx-tool-col' }, h('div', { class: 'hx-tool-sub' }, h('h3', {}, 'Test text')), input),
        h('div', { class: 'hx-tool-col' }, h('div', { class: 'hx-tool-sub' }, h('h3', {}, 'Matches')), h('div', { class: 'hx-tool-card' }, preview))),
      status,
      h('div', { class: 'hx-tool-two' },
        h('div', { class: 'hx-tool-col' }, h('div', { class: 'hx-tool-sub' }, h('h3', {}, 'Replacement')), replacement, replacedCard),
        h('div', { class: 'hx-tool-col' }, h('div', { class: 'hx-tool-sub' }, h('h3', {}, 'Match details')), list))))
}

export const regexPage = (): HTMLElement => h('div', { class: 'hx-regex-page hx-sectioned' }, buildRegexPage())
