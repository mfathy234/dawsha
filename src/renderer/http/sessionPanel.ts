import type { HistoryEntry, HttpApproval, HttpMethod } from '../../shared/http/types'
import { HTTP_METHODS } from '../../shared/http/types'
import type { PaneView } from '../derive'
import { h, icon } from '../dom'
import { classifyQuickInput, suggestSaved } from './curlDetect'
import { callerName, clockTime, formatMs, methodClass, pathOf, statusTone } from './format'
import { http } from './httpClient'
import { HX } from './httpIcons'
import { requestFromHistory } from './historyRequest'
import { httpUi } from './httpState'
import { ensureStarted } from './httpStart'
import { allRequests, openDraft, openSaved } from './httpWorkspace'
import { cachedResponse, loadStoredResponse, storedResponseView } from './storedResponse'
import { openMenu } from './menus'
import { openEnvMenu } from './tabsBar'
import { activeEnvironmentName } from './httpState'
import { blankRequest, splitQuery } from './requestModel'
import { showView } from '../actions'
import { toast } from '../components/toast'
import { usesKeychain } from './approvalInfo'
import { refreshHistory } from './httpActions'

const agentLetter = (agent: string): string => agent.charAt(0).toUpperCase()

function mark(agent: string, small = false): HTMLElement {
  return h('span', { class: `hx-agent-mark ${agent.toLowerCase()}${small ? ' sm' : ''}`, 'aria-hidden': 'true' }, agentLetter(agent))
}

function editFirst(approval: HttpApproval): void {
  const saved = approval.requestName ? allRequests().find((entry) => entry.name === approval.requestName) : undefined
  showView('http')
  if (saved) openSaved(saved.collectionId, saved.id)
  else {
    const split = splitQuery(approval.url)
    const body = approval.bodyPreview.trim()
    openDraft({ ...blankRequest(approval.requestName ?? split.url), method: approval.method as HttpMethod, url: split.url, params: split.params, body: body === '' ? { type: 'none' } : { type: 'raw', language: 'json', text: approval.bodyPreview } })
  }
  toast('Opened in the HTTP tab so you can edit it before sending. The approval stays pending.', 'info')
}

function approvalCard(approval: HttpApproval): HTMLElement {
  let always = false
  const check = h('button', { class: 'hx-always', type: 'button', role: 'checkbox', 'aria-checked': 'false', onClick: () => { always = !always; check.setAttribute('aria-checked', String(always)); box.classList.toggle('on', always) } })
  const box = h('span', { class: 'hx-check' })
  check.append(box, `Always on ${approval.environmentName}`)
  const answer = (value: 'allow' | 'deny'): void => void http().answerApproval(approval.id, value === 'allow' && always ? 'always-env' : value)
  const card = h(
    'div',
    { class: 'hx-approval', role: 'group', tabindex: '0', 'aria-label': `${callerName(approval.caller)} wants to send a ${approval.method}`, 'data-approval': approval.id },
    h('div', { class: 'who' }, mark(approval.caller.agent), h('span', {}, `${callerName(approval.caller)} wants to send a write`), h('span', { class: 'hx-grow' }), h('b', {}, approval.environmentName)),
    h('pre', {}, h('span', { class: methodClass(approval.method) }, approval.method), ` ${approval.url}\n${approval.bodyPreview}`, approval.requestName ? h('span', { class: 'hx-muted' }, `\nfrom: ${approval.requestName}${usesKeychain(approval) ? ' · auth from keychain' : ''}`) : null),
    h('div', { class: 'foot' }, h('button', { class: 'hx-allow', type: 'button', 'data-approval-allow': '', onClick: () => answer('allow') }, 'Allow ', h('span', { class: 'hx-kb' }, 'Enter')), h('button', { class: 'hx-ghost', type: 'button', 'data-approval-deny': '', onClick: () => answer('deny') }, 'Deny ', h('span', { class: 'hx-kb' }, 'Esc')), h('button', { class: 'hx-ghost', type: 'button', 'data-approval-edit': '', onClick: () => editFirst(approval) }, 'Edit first'), h('span', { class: 'hx-grow' }), check)
  )
  card.addEventListener('keydown', (event) => {
    if (event.target !== card && (event.target as HTMLElement).tagName === 'BUTTON') return
    if (event.key === 'Enter') { event.preventDefault(); answer('allow') }
    else if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); answer('deny') }
  })
  return card
}

