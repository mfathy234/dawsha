import type { HttpRequest, RawLanguage, RequestBody } from '../../shared/http/types'
import { h, icon } from '../dom'
import { http } from './httpClient'
import { editActive } from './httpActions'
import { HX } from './httpIcons'
import { jsonProblem, type BodyKind } from './bodyFormat'
import { codeEditor, type CodeEditor } from './codeEditor'
import { hoverVariable, leaveVariable } from './variableCard'
import { isDefinedVariable } from './variableEdit'
import { toast } from '../components/toast'
import { kvTable } from './kvTable'
import { openMenu } from './menus'
import { withBodyType } from './requestModel'
import { empty, hxGhost, hxRadio } from './ui'

const TYPES: { id: RequestBody['type']; label: string }[] = [
  { id: 'none', label: 'none' }, { id: 'form', label: 'form-data' }, { id: 'urlencoded', label: 'x-www-form-urlencoded' }, { id: 'raw', label: 'raw' }, { id: 'binary', label: 'binary' }, { id: 'graphql', label: 'GraphQL' }
]
const LANGUAGES: { id: RawLanguage; label: string }[] = [{ id: 'text', label: 'Text' }, { id: 'javascript', label: 'JavaScript' }, { id: 'json', label: 'JSON' }, { id: 'html', label: 'HTML' }, { id: 'xml', label: 'XML' }]

const setBody = (body: RequestBody) => (draft: HttpRequest): HttpRequest => ({ ...draft, body })

const editorFor = (label: string, text: string, kind: BodyKind, onChange: (value: string) => void, placeholder?: string): CodeEditor => codeEditor({ text, kind, label, onChange, placeholder, lintJson: true, variables: { defined: isDefinedVariable, hover: hoverVariable, leave: leaveVariable } })

function problemHint(): { el: HTMLElement; update: (text: string, kind: BodyKind) => void } {
  const el = h('span', { class: 'hx-problem', role: 'status' })
  let timer: number | undefined
  const update = (text: string, kind: BodyKind): void => {
    window.clearTimeout(timer)
    timer = window.setTimeout(() => { el.textContent = kind === 'json' ? (jsonProblem(text)?.message ?? '') : '' }, 300)
  }
  return { el, update }
}

function rawEditor(body: Extract<RequestBody, { type: 'raw' }>): HTMLElement[] {
  const hint = problemHint()
  const editor = editorFor('Raw body', body.text, body.language, (value) => { hint.update(value, body.language); editActive(setBody({ ...body, text: value })) })
  hint.update(body.text, body.language)
  const language = h('button', { class: 'hx-ghost small', type: 'button', 'aria-haspopup': 'menu', onClick: () => openMenu(language, LANGUAGES.map((entry) => ({ label: entry.label, tick: body.language === entry.id, onSelect: () => editActive(setBody({ ...body, language: entry.id }), 'request') })), 160) }, LANGUAGES.find((entry) => entry.id === body.language)?.label ?? 'JSON', icon(HX.chev))
  const beautify = hxGhost('Beautify', () => { if (!editor.format()) toast(body.language === 'json' ? 'The JSON is not valid, so it cannot be formatted.' : 'Nothing to format for this language.', 'info') }, 'small', { title: 'Beautify (Shift+Alt+F)' })
  return [h('div', { class: 'hx-bodytools' }, hint.el, language, beautify), editor.el]
}

function graphqlEditor(body: Extract<RequestBody, { type: 'graphql' }>): HTMLElement {
  let current = body
  const update = (change: Partial<typeof body>): void => {
    current = { ...current, ...change }
    editActive(setBody(current))
  }
  const query = editorFor('GraphQL query', body.query, 'graphql', (value) => update({ query: value }))
  const variables = editorFor('GraphQL variables', body.variables, 'json', (value) => update({ variables: value }), '{ }')
  return h('div', { class: 'hx-gql' }, h('div', {}, h('div', { class: 'hx-hint' }, 'Query'), query.el), h('div', {}, h('div', { class: 'hx-hint' }, 'Variables'), variables.el))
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
  const fill = body.type === 'raw' || body.type === 'graphql'
  return h('div', { style: `display:flex;flex-direction:column;${fill ? 'height:100%' : 'min-height:100%'}` }, radios, ...content)
}

