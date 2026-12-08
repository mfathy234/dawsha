import './agentStatus.css'
import { describeSnapshot, type LayoutSnapshot } from '../../shared/layoutSnapshots'
import { h } from '../dom'
import { nextDialogId, present } from './dialogs'

export function chooseLayoutSnapshot(snapshots: LayoutSnapshot[]): Promise<LayoutSnapshot | null> {
  const titleId = `snapshot-title-${nextDialogId()}`
  const cancel = h('button', { class: 'btn', type: 'button' }, 'Cancel')
  const list = h('div', { class: 'layout-snapshot-list' })
  const dialog = h('div', { class: 'dialog', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': titleId },
    h('h2', { id: titleId }, 'Restore an earlier layout'),
    h('p', {}, 'Choose a saved time. You can replace the current panes or add these alongside them.'),
    list, h('div', { class: 'dialog-actions' }, cancel))
  const shown = present<LayoutSnapshot | null>(dialog, null, cancel)
  for (const snapshot of snapshots) {
    list.append(h('div', { class: 'layout-snapshot-row' },
      h('div', {}, h('div', { class: 'layout-snapshot-time' }, new Date(snapshot.at).toLocaleString()), h('div', { class: 'cnt-note', dir: 'auto' }, describeSnapshot(snapshot))),
      h('button', { class: 'btn small', type: 'button', onClick: () => shown.finish(snapshot) }, 'Restore')))
  }
  cancel.addEventListener('click', () => shown.finish(null))
  list.querySelector<HTMLButtonElement>('button')?.focus()
  return shown.result
}