export class HttpSessionPanel {
  readonly el = h('div', { class: 'hx-panel' })
  private readonly input = h('input', { class: 'hx-cell hx-mono', type: 'text', placeholder: 'URL, curl, or a saved request', 'aria-label': 'Quick request', spellcheck: 'false', autocomplete: 'off', dir: 'ltr', id: 'hx-quick-url', style: 'font-size:12px' })
  private readonly methodButton = h('button', { class: 'hx-method hx-m-GET', type: 'button', 'aria-haspopup': 'menu', 'aria-label': 'Method: GET', onClick: () => this.pickMethod() }, 'GET')
  private readonly send = h('button', { class: 'hx-primary', type: 'button', id: 'hx-quick-send', disabled: true, onClick: () => void this.run() }, 'Send')
  private readonly suggest = h('div', { class: 'hx-suggest' })
  private readonly feed = h('div', { class: 'hx-feed', role: 'list', 'aria-label': 'HTTP calls from this session' })
  private readonly envButton = h('button', { class: 'hx-env-btn', type: 'button', 'aria-haspopup': 'menu', onClick: () => openEnvMenu(this.envButton) })
  private method: HttpMethod = 'GET'
  private view: PaneView | null = null
  private open = new Set<string>()
  private signature = ''
  private hint = h('div', { class: 'hx-muted', style: 'font-size:12px' }, 'Paste a curl here, or type the name of a saved request · Ctrl+Enter')

  constructor() {
    this.el.append(
      h('div', { class: 'hx-panel-head' }, h('b', {}, 'HTTP'), this.envButton, h('button', { class: 'hx-ghost', type: 'button', id: 'hx-open-in-http', onClick: () => this.openWorkspace() }, icon(HX.ext), 'Open in HTTP')),
      h('div', { class: 'hx-quick' }, h('div', { class: 'hx-reqline' }, this.methodButton, h('div', { class: 'hx-url' }, this.input), this.send), this.suggest, this.hint),
      this.feed
    )
    this.input.addEventListener('input', () => this.onInput())
    this.input.addEventListener('keydown', (event) => { if (event.key === 'Enter' && !event.isComposing) { event.preventDefault(); void this.run() } })
    this.input.addEventListener('paste', (event) => {
      const text = event.clipboardData?.getData('text') ?? ''
      if (!/^\s*curl(\.exe)?\s/i.test(text)) return
      event.preventDefault()
      this.input.value = text.trim()
      this.onInput()
    })
    httpUi.subscribe((scopes) => {
      if (this.view && (scopes.has('side') || scopes.has('chrome'))) this.render()
    })
  }

  show(view: PaneView): void {
    ensureStarted()
    this.view = view
    this.el.hidden = false
    this.render()
  }

  hide(): void {
    this.view = null
    this.el.hidden = true
  }

  private paneId(): string {
    return this.view?.pane.id ?? ''
  }

  private onInput(): void {
    const text = this.input.value
    this.send.disabled = text.trim() === ''
    const saved = allRequests()
    this.renderSuggestions(suggestSaved(text, saved))
  }

  private renderSuggestions(items: { id: string; collectionId: string; name: string }[]): void {
    this.suggest.replaceChildren(...items.map((item) => h('button', { class: 'hx-ghost small', type: 'button', onClick: () => { this.input.value = item.name; this.suggest.replaceChildren(); this.input.focus() } }, item.name)))
  }

  private pickMethod(): void {
    openMenu(this.methodButton, HTTP_METHODS.map((method) => ({ label: method, tick: method === this.method, onSelect: () => { this.method = method; this.methodButton.textContent = method; this.methodButton.className = `hx-method ${methodClass(method)}` } })), 150)
  }

  private openWorkspace(entry?: HistoryEntry): void {
    showView('http')
    if (entry) openDraft(requestFromHistory(entry))
  }

