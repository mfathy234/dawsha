import type { DbCell } from '../../shared/dbConnections'
import { api } from '../api'
import { h, icon, placeNearAnchor } from '../dom'
import { ICONS } from '../icons'
import { cellText, prettyValue } from './gridData'

let open: { el: HTMLElement; close: () => void } | null = null

/** Shows one cell's whole value next to it, with JSON indented and a Copy button. Esc or a click elsewhere closes it. */
export function openCellViewer(anchor: Element, column: string, value: DbCell, onClose: () => void): void {
  open?.close()
  const { text, json } = prettyValue(value)
  const copy = h('button', { type: 'button', class: 'btn small' }, icon(ICONS.copy), 'Copy')
  const el = h('div', { class: 'popover floating svc-cell-view', role: 'dialog', 'aria-label': `Value of ${column}` },
    h('div', { class: 'svc-cell-head' }, h('b', {}, column), h('small', {}, value === null ? 'NULL' : json ? 'JSON' : `${text.length.toLocaleString()} characters`), copy),
    h('pre', { class: value === null ? 'null' : '', tabindex: 0 }, text))
  const outside = (event: Event): void => { if (!el.contains(event.target as Node)) close() }
  const onKey = (event: KeyboardEvent): void => { if (event.key === 'Escape') { event.stopPropagation(); close() } }
  const close = (): void => {
    el.remove()
    open = null
    document.removeEventListener('pointerdown', outside, true)
    document.removeEventListener('keydown', onKey, true)
    onClose()
  }
  copy.addEventListener('click', () => {
    void api.writeClipboard(json ? text : cellText(value)).then(() => copy.replaceChildren(icon(ICONS.check), 'Copied'), () => undefined)
  })
  document.body.append(el)
  placeNearAnchor(el, anchor, 4)
  document.addEventListener('pointerdown', outside, true)
  document.addEventListener('keydown', onKey, true)
  open = { el, close }
  el.querySelector('pre')?.focus()
}
