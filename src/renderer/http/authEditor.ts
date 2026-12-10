import type { Auth, HttpRequest } from '../../shared/http/types'
import { h, icon } from '../dom'
import { toast } from '../components/toast'
import { http } from './httpClient'
import { editActive } from './httpActions'
import { HX } from './httpIcons'
import { httpUi, currentTab } from './httpState'
import { openMenu } from './menus'
import { AUTH_LABELS, blankAuth } from './requestModel'
import { hxBtnPlain } from './authParts'
import { variableField } from './variableField'

type Field = { key: string; label: string; secret?: boolean; optional?: boolean }

const FIELDS: Partial<Record<Auth['type'], Field[]>> = {
  bearer: [{ key: 'token', label: 'Token', secret: true }],
  basic: [{ key: 'username', label: 'Username' }, { key: 'password', label: 'Password', secret: true }],
  digest: [{ key: 'username', label: 'Username' }, { key: 'password', label: 'Password', secret: true }],
  ntlm: [{ key: 'username', label: 'Username' }, { key: 'password', label: 'Password', secret: true }, { key: 'domain', label: 'Domain', optional: true }],
  apikey: [{ key: 'key', label: 'Key' }, { key: 'value', label: 'Value', secret: true }],
  aws: [{ key: 'accessKey', label: 'Access key' }, { key: 'secretKey', label: 'Secret key', secret: true }, { key: 'region', label: 'Region' }, { key: 'service', label: 'Service' }, { key: 'sessionToken', label: 'Session token', secret: true, optional: true }],
  oauth2: [{ key: 'tokenUrl', label: 'Access token URL' }, { key: 'authUrl', label: 'Authorization URL', optional: true }, { key: 'clientId', label: 'Client ID' }, { key: 'clientSecret', label: 'Client secret', secret: true, optional: true }, { key: 'username', label: 'Username', optional: true }, { key: 'password', label: 'Password', secret: true, optional: true }, { key: 'scope', label: 'Scope', optional: true }, { key: 'tokenVariable', label: 'Token variable' }]
}

const GRANTS = [['client_credentials', 'Client credentials'], ['password', 'Password credentials'], ['authorization_code', 'Authorization code'], ['refresh_token', 'Refresh token']] as const

const setAuth = (auth: Auth) => (draft: HttpRequest): HttpRequest => ({ ...draft, auth })

function fieldRow(auth: Auth, field: Field): HTMLElement {
  const value = String((auth as unknown as Record<string, unknown>)[field.key] ?? '')
  const input = h('input', { class: 'hx-cell hx-mono', type: 'text', value, spellcheck: 'false', autocomplete: 'off', dir: 'auto', 'aria-label': field.label, placeholder: field.optional ? 'Optional' : '{{variable}} or a value' })
  input.addEventListener('input', () => editActive(setAuth({ ...auth, [field.key]: input.value } as Auth)))
  return h('div', { class: 'hx-form-row' }, h('label', {}, field.label), h('span', { class: 'hx-field' }, input.type === 'password' ? input : variableField(input)))
}

async function getToken(request: HttpRequest): Promise<void> {
  const tab = currentTab()
  const { workspace, projectDir } = httpUi.state
  const result = await http().fetchOAuthToken(projectDir, tab?.collectionId ?? null, request, workspace?.activeEnvironmentId ?? null)
  toast(result.ok && result.expiresInSec ? `${result.message} It expires in ${Math.round(result.expiresInSec / 60)} minutes.` : result.message, result.ok ? 'info' : 'error')
}

function oauthExtras(request: HttpRequest, auth: Extract<Auth, { type: 'oauth2' }>): HTMLElement[] {
  const grant = h('button', { class: 'hx-btn', type: 'button', 'aria-haspopup': 'menu', onClick: () => openMenu(grant, GRANTS.map(([id, label]) => ({ label, tick: auth.grant === id, onSelect: () => { editActive(setAuth({ ...auth, grant: id }), 'request') } })), 240) }, GRANTS.find(([id]) => id === auth.grant)?.[1] ?? auth.grant, icon(HX.chev))
  return [h('div', { class: 'hx-form-row' }, h('label', {}, 'Grant type'), grant), ...(FIELDS.oauth2 ?? []).map((field) => fieldRow(auth, field)), h('div', { class: 'hx-setrow' }, hxBtnPlain('Get new access token', () => void getToken(request)), h('span', { class: 'hx-muted' }, 'The token is stored in a secret variable and refreshed automatically.'))]
}

export function authEditor(request: HttpRequest): HTMLElement {
  const auth = request.auth
  const type = h('button', { class: 'hx-btn', type: 'button', style: 'width:100%;justify-content:space-between', 'aria-haspopup': 'menu', 'aria-label': `Auth type: ${AUTH_LABELS[auth.type]}`, onClick: () => openMenu(type, (Object.keys(AUTH_LABELS) as Auth['type'][]).map((id) => ({ label: AUTH_LABELS[id], tick: auth.type === id, onSelect: () => { editActive(setAuth(blankAuth(id)), 'request') } })), 240) }, AUTH_LABELS[auth.type], icon(HX.chev))
  const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === currentTab()?.collectionId)
  let detail: Node[]
  if (auth.type === 'inherit') detail = [h('p', { style: 'margin:0 0 8px;color:var(--text-2)' }, collection ? `This request uses the auth of ${collection.name}: ${AUTH_LABELS[collection.auth.type]}.` : 'This request has no collection yet, so no auth is inherited.')]
  else if (auth.type === 'none') detail = [h('p', { class: 'hx-muted', style: 'margin:0' }, 'No Authorization header is sent.')]
  else if (auth.type === 'oauth2') detail = [h('div', { class: 'hx-fields' }, ...oauthExtras(request, auth))]
  else detail = [h('div', { class: 'hx-fields' }, ...(FIELDS[auth.type] ?? []).map((field) => fieldRow(auth, field)))]
  return h('div', { class: 'hx-form' }, h('div', {}, h('div', { class: 'hx-muted', style: 'font-size:12px;margin-bottom:6px' }, 'Type'), type, h('p', { class: 'hx-muted', style: 'font-size:12px;margin:10px 0 0' }, 'Secrets come from the environment and are never written to the request file.')), h('div', {}, ...detail))
}