  private async run(): Promise<void> {
    const text = this.input.value.trim()
    if (text === '' || !this.view) return
    const intent = classifyQuickInput(text, allRequests(), this.method)
    if (intent.kind === 'curl') {
      const parsed = await http().parseCurl(intent.text)
      if (!parsed.ok) return void this.hint.replaceChildren(parsed.error)
      return void this.sendRequest(parsed.request, null)
    }
    if (intent.kind === 'saved') {
      const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === intent.saved.collectionId)
      const saved = collection?.requests[intent.saved.id]
      if (saved) return void this.sendRequest(saved, collection?.id ?? null)
    }
    if (intent.kind !== 'url') return
    const split = splitQuery(intent.url)
    this.sendRequest({ ...blankRequest(split.url), method: intent.method as HttpMethod, url: split.url, params: split.params }, null)
  }

  private async sendRequest(request: ReturnType<typeof blankRequest>, collectionId: string | null): Promise<void> {
    this.send.disabled = true
    const result = await http().send({ projectDir: httpUi.state.projectDir, request, collectionId, environmentId: httpUi.state.workspace?.activeEnvironmentId ?? null, caller: { kind: 'user', paneId: this.paneId() } })
    this.send.disabled = false
    this.hint.textContent = result.ok ? `Sent. ${result.response.status} ${result.response.statusText} in ${formatMs(result.response.timing.totalMs)}` : result.message
    await refreshHistory()
  }

  private callCard(entry: HistoryEntry): HTMLElement {
    const open = this.open.has(entry.id)
    const tone = statusTone(entry.status)
    if (open) loadStoredResponse(entry.id, () => this.render())
    const by = entry.caller.kind === 'agent' ? [mark(entry.caller.agent, true), `${callerName(entry.caller)} · ${clockTime(entry.at)}`] : [`${callerName(entry.caller)} · ${clockTime(entry.at)}`]
    const card = h(
      'div',
      { class: `hx-call${open ? ' open' : ''}`, role: 'listitem', tabindex: '0', 'aria-expanded': String(open), 'data-call': entry.id,
        onClick: () => { this.open = open ? new Set([...this.open].filter((id) => id !== entry.id)) : new Set([...this.open, entry.id]); this.render() },
        onKeydown: (event: Event) => { const key = (event as KeyboardEvent).key; if (key === 'Enter' || key === ' ') { event.preventDefault(); (event.currentTarget as HTMLElement).click() } } },
      h('div', { class: 'top' }, h('span', { class: methodClass(entry.method) }, entry.method), h('span', { class: 'p', title: entry.url }, pathOf(entry.url)), h('span', { class: `hx-status ${tone}` }, entry.status === null ? 'err' : String(entry.status)), h('span', { class: 'hx-muted' }, formatMs(entry.totalMs))),
      h('div', { class: 'by' }, ...by),
      open ? h('div', { class: 'more' }, h('div', { class: 'hx-mono hx-muted', style: 'font-size:11.5px;word-break:break-all;user-select:text' }, entry.url), storedResponseView(cachedResponse(entry.id)), h('div', {}, h('button', { class: 'hx-ghost small', type: 'button', 'data-open-call': entry.id, onClick: (event: Event) => { event.stopPropagation(); entry.collectionId && entry.requestId && httpUi.state.workspace?.collections.some((c) => c.id === entry.collectionId && entry.requestId! in c.requests) ? (showView('http'), openSaved(entry.collectionId, entry.requestId)) : this.openWorkspace(entry) } }, icon(HX.ext), 'Open in HTTP'))) : null
    )
    return card
  }

  private render(): void {
    if (!this.view) return
    const paneId = this.paneId()
    const approvals = httpUi.state.approvals.filter((entry) => entry.caller.paneId === paneId)
    const calls = httpUi.state.history.filter((entry) => entry.paneId === paneId)
    const signature = JSON.stringify([paneId, approvals.map((entry) => entry.id), calls.map((entry) => [entry.id, entry.status, cachedResponse(entry.id) === undefined]), [...this.open], activeEnvironmentName()])
    if (signature === this.signature) return
    this.signature = signature
    this.envButton.replaceChildren(icon(HX.env), h('b', {}, activeEnvironmentName()), icon(HX.chev))
    this.feed.replaceChildren(...approvals.map(approvalCard), ...calls.map((entry) => this.callCard(entry)), ...(approvals.length + calls.length === 0 ? [h('p', { class: 'hx-hint', style: 'padding:6px 4px' }, 'Calls this session makes, by you or the agent, show up here.')] : []))
  }
}
