import type { HttpRequest } from '../../shared/http/types'
import { h, icon } from '../dom'
import { editActive } from './httpActions'
import { HX } from './httpIcons'
import { httpUi } from './httpState'
import { openMenu } from './menus'
import { segment } from './ui'

const SNIPPETS: [string, string][] = [
  ['Status code is 200', "pm.test('Status is 200', () => pm.response.to.have.status(200))"],
  ['Response time is below 500 ms', "pm.test('Response under 500 ms', () => pm.expect(pm.response.responseTime).to.be.below(500))"],
  ['JSON value check', "pm.test('Has items', () => {\n  pm.expect(pm.response.json().items).to.be.an('array')\n})"],
  ['Set an environment variable', "pm.environment.set('token', pm.response.json().access_token)"],
  ['Use a collection variable', "pm.collectionVariables.set('lastId', pm.response.json().id)"],
  ['Send another request', "pm.sendRequest('Auth/Get token (password)', (err, res) => {\n  pm.environment.set('token', res.json().access_token)\n})"]
]

export function scriptsEditor(request: HttpRequest): HTMLElement {
  const phase = httpUi.state.scriptPhase
  const key = phase === 'pre' ? 'preRequest' : 'postResponse'
  const area = h('textarea', { class: 'hx-area', spellcheck: 'false', dir: 'ltr', 'aria-label': phase === 'pre' ? 'Pre-request script' : 'Post-response script', placeholder: phase === 'pre' ? '// Runs before the request is sent' : '// Runs after the response arrives', onInput: (event: Event) => editActive((draft) => ({ ...draft, scripts: { ...draft.scripts, [key]: (event.target as HTMLTextAreaElement).value } })) }, request.scripts[key])
  const snippets = h('button', { class: 'hx-ghost small', type: 'button', 'aria-haspopup': 'menu', onClick: () => openMenu(snippets, SNIPPETS.map(([label, code]) => ({ label, onSelect: () => { area.value = area.value === '' ? code : `${area.value}\n${code}`; area.dispatchEvent(new Event('input')); area.focus() } })), 300) }, 'Snippets', icon(HX.chev))
  return h(
    'div',
    { style: 'display:flex;flex-direction:column;min-height:100%' },
    h('div', { class: 'hx-subbar' }, segment([{ id: 'post', label: 'Post-response' }, { id: 'pre', label: 'Pre-request' }] as const, phase, (id) => httpUi.set({ scriptPhase: id }, 'request')), h('span', { class: 'hx-grow' }), h('span', { class: 'hx-muted' }, "Postman's pm.* API runs as-is, in a sandbox"), snippets),
    area
  )
}

