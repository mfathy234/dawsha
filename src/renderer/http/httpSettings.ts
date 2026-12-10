import { DEFAULT_HTTP_SETTINGS, HTTP_BODY_CAP_MAX_BYTES, HTTP_HISTORY_LIMIT_MAX, type AgentAccess, type HttpSettings } from '../../shared/http/types'
import { h, icon } from '../dom'
import { HX } from './httpIcons'
import { http } from './httpClient'
import { clearCookiesFlow, clearHistoryFlow } from './httpClear'
import { httpUi } from './httpState'
import { ensureStarted } from './httpStart'
import { openMenu } from './menus'

const ACCESS: { id: AgentAccess; label: string; text: string }[] = [
  { id: 'off', label: 'Off', text: 'Agents cannot use HTTP, and the dawsha-http MCP server is removed from their config.' },
  { id: 'ask-writes', label: 'Ask for writes', text: 'GET, HEAD and OPTIONS go through. POST, PUT, PATCH and DELETE wait for you in the session panel.' },
  { id: 'ask-all', label: 'Ask for every request', text: 'Every request an agent sends waits for your approval.' },
  { id: 'never-ask', label: 'Never ask', text: 'Agents send everything without asking. Use it only for local servers.' }
]

const MB = 1024 * 1024

function row(title: string, control: Node, ...notes: Node[]): HTMLElement {
  return h('div', { class: 'set-row' }, h('div', { class: 'set-main' }, h('div', { class: 'set-name' }, title), ...notes), h('div', { class: 'set-control' }, control))
}

function numberField(id: string, label: string, value: number, min: number, max: number, onCommit: (value: number) => void): HTMLInputElement {
  const input = h('input', { class: 'text-input', id, type: 'number', min: String(min), max: String(max), step: '1', value: String(value), 'aria-label': label, style: 'width:96px' })
  input.addEventListener('change', () => {
    const parsed = Number(input.value)
    const next = input.value.trim() === '' || !Number.isFinite(parsed) ? value : Math.min(max, Math.max(min, Math.round(parsed)))
    input.value = String(next)
    value = next
    onCommit(next)
  })
  return input
}

export class HttpSettingsPanel {
  private settings: HttpSettings = { ...DEFAULT_HTTP_SETTINGS }
  private loaded = false
  readonly el = h('div', { class: 'hx-set', style: 'display:contents' })

  rows(): HTMLElement[] {
    ensureStarted()
    if (!this.loaded) {
      this.loaded = true
      void http().settings().then((settings) => { this.settings = settings; this.draw() })
    }
    this.draw()
    return [this.el]
  }

  private save(change: Partial<HttpSettings>): void {
    this.settings = { ...this.settings, ...change }
    void http().saveSettings(this.settings)
    this.draw()
  }

  private accessRow(): HTMLElement {
    const current = ACCESS.find((entry) => entry.id === this.settings.agentAccess) ?? ACCESS[1]
    const select = h('select', { class: 'text-input', id: 'http-agent-access', 'aria-label': 'Agent access', style: 'min-width:190px' }, ...ACCESS.map((entry) => h('option', { value: entry.id, selected: entry.id === current.id }, entry.label)))
    select.addEventListener('change', () => this.save({ agentAccess: select.value as AgentAccess }))
    return row('Agent access', select, h('p', { class: 'hint' }, current.text))
  }

  private trustedRow(): HTMLElement {
    const environments = httpUi.state.workspace?.environments ?? []
    const trusted = this.settings.trustedWriteEnvironments
    const chips = trusted.map((id) => {
      const name = environments.find((entry) => entry.id === id)?.name ?? id
      return h('button', { class: 'btn small', type: 'button', 'aria-label': `Stop trusting ${name}`, title: `Stop trusting ${name}`, onClick: () => this.save({ trustedWriteEnvironments: trusted.filter((entry) => entry !== id) }) }, name, icon(HX.x))
    })
    const add = h('button', { class: 'btn small', type: 'button', id: 'http-trust-add', 'aria-haspopup': 'menu', disabled: environments.every((entry) => trusted.includes(entry.id)), onClick: () => openMenu(add, environments.filter((entry) => !trusted.includes(entry.id)).map((entry) => ({ label: entry.name, onSelect: () => this.save({ trustedWriteEnvironments: [...trusted, entry.id] }) })), 220) }, icon(HX.plus), 'Trust an environment')
    return row('Trusted environments', h('div', { class: 'hx-pill-list' }, ...chips, add), h('p', { class: 'hint' }, 'Agents never ask before writing in these environments.'))
  }

  private draw(): void {
    const { historyLimit, bodyCapBytes } = this.settings
    this.el.replaceChildren(
      this.accessRow(),
      this.trustedRow(),
      row('History size', numberField('http-history-limit', 'History size', historyLimit, 10, HTTP_HISTORY_LIMIT_MAX, (value) => this.save({ historyLimit: value })), h('p', { class: 'hint' }, 'How many sent requests are kept on this computer.')),
      row('Body cap', numberField('http-body-cap', 'Body cap in megabytes', Math.round(bodyCapBytes / MB), 1, HTTP_BODY_CAP_MAX_BYTES / MB, (value) => this.save({ bodyCapBytes: value * MB })), h('p', { class: 'hint' }, 'Megabytes. Larger responses are saved to a file instead of shown.')),
      row('History', h('button', { class: 'btn small danger-text', type: 'button', id: 'http-clear-history', onClick: () => void clearHistoryFlow() }, 'Clear history…'), h('p', { class: 'hint' }, 'Removes every sent request from the list. Collections stay.')),
      row('Cookies', h('button', { class: 'btn small danger-text', type: 'button', id: 'http-clear-cookies', onClick: () => void clearCookiesFlow() }, 'Clear cookies…'), h('p', { class: 'hint' }, 'Empties the cookie jar for this workspace.'))
    )
  }
}
