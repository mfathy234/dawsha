import type { HttpRequest } from '../../shared/http/types'
import { h } from '../dom'
import { editActive } from './httpActions'
import { httpUi } from './httpState'
import { fromBulk, toBulk } from './requestModel'
import { kvTable, readOnlyTable } from './kvTable'
import { hxGhost, hint } from './ui'

export function paramsEditor(request: HttpRequest): HTMLElement {
  const { bulkEdit } = httpUi.state
  const query = bulkEdit
    ? h('textarea', { class: 'hx-area', rows: '6', spellcheck: 'false', dir: 'auto', 'aria-label': 'Bulk edit query params', placeholder: 'page:1\n//disabled:row', onInput: (event: Event) => editActive((draft) => ({ ...draft, params: fromBulk((event.target as HTMLTextAreaElement).value) })) }, toBulk(request.params))
    : kvTable(request.params, (rows) => editActive((draft) => ({ ...draft, params: rows })), { label: 'Query params', placeholders: { key: 'Key', value: 'Value' } })
  return h(
    'div',
    {},
    hint('Query params'),
    query,
    request.pathVariables.length > 0 ? h('div', {}, hint('Path variables'), kvTable(request.pathVariables, (rows) => editActive((draft) => ({ ...draft, pathVariables: rows })), { label: 'Path variables', lockKeys: true, columns: ['key', 'value'] })) : null,
    h('div', { style: 'padding:8px 10px' }, hxGhost(bulkEdit ? 'Key-value edit' : 'Bulk edit', () => httpUi.set({ bulkEdit: !bulkEdit }, 'request'), 'small'))
  )
}

export function autoHeaders(request: HttpRequest): [string, string, string][] {
  const rows: [string, string, string][] = [['User-Agent', '{{userAgent}}', 'auto'], ['Accept-Encoding', 'gzip, deflate, br', 'auto'], ['Host', '<calculated>', 'auto']]
  if (request.body.type === 'raw') rows.push(['Content-Type', request.body.language === 'json' ? 'application/json' : `text/${request.body.language === 'javascript' ? 'javascript' : request.body.language}`, 'from Body'])
  if (request.body.type === 'urlencoded') rows.push(['Content-Type', 'application/x-www-form-urlencoded', 'from Body'])
  if (request.body.type === 'form') rows.push(['Content-Type', 'multipart/form-data; boundary=<calculated>', 'from Body'])
  if (request.auth.type === 'bearer') rows.push(['Authorization', `Bearer ${request.auth.token}`, 'from Authorization'])
  if (request.auth.type === 'basic') rows.push(['Authorization', 'Basic <calculated>', 'from Authorization'])
  if (request.auth.type === 'inherit') rows.push(['Authorization', 'from the collection', 'from Authorization'])
  return rows
}

export function headersEditor(request: HttpRequest): HTMLElement {
  return h(
    'div',
    {},
    kvTable(request.headers, (rows) => editActive((draft) => ({ ...draft, headers: rows })), { label: 'Headers', placeholders: { key: 'Header', value: 'Value' } }),
    hint('Added by Dawsha'),
    readOnlyTable(autoHeaders(request), ['Key', 'Value', 'Source'])
  )
}
