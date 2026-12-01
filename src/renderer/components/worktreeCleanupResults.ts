import { resultRows, RESULTS_TITLE, type CleanupResult } from '../../shared/worktreeCleanup'
import { h } from '../dom'
import { nextDialogId, present } from './dialogs'
import './worktreeCleanup.css'

/** One line per folder: removed, or why it was kept. Shown when anything could not be removed. */
export function worktreeResultsDialog(result: Extract<CleanupResult, { ok: true }>, folders: readonly string[]): Promise<void> {
  const id = nextDialogId()
  const rows = resultRows(result, folders).map((row) =>
    h(
      'li',
      { class: `wtc-result ${row.error === null ? 'done' : 'failed'}`, 'data-path': row.path },
      h('span', { class: 'wtc-result-path' }, row.path),
      h('span', { class: 'wtc-result-state' }, row.error === null ? 'Removed' : row.error)
    )
  )
  const close = h('button', { class: 'btn primary', type: 'button' }, 'Close')
  const dialog = h(
    'div',
    { class: 'dialog wtc-dialog', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': `dlg-title-${id}` },
    h('h2', { id: `dlg-title-${id}` }, RESULTS_TITLE),
    h('ul', { class: 'wtc-results' }, ...rows),
    h('div', { class: 'dialog-actions' }, close)
  )
  const shown = present<void>(dialog, undefined, close)
  close.addEventListener('click', () => shown.finish(undefined))
  return shown.result
}
