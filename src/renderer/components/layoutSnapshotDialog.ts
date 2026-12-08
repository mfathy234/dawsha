import type { LayoutSnapshot } from '../../shared/layoutSnapshots'
import { paneCountText } from '../../shared/layouts'
import { h } from '../dom'
import { nextDialogId, present } from './dialogs'

export function chooseLayoutSnapshot(snapshots: LayoutSnapshot[]): Promise<LayoutSnapshot | null> {
  const titleId = `snapshot-title-${nextDialogId()}`
  const cancel = h('button', { class: 'btn ghost', type: 'button' }, 'Cancel')
  const list = h('div', { class: 'layout-snapshot-list' })
  const dialog = h('div', { class: 'dialog', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': titleId },
    h('h2', { id: titleId }, 'Restore an earlier layout'),
    h('p', {}, 'Choose a saved time. You can replace the current panes or add these alongside them.'),
    list, h('div', { class: 'dialog-actions' }, cancel))
  const shown = present<LayoutSnapshot | null>(dialog, null, cancel)
  for (const snapshot of snapshots) {
    list.append(h('button', { class: 'btn ghost', type: 'button', onClick: () => shown.finish(snapshot) },
      `${new Date(snapshot.at).toLocaleString()} · ${paneCountText(snapshot.workspace.panes.length)}`))
  }
  list.style.cssText = 'display:flex;flex-direction:column;align-items:stretch;gap:8px;max-height:50vh;overflow:auto'
  cancel.addEventListener('click', () => shown.finish(null))
  list.querySelector<HTMLButtonElement>('button')?.focus()
  return shown.result
}
