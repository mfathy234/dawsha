import type { HttpRequest, RawLanguage, RequestBody } from '../../shared/http/types'
import { h, icon } from '../dom'
import { http } from './httpClient'
import { editActive } from './httpActions'
import { HX } from './httpIcons'
import { prettyJson } from './jsonFold'
import { kvTable } from './kvTable'
import { openMenu } from './menus'
import { withBodyType } from './requestModel'
import { empty, hxGhost, hxRadio } from './ui'

const TYPES: { id: RequestBody['type']; label: string }[] = [
  { id: 'none', label: 'none' }, { id: 'form', label: 'form-data' }, { id: 'urlencoded', label: 'x-www-form-urlencoded' }, { id: 'raw', label: 'raw' }, { id: 'binary', label: 'binary' }, { id: 'graphql', label: 'GraphQL' }
]
const LANGUAGES: { id: RawLanguage; label: string }[] = [{ id: 'text', label: 'Text' }, { id: 'javascript', label: 'JavaScript' }, { id: 'json', label: 'JSON' }, { id: 'html', label: 'HTML' }, { id: 'xml', label: 'XML' }]

const setBody = (body: RequestBody) => (draft: HttpRequest): HttpRequest => ({ ...draft, body })

function area(label: string, value: string, onInput: (value: string) => void): HTMLTextAreaElement {
  return h('textarea', { class: 'hx-area', spellcheck: 'false', dir: 'ltr', 'aria-label': label, onInput: (event: Event) => onInput((event.target as HTMLTextAreaElement).value) }, value)
}

function rawEditor(body: Extract<RequestBody, { type: 'raw' }>): HTMLElement[] {
  const text = area('Raw body', body.text, (value) => editActive(setBody({ ...body, text: value })))
  const language = h('button', { class: 'hx-ghost small', type: 'button', 'aria-haspopup': 'menu', onClick: () => openMenu(language, LANGUAGES.map((entry) => ({ label: entry.label, tick: body.language === entry.id, onSelect: () => editActive(setBody({ ...body, language: entry.id }), 'request') })), 160) }, LANGUAGES.find((entry) => entry.id === body.language)?.label ?? 'JSON', icon(HX.chev))
  const beautify = hxGhost('Beautify', () => {
    const pretty = prettyJson(text.value)
    if (pretty === null) return
    text.value = pretty
    editActive(setBody({ ...body, text: pretty }))
  }, 'small')
  return [h('div', { class: 'hx-bodytools' }, language, beautify), text]
}

function graphqlEditor(body: Extract<RequestBody, { type: 'graphql' }>): HTMLElement {
  let current = body
  const update = (change: Partial<typeof body>): void => {
    current = { ...current, ...change }
    editActive(setBody(current))
  }
  return h('div', { class: 'hx-gql' }, h('div', {}, h('div', { class: 'hx-hint' }, 'Query'), area('GraphQL query', body.query, (query) => update({ query }))), h('div', {}, h('div', { class: 'hx-hint' }, 'Variables'), area('GraphQL variables', body.variables, (variables) => update({ variables }))))
}

function binaryEditor(body: Extract<RequestBody, { type: 'binary' }>): HTMLElement {
  return h('div', { style: 'padding:14px;display:flex;gap:10px;align-items:center' }, h('button', { class: 'hx-btn', type: 'button', onClick: () => void http().pickFile('body').then((file) => { if (file) editActive(setBody({ type: 'binary', file }), 'request') }) }, body.file === '' ? 'Choose file…' : 'Change file…'), h('span', { class: 'hx-muted' }, body.file === '' ? 'sent as the raw body' : body.file))
}

export function bodyEditor(request: HttpRequest): HTMLElement {
  const body = request.body
  const radios = h('div', { class: 'hx-subbar', role: 'radiogroup', 'aria-label': 'Body type' }, ...TYPES.map((type) => hxRadio(body.type === type.id, type.label, () => editActive(setBody(withBodyType(body, type.id)), 'request'))))
  let content: Node[]
  switch (body.type) {
    case 'raw':
      content = rawEditor(body)
      break
    case 'graphql':
      content = [graphqlEditor(body)]
      break
    case 'binary':
      content = [binaryEditor(body)]
      break
    case 'form':
      content = [kvTable(body.fields, (rows) => editActive(setBody({ type: 'form', fields: rows as typeof body.fields })), { label: 'Form data', columns: ['key', 'value', 'type'] })]
      break
    case 'urlencoded':
      content = [kvTable(body.fields, (rows) => editActive(setBody({ type: 'urlencoded', fields: rows })), { label: 'Form fields', columns: ['key', 'value', 'description'] })]
      break
    default:
      content = [empty('No body', 'This request is sent without a body.')]
  }
  return h('div', { style: 'display:flex;flex-direction:column;min-height:100%' }, radios, ...content)
}

