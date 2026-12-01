import { nextDialogId, present } from '../components/dialogs'
import { h } from '../dom'
import { INVENTORY_TEXT } from './inventoryText'
import '../components/handoffDialog.css'

/** Shows the handoff message to read and edit before a new session starts on it; null when cancelled. */
export function continueDialog(agentName: string, text: string): Promise<string | null> {
  const id = nextDialogId()
  const area = h('textarea', { class: 'text-input dialog-text handoff-text', id: `inv-continue-${id}`, rows: '14', spellcheck: 'false', 'aria-label': INVENTORY_TEXT.continueMessage })
  area.value = text
  const cancel = h('button', { class: 'btn ghost', type: 'button' }, INVENTORY_TEXT.continueCancel)
  const start = h('button', { class: 'btn primary', type: 'button', 'data-confirm': '' }, INVENTORY_TEXT.continueStart(agentName))
  const error = h('p', { class: 'field-error', role: 'alert', hidden: true })
  const dialog = h(
    'div',
    { class: 'dialog handoff-dialog', role: 'dialog', 'aria-modal': 'true', 'aria-label': INVENTORY_TEXT.continueTitle },
    h('div', { class: 'handoff-head' }, h('h2', {}, INVENTORY_TEXT.continueTitle)),
    h('p', { class: 'dialog-hint' }, INVENTORY_TEXT.continueHint),
    area,
    error,
    h('div', { class: 'dialog-actions' }, cancel, start)
  )
  const shown = present<string | null>(dialog, null, area)
  area.setSelectionRange(0, 0)
  area.scrollTop = 0
  area.addEventListener('input', () => { error.hidden = true })
  cancel.addEventListener('click', () => shown.finish(null))
  start.addEventListener('click', () => {
    const message = area.value.trim()
    if (message === '') {
      error.textContent = INVENTORY_TEXT.continueEmpty
      error.hidden = false
      return
    }
    shown.finish(message)
  })
  return shown.result
}
