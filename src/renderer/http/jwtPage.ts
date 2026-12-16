import { decodeJwt, verifyJwt, type DecodedJwt, type JwtVerification } from '../../shared/jwt'
import { MAX_JWT_CHARS, requestBearer, responseToken, variableName } from '../../shared/http/jwtSources'
import { toast } from '../components/toast'
import { h } from '../dom'
import { http } from './httpClient'
import { currentResponse, currentTab, httpUi } from './httpState'
import { debounced } from './toolPage'

const STATE_TEXT: Record<DecodedJwt['state'], string> = { expired: 'Expired', valid: 'Valid', 'not-yet-valid': 'Not valid yet', 'no-expiry': 'No expiry claim' }
const CLAIM_LABEL = { exp: 'Expires', iat: 'Issued', nbf: 'Not before' } as const
const KEY_PLACEHOLDER = 'Secret for HS256, HS384 and HS512, or a public key (PEM or JWK) for RS, PS and ES'

function stateLine(decoded: DecodedJwt): string {
  const exp = decoded.times.find((time) => time.claim === 'exp')
  if (decoded.state === 'expired' && exp) return `Expired ${exp.relative}`
  if (decoded.state === 'valid' && exp) return `Valid, expires ${exp.relative}`
  if (decoded.state === 'not-yet-valid') return `Not valid yet, starts ${decoded.times.find((time) => time.claim === 'nbf')?.relative ?? 'later'}`
  return STATE_TEXT[decoded.state]
}

