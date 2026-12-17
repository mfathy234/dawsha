import { buildEnvMatrix, filterMatrix, type MatrixCell } from '../../shared/http/diff'
import { h } from '../dom'
import { httpUi } from './httpState'
import { segment } from './ui'

type Show = 'all' | 'issues'
let show: Show = 'all'
let query = ''

const STATUS_LABEL: Record<MatrixCell['status'], string> = { present: '', empty: 'empty', missing: 'missing', disabled: 'disabled', secret: 'secret' }

function cell(value: MatrixCell): HTMLElement {
  const label = STATUS_LABEL[value.status]
  const text = value.status === 'present' ? value.preview : value.status === 'disabled' && value.preview !== '' ? `${value.preview} (disabled)` : value.status === 'secret' ? value.preview : label
  return h('td', { class: `hx-mx-cell ${value.status}`, 'data-status': value.status, title: value.status === 'present' ? value.preview : label }, h('span', { dir: 'auto' }, text))
}

export function envMatrixView(redraw: () => void): HTMLElement {
  const workspace = httpUi.state.workspace
  const matrix = buildEnvMatrix(workspace?.globals ?? [], workspace?.environments ?? [])
  const rows = filterMatrix(matrix, query, show === 'issues')
  const search = h('input', { class: 'hx-cell hx-mx-search', id: 'hx-mx-search', type: 'search', value: query, spellcheck: 'false', autocomplete: 'off', 'aria-label': 'Filter variables', placeholder: 'Filter variables' })
  search.addEventListener('input', () => {
    query = search.value
    redraw()
    const next = document.getElementById('hx-mx-search') as HTMLInputElement | null
    next?.focus()
    next?.setSelectionRange(query.length, query.length)
  })
  const table = rows.length === 0
    ? h('p', { class: 'hx-hint', id: 'hx-mx-empty' }, matrix.rows.length === 0 ? 'No variables yet. Add some in Globals or an environment.' : 'No variables match this filter.')
    : h('table', { class: 'hx-kv hx-mx', id: 'hx-mx', 'aria-label': 'Variables across environments' },
      h('thead', {}, h('tr', {}, h('th', {}, 'Variable'), ...matrix.columns.map((column) => h('th', {}, column.name)))),
      h('tbody', {}, ...rows.map((row) => h('tr', { 'data-key': row.key, class: row.differs || row.incomplete ? 'flag' : '' }, h('td', { class: 'ro hx-mx-key' }, row.key), ...row.cells.map(cell)))))
  return h('div', { class: 'hx-mx-wrap' },
    h('div', { class: 'hx-subbar' }, search, segment([{ id: 'all', label: 'All keys' }, { id: 'issues', label: 'Missing or differing only' }] as const, show, (id) => { show = id; redraw() }), h('span', { class: 'hx-grow' }), h('span', { class: 'hx-muted' }, `${rows.length} of ${matrix.rows.length}`)),
    h('div', { class: 'hx-card hx-table-card' }, table),
    h('p', { class: 'hx-muted hx-env-note' }, 'Secret values are never shown here. Globals fill in for an environment that does not define a variable.'))
}
