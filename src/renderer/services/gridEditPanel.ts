import { h } from '../dom'

export interface PanelState {
  table: string
  count: number
  summary: string
  saving: boolean
  error: string | null
  toast: string | null
  note: string | null
  showSql: boolean
  statements: { kind: string; sql: string; error: boolean }[]
}

export interface PanelActions { toggleSql(on: boolean): void; discard(): void; save(): void }

const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? '' : 's'}`

const TOKENS = /(N?'(?:[^']|'')*')|\b(UPDATE|SET|WHERE|AND|INSERT INTO|VALUES|DELETE FROM|DEFAULT VALUES)\b|\bNULL\b/g

/** SQL with keywords, strings and NULL in their own spans, built as nodes so a value can never be read as markup. */
export function highlightSql(sql: string): (Node | string)[] {
  const out: (Node | string)[] = []
  let last = 0
  for (const match of sql.matchAll(TOKENS)) {
    const at = match.index ?? 0
    if (at > last) out.push(sql.slice(last, at))
    out.push(h('span', { class: match[1] ? 's' : match[2] ? 'k' : 'n' }, match[0]))
    last = at + match[0].length
  }
  if (last < sql.length) out.push(sql.slice(last))
  return out
}

/** The bar under the grid: what is pending, Save and Discard, the SQL that will run, and the server's answer when it refused. */
export function panelNodes(state: PanelState, actions: PanelActions): HTMLElement[] {
  const nodes: HTMLElement[] = []
  const busy = state.saving
  if (!state.count) {
    nodes.push(h('div', { class: 'db-pend idle', role: 'status' }, state.toast ?? state.note ?? 'Double click a cell to change it. Changes are held here until you save.'))
  } else {
    const toggle = h('input', { type: 'checkbox', 'aria-label': 'Show SQL', onChange: () => actions.toggleSql(toggle.checked) })
    toggle.checked = state.showSql
    const save = h('button', { type: 'button', class: 'btn primary', 'data-act': 'save', onClick: actions.save }, 'Save', h('span', { class: 'db-kbd' }, 'Ctrl+S'))
    const discard = h('button', { type: 'button', class: 'btn ghost', 'data-act': 'discard', onClick: actions.discard }, 'Discard')
    save.disabled = busy
    discard.disabled = busy
    const info = busy
      ? h('div', { class: 'info', role: 'status' }, h('span', { class: 'db-spin' }), `Saving ${plural(state.count, 'change')} to ${state.table}`)
      : h('div', { class: 'info', role: 'status' }, h('b', {}, `${plural(state.count, 'pending change')}`), ' ', h('span', { class: 'muted' }, state.note ?? state.summary))
    nodes.push(h('div', { class: 'db-pend' }, info, h('label', { class: 'chk' }, toggle, 'Show SQL'), discard, save))
    if (state.showSql) nodes.push(h('div', { class: 'db-sqlprev', 'aria-label': 'SQL that will run' }, ...state.statements.map((s) => h('div', { class: s.error ? 'bad' : '' }, ...highlightSql(s.sql)))))
  }
  if (state.error) {
    nodes.push(h('div', { class: 'db-save-err', role: 'alert' }, h('b', {}, 'Save failed. Nothing was changed.'), h('code', {}, state.error),
      h('div', { class: 'faint' }, 'Your changes are still here. Fix the highlighted row and save again, or discard them.')))
  }
  if (state.toast && state.count) nodes.push(h('div', { class: 'db-save-ok', role: 'status' }, state.toast))
  return nodes
}
