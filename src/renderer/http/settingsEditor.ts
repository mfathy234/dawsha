import { DEFAULT_SETTINGS, type HttpRequest, type RequestSettings } from '../../shared/http/types'
import { h } from '../dom'
import { editActive } from './httpActions'
import { effectiveSetting } from './requestModel'
import { hxToggle } from './ui'

type BoolKey = 'followRedirects' | 'useCookieJar' | 'encodeUrl' | 'useSystemProxy'

const ROWS: { key: BoolKey; label: string; text: string }[] = [
  { key: 'followRedirects', label: 'Follow redirects', text: 'Up to the limit below, keeping the method on 307 and 308' },
  { key: 'useCookieJar', label: 'Send cookies from the jar', text: 'Cookies set by earlier responses on the same host' },
  { key: 'encodeUrl', label: 'Encode URL automatically', text: 'Percent-encode the path and query' },
  { key: 'useSystemProxy', label: 'Use the system proxy', text: 'Reads HTTPS_PROXY and the OS settings' }
]

const setting = <K extends keyof RequestSettings>(key: K, value: RequestSettings[K]) => (draft: HttpRequest): HttpRequest => ({ ...draft, settings: { ...draft.settings, [key]: value } })

function numberRow(request: HttpRequest, key: 'timeoutMs' | 'maxRedirects', label: string, unit: string): HTMLElement {
  const input = h('input', { class: 'hx-cell hx-mono', type: 'number', min: '0', value: String(effectiveSetting(request, key)), 'aria-label': label, style: 'width:90px;text-align:end' })
  input.addEventListener('change', () => {
    const parsed = Number(input.value)
    const next = Number.isFinite(parsed) && parsed >= 0 ? Math.round(parsed) : DEFAULT_SETTINGS[key]
    input.value = String(next)
    editActive(setting(key, next))
  })
  return h('div', { class: 'hx-setrow' }, h('div', {}, label), input, h('span', { class: 'hx-muted' }, unit))
}

export function settingsEditor(request: HttpRequest): HTMLElement {
  const ssl = effectiveSetting(request, 'verifySsl')
  const sslToggle = hxToggle(ssl === 'on', 'Verify SSL certificates', (value) => { editActive(setting('verifySsl', value ? 'on' : 'off'), 'request') })
  return h(
    'div',
    {},
    h('div', { class: 'hx-setrow' }, h('div', {}, h('div', {}, 'Verify SSL certificates'), h('div', { class: 'hx-muted', style: 'font-size:12px' }, ssl === 'auto' ? 'Automatic: off for localhost, on everywhere else' : 'Always, for this request')), sslToggle),
    ...ROWS.map((row) => h('div', { class: 'hx-setrow' }, h('div', {}, h('div', {}, row.label), h('div', { class: 'hx-muted', style: 'font-size:12px' }, row.text)), hxToggle(effectiveSetting(request, row.key), row.label, (value) => editActive(setting(row.key, value), 'request')))),
    numberRow(request, 'maxRedirects', 'Maximum redirects', 'redirects'),
    numberRow(request, 'timeoutMs', 'Timeout', 'ms')
  )
}
