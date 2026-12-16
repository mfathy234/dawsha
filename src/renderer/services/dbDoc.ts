import { toCsv } from '../../shared/dbConnections'
import { api } from '../api'
import { h, icon } from '../dom'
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

/** Copy as CSV for a grid: the shown rows in their shown order. */
export function copyCsvButton(grid: ResultGrid, onError: (message: string) => void): HTMLButtonElement {
  const button = h('button', { type: 'button', class: 'btn small', title: 'Copy the rows shown as CSV' }, icon(ICONS.copy), 'Copy as CSV')
  button.addEventListener('click', () => {
    void api.writeClipboard(toCsv(grid.columnNames, grid.visibleRows)).then(() => {
      button.replaceChildren(icon(ICONS.check), 'Copied')
      window.setTimeout(() => button.replaceChildren(icon(ICONS.copy), 'Copy as CSV'), 1500)
    }, () => onError('Could not copy the rows.'))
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
