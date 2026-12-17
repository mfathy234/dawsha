import type { DbEngine } from '../../shared/dbConnections'
import { EXPORT_FORMATS, EXPORT_LABELS, clippingNote, exportClipping, formatRows, type ExportFormat } from '../../shared/dbExport'
import { api } from '../api'
import { confirmDialog } from '../components/dialogs'
import { h, icon, placeNearAnchor } from '../dom'
import { ICONS } from '../icons'
import type { ResultGrid } from './resultGrid'

/** One tab of the database workspace: a table being browsed or a query being written. */
export interface DbDoc {
  readonly kind: 'table' | 'query'
  readonly key: string
  readonly el: HTMLElement
  title: string
  /** A table tab opened by a single click is replaced by the next one, until it is kept. */
  keep: boolean
  show(visible: boolean): void
  dispose(): void
  /** Asked before the tab closes; false keeps it open, as when edits are waiting to be saved. */
  confirmClose?(): Promise<boolean>
  /** How many edits are waiting to be saved. */
  pendingChanges?(): number
}

/** Where a grid's rows came from, so SQL INSERTs and file names can say it. */
export interface ExportContext { engine: DbEngine; schema?: string; table?: string; name: string }

/** A small floating menu under an anchor; it closes on an outside click or Escape. Returns the function that closes it. */
export function popMenu(anchor: HTMLElement, items: HTMLElement[], className = ''): () => void {
  const menu = h('div', { class: `popover menu floating db-menu ${className}`.trim(), role: 'menu' }, ...items)
  const close = (): void => {
    menu.remove()
    document.removeEventListener('pointerdown', outside, true)
    document.removeEventListener('keydown', escape, true)
  }
  const outside = (event: Event): void => { if (!menu.contains(event.target as Node)) close() }
  const escape = (event: KeyboardEvent): void => { if (event.key === 'Escape') { event.stopPropagation(); close(); anchor.focus() } }
  document.body.append(menu)
  placeNearAnchor(menu, anchor, 6)
  document.addEventListener('pointerdown', outside, true)
  document.addEventListener('keydown', escape, true)
  menu.querySelector<HTMLElement>('button')?.focus()
  return close
}

const menuItem = (label: string, run: () => void): HTMLButtonElement =>
  h('button', { type: 'button', class: 'menu-item', role: 'menuitem', onClick: run }, label)

/** Export for a grid: copy the shown rows as CSV, JSON, a Markdown table or SQL INSERTs, or save them to a file. */
export function exportButton(grid: ResultGrid, context: () => ExportContext, onMessage: (message: string) => void, rowsCut: () => boolean = () => false): HTMLButtonElement {
  const button = h('button', { type: 'button', class: 'btn small', 'aria-haspopup': 'menu', title: 'Copy or save the rows shown' }, icon(ICONS.download), 'Export…')
  let close: (() => void) | null = null
  const text = (format: ExportFormat): string => {
    const where = context()
    return formatRows(format, { engine: where.engine, schema: where.schema, table: where.table, columns: grid.columnNames, rows: grid.visibleRows })
  }
  const clipped = (): string => clippingNote(exportClipping(grid.visibleRows, rowsCut()), grid.visibleRows.length)
  const allowed = async (format: ExportFormat): Promise<boolean> => {
    const note = clipped()
    if (format !== 'sql' || !note) return true
    return confirmDialog({ title: 'This result is clipped', body: `The rows shown are not the whole result: ${note}. INSERT statements built from them would write incomplete data.`, confirmLabel: 'Export the clipped INSERTs' })
  }
  const withNote = (message: string): string => (clipped() ? `${message} Truncated: ${clipped()}.` : message)
  const copy = (format: ExportFormat): void => {
    close?.()
    void allowed(format).then((ok) => {
      if (!ok) return undefined
      const done = withNote(`Copied ${grid.visibleRows.length.toLocaleString()} rows as ${EXPORT_LABELS[format]}.`)
      return api.writeClipboard(text(format)).then(() => onMessage(done), () => onMessage('Could not copy the rows.'))
    })
  }
  const save = (format: ExportFormat): void => {
    close?.()
    void allowed(format).then((ok) => {
      if (!ok) return undefined
      const done = (path: string): string => withNote(`Saved ${grid.visibleRows.length.toLocaleString()} rows to ${path}.`)
      return api.db.exportFile(context().name, format, text(format)).then(
        (out) => onMessage(!out.ok ? out.error : out.canceled ? '' : done(out.path ?? 'the file')),
        () => onMessage('Could not save the file.')
      )
    })
  }
  button.addEventListener('click', () => {
    if (close) { close(); close = null; return }
    const items = [
      h('p', { class: 'db-label' }, 'Copy the rows shown'),
      ...EXPORT_FORMATS.map((format) => menuItem(EXPORT_LABELS[format], () => copy(format))),
      h('p', { class: 'db-label' }, 'Save to a file'),
      ...EXPORT_FORMATS.map((format) => menuItem(`${EXPORT_LABELS[format]}…`, () => save(format)))
    ]
    const closeMenu = popMenu(button, items)
    close = () => { closeMenu(); close = null }
  })
  return button
}

/** The quiet line under a grid: counts, the filter result and the picked cell. */
export function gridStatus(grid: ResultGrid, summary: string): string {
  const parts = [summary]
  if (grid.count !== grid.total) parts.push(grid.count ? `${grid.count.toLocaleString()} match the filter` : 'No rows match this filter')
  const picked = grid.picked
  if (picked) parts.push(`${picked.column}: ${picked.value === null ? 'NULL' : String(picked.value).replace(/\s+/g, ' ').slice(0, 80)}`)
  return parts.filter(Boolean).join('   ·   ')
}