function buildJwtPage(): HTMLElement {
  let decoded: DecodedJwt | null = null
  let verifying = 0
  const input = h('textarea', { class: 'hx-tool-area', id: 'hx-jwt-input', spellcheck: 'false', 'aria-label': 'Token', placeholder: 'Paste a token, with or without "Bearer"', maxlength: String(MAX_JWT_CHARS) })
  const error = h('p', { class: 'hx-tool-error', id: 'hx-jwt-error', role: 'alert' })
  const result = h('div', { id: 'hx-jwt-result' })
  const key = h('textarea', { class: 'hx-tool-area', id: 'hx-jwt-key', spellcheck: 'false', 'aria-label': 'Secret or public key', placeholder: KEY_PLACEHOLDER, style: 'min-height:64px' })
  const verdict = h('p', { class: 'hx-tool-state', id: 'hx-jwt-verdict', role: 'status' })
  const verify = h('div', { class: 'hx-tool-card', id: 'hx-jwt-verify', hidden: true },
    h('h3', {}, 'Verify the signature'),
    h('p', { class: 'hx-tool-note' }, 'The signature is checked in this window with the key you paste. The key and the token are never sent anywhere and are not saved.'),
    key,
    h('div', { class: 'hx-tool-actions' }, h('button', { class: 'btn', type: 'button', id: 'hx-jwt-verify-run', onClick: () => void runVerify() }, 'Verify signature'), verdict))

  const showVerdict = (outcome: JwtVerification | null): void => {
    verdict.textContent = outcome ? outcome.message : ''
    verdict.className = `hx-tool-state${outcome ? (outcome.ok ? (outcome.valid ? ' valid' : ' expired') : ' no-expiry') : ''}`
    verdict.dataset.result = outcome ? (outcome.ok ? (outcome.valid ? 'valid' : 'invalid') : 'unavailable') : ''
  }

  async function runVerify(): Promise<void> {
    if (!decoded) return
    const ticket = ++verifying
    const outcome = await verifyJwt(decoded, key.value)
    if (ticket === verifying) showVerdict(outcome)
  }

  const card = (title: string, tone: 'header' | 'payload', value: Record<string, unknown>): HTMLElement => h('div', { class: 'hx-tool-card', 'data-part': tone }, h('h3', {}, title), h('pre', { class: `hx-tool-pre ${tone}` }, JSON.stringify(value, null, 2)))

  function render(): void {
    const text = input.value
    verifying++
    showVerdict(null)
    if (text.trim() === '') {
      decoded = null
      error.textContent = ''
      result.replaceChildren()
      verify.hidden = true
      return
    }
    const outcome = decodeJwt(text)
    if (!outcome.ok) {
      decoded = null
      error.textContent = outcome.error
      result.replaceChildren()
      verify.hidden = true
      return
    }
    decoded = outcome
    error.textContent = ''
    verify.hidden = false
    const alg = typeof outcome.header.alg === 'string' ? outcome.header.alg : null
    result.replaceChildren(
      h('div', { class: 'hx-jwt-summary' },
        h('p', { class: `hx-tool-state ${outcome.state}`, id: 'hx-jwt-state', 'data-state': outcome.state }, stateLine(outcome)),
        ...(alg ? [h('span', { class: 'hx-jwt-alg' }, alg)] : []),
        ...(outcome.times.length > 0
          ? [h('dl', { class: 'hx-tool-times', id: 'hx-jwt-times' }, ...outcome.times.flatMap((time) => [h('dt', {}, CLAIM_LABEL[time.claim]), h('dd', { 'data-claim': time.claim, title: new Date(time.seconds * 1000).toUTCString() }, `${new Date(time.seconds * 1000).toLocaleString()} (${time.relative})`)]))]
          : [])),
      h('div', { class: 'hx-jwt-parts' }, card('Header', 'header', outcome.header), card('Payload', 'payload', outcome.payload)))
  }
  const later = debounced(render)
  input.addEventListener('input', () => {
    if (input.value.length > MAX_JWT_CHARS) input.value = input.value.slice(0, MAX_JWT_CHARS)
    later()
  })
  const fill = (token: string): void => {
    input.value = token
    render()
    input.focus()
  }

  async function fromRequest(): Promise<void> {
    const tab = currentTab()
    if (!tab) return toast('Open a request first.', 'info')
    const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === tab.collectionId)
    const token = requestBearer(tab.draft, collection?.auth)
    if (!token) return toast('This request has no Bearer token.', 'info')
    const name = variableName(token)
    if (!name) return fill(token)
    const [info] = await http().describeVariables(httpUi.state.projectDir, tab.collectionId, httpUi.state.workspace?.activeEnvironmentId ?? null, [name])
    if (info?.value) return fill(info.value)
    const envId = httpUi.state.workspace?.activeEnvironmentId ?? null
    const holder = info?.source === 'globals' ? 'globals' : info?.source === 'environment' ? envId : null
    if (info?.secret && holder) {
      const value = await http().revealSecret(httpUi.state.projectDir, holder, name).catch(() => '')
      if (value) return fill(value)
    }
    toast(info?.secret ? `{{${name}}} is a secret that could not be read. Paste the token here instead.` : `{{${name}}} has no value in this environment.`, 'info')
  }

  function fromResponse(): void {
    const response = currentResponse()
    if (response.kind !== 'done') return toast('Send a request first.', 'info')
    const token = responseToken(response.response)
    if (token) fill(token)
    else toast('No token was found in this response.', 'info')
  }

  return h('div', { class: 'hx-tool hx-page' },
    h('div', { class: 'hx-page-head hx-tool-head' }, h('h2', {}, 'JWT decoder'), h('span', { class: 'hx-muted hx-tool-sub-note' }, 'decoded here, nothing is sent anywhere'), h('span', { class: 'hx-grow' }),
      h('button', { class: 'btn', type: 'button', id: 'hx-jwt-from-request', onClick: () => void fromRequest() }, 'From request'),
      h('button', { class: 'btn', type: 'button', id: 'hx-jwt-from-response', onClick: fromResponse }, 'From response'),
      h('button', { class: 'btn ghost', type: 'button', id: 'hx-jwt-clear', onClick: () => { key.value = ''; fill('') } }, 'Clear')),
    h('div', { class: 'hx-page-body hx-tool-body' }, input, error, result, verify))
}

export const jwtPage = (): HTMLElement => h('div', { class: 'hx-jwt-page hx-sectioned' }, buildJwtPage())
