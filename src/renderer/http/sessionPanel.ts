import type { HistoryEntry, HttpApproval, HttpMethod, HttpRequest, KeyValue } from '../../shared/http/types'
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
import { folderOfPane, store } from '../state'
import { toast } from '../components/toast'
import { usesKeychain } from './approvalInfo'
import { showHttp, returnFor } from './httpReturn'
import { elapsed } from './responsePane'

const agentLetter = (agent: string): string => agent.charAt(0).toUpperCase()

function mark(agent: string, small = false): HTMLElement {
  return h('span', { class: `hx-agent-mark ${agent.toLowerCase()}${small ? ' sm' : ''}`, 'aria-hidden': 'true' }, agentLetter(agent))
}

function editFirst(approval: HttpApproval): void {
  const saved = approval.requestName ? allRequests().find((entry) => entry.name === approval.requestName) : undefined
  showHttp(returnFor(approval.caller.paneId))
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
    h('div', { class: 'who' }, mark(approval.caller.agent), h('span', {}, `${callerName(approval.caller)} wants to send a request`), h('span', { class: 'hx-grow' }), h('b', {}, approval.environmentName)),
    h('pre', {}, h('span', { class: methodClass(approval.method) }, approval.method), ` ${approval.url}\n${approval.bodyPreview}`, approval.requestName ? h('span', { class: 'hx-muted' }, `\nfrom: ${approval.requestName}${usesKeychain(approval) ? ' · auth from keychain' : ''}`) : null),
    h('div', { class: 'foot' }, h('button', { class: 'hx-allow', type: 'button', 'data-approval-allow': '', onClick: () => answer('allow') }, 'Allow ', h('span', { class: 'hx-kb' }, 'Enter')), h('button', { class: 'btn ghost', type: 'button', 'data-approval-deny': '', onClick: () => answer('deny') }, 'Deny ', h('span', { class: 'hx-kb' }, 'Esc')), h('button', { class: 'btn ghost', type: 'button', 'data-approval-edit': '', onClick: () => editFirst(approval) }, 'Edit first'), h('span', { class: 'hx-grow' }), check)
  )
  card.addEventListener('keydown', (event) => {
    if (event.target !== card && (event.target as HTMLElement).tagName === 'BUTTON') return
    if (event.key === 'Enter') { event.preventDefault(); answer('allow') }
    else if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); answer('deny') }
  })
  return card
}


function withQuery(request: HttpRequest): string {
  const query = request.params.filter((param) => param.enabled !== false && param.key !== '').map((param) => `${encodeURIComponent(param.key)}=${encodeURIComponent(param.value)}`).join('&')
  return query === '' ? request.url : `${request.url}${request.url.includes('?') ? '&' : '?'}${query}`
}

export class HttpSessionPanel {
  readonly el = h('div', { class: 'hx-panel' })
  private readonly input = h('input', { class: 'hx-cell hx-mono', type: 'text', placeholder: 'URL, curl, or a saved request', 'aria-label': 'Quick request', spellcheck: 'false', autocomplete: 'off', dir: 'ltr', id: 'hx-quick-url', style: 'font-size:12px' })
  private readonly methodButton = h('button', { class: 'hx-method hx-m-GET', type: 'button', 'aria-haspopup': 'menu', 'aria-label': 'Method: GET', onClick: () => this.pickMethod() }, 'GET')
  private readonly send = h('button', { class: 'hx-primary', type: 'button', id: 'hx-quick-send', disabled: true, onClick: () => void this.run() }, 'Send')
  private readonly suggest = h('div', { class: 'hx-suggest' })
  private readonly detail = h('div', { class: 'hx-quick-detail', id: 'hx-quick-detail' })
  private readonly detailToggle = h('button', { class: 'btn ghost small', type: 'button', id: 'hx-quick-more', 'aria-expanded': 'false', onClick: () => { this.expanded = !this.expanded; this.renderDetail() } })
  private readonly feed = h('div', { class: 'hx-feed', role: 'list', 'aria-label': 'HTTP calls from this session' })
  private readonly envButton = h('button', { class: 'hx-env-btn', type: 'button', 'aria-haspopup': 'menu', onClick: () => openEnvMenu(this.envButton) })
  private method: HttpMethod = 'GET'
  private draft: HttpRequest = blankRequest('Quick request')
  private expanded = false
  private calls: HistoryEntry[] = []
  /** The project each listed call was saved under, so its stored response is read from the same place. */
  private readonly callDirs = new Map<string, string | null>()
  private view: PaneView | null = null
  private open = new Set<string>()
  private signature = ''
  private hint = h('div', { class: 'hx-muted hx-quick-hint', id: 'hx-quick-hint' }, 'Paste a curl here, or type the name of a saved request · Ctrl+Enter')

  constructor() {
    this.el.append(
      h('div', { class: 'hx-panel-head' }, h('b', {}, 'HTTP'), this.envButton, h('button', { class: 'btn ghost', type: 'button', id: 'hx-open-in-http', onClick: () => this.openWorkspace() }, icon(HX.ext), 'Open in HTTP')),
      h('div', { class: 'hx-quick' }, h('div', { class: 'hx-reqline' }, this.methodButton, h('div', { class: 'hx-url' }, this.input), this.send), this.suggest, this.detailToggle, this.detail, this.hint),
      this.feed
    )
    this.input.addEventListener('input', () => this.onInput())
    this.input.addEventListener('keydown', (event) => { if (event.key === 'Enter' && !event.isComposing) { event.preventDefault(); void this.run() } })
    this.input.addEventListener('paste', (event) => {
      const text = event.clipboardData?.getData('text') ?? ''
      if (!/^\s*curl(\.exe)?\s/i.test(text)) return
      event.preventDefault()
      void this.fillFromCurl(text.trim())
    })
    this.renderDetail()
    httpUi.subscribe((scopes) => {
      if (this.view && (scopes.has('side') || scopes.has('chrome'))) this.render()
    })
    http().onHistory(() => void this.refreshCalls())
  }

  show(view: PaneView): void {
    ensureStarted()
    const changed = this.view?.pane.id !== view.pane.id
    this.view = view
    this.el.hidden = false
    if (changed) { this.calls = []; this.signature = '' }
    this.render()
    void this.refreshCalls()
  }

  hide(): void {
    this.view = null
    this.el.hidden = true
  }

  private paneId(): string {
    return this.view?.pane.id ?? ''
  }

  private paneDir(): string | null {
    return this.view ? folderOfPane(store.state, this.view.pane) : httpUi.state.projectDir
  }

  private async refreshCalls(): Promise<void> {
    const paneId = this.paneId()
    if (!this.view) return
    const dirs = [...new Set([this.paneDir(), httpUi.state.projectDir])]
    try {
      const lists = await Promise.all(dirs.map((dir) => http().history(dir, { paneId, limit: 100 })))
      if (this.paneId() !== paneId) return
      lists.forEach((list, at) => list.forEach((entry) => this.callDirs.set(entry.id, dirs[at])))
      const seen = new Set<string>()
      this.calls = lists.flat().filter((entry) => (seen.has(entry.id) ? false : (seen.add(entry.id), true))).sort((a, b) => b.at - a.at)
      this.render()
    } catch {
      return
    }
  }

  private onInput(): void {
    const text = this.input.value
    this.send.disabled = text.trim() === ''
    const saved = allRequests()
    this.renderSuggestions(suggestSaved(text, saved))
  }

  private renderSuggestions(items: { id: string; collectionId: string; name: string }[]): void {
    this.suggest.replaceChildren(...items.map((item) => h('button', { class: 'btn ghost small', type: 'button', onClick: () => { this.input.value = item.name; this.suggest.replaceChildren(); this.input.focus() } }, item.name)))
  }

  private setMethod(method: HttpMethod): void {
    this.method = method
    this.methodButton.textContent = method
    this.methodButton.className = `hx-method ${methodClass(method)}`
    this.methodButton.setAttribute('aria-label', `Method: ${method}`)
  }

  private pickMethod(): void {
    openMenu(this.methodButton, HTTP_METHODS.map((method) => ({ label: method, tick: method === this.method, onSelect: () => this.setMethod(method) })), 150)
  }

  private async fillFromCurl(text: string): Promise<void> {
    try {
      const parsed = await http().parseCurl(text)
      if (!parsed.ok) return void this.hint.replaceChildren(parsed.error)
      this.draft = parsed.request
      this.setMethod(parsed.request.method)
      this.input.value = withQuery(parsed.request)
      this.expanded = false
      this.send.disabled = false
      this.suggest.replaceChildren()
      this.renderDetail()
      this.hint.textContent = 'Edit the headers and body if you want, then press Send.'
    } catch (error) {
      this.hint.textContent = error instanceof Error ? error.message : 'That curl could not be read.'
    }
  }

  private setHeaders(headers: KeyValue[]): void {
    this.draft = { ...this.draft, headers }
  }

  private renderDetail(): void {
    const headers = this.draft.headers
    const body = this.draft.body
    const filled = headers.length > 0 || body.type !== 'none'
    const open = this.expanded || filled
    this.detailToggle.hidden = filled
    this.detailToggle.textContent = this.expanded ? 'Hide headers and body' : 'Add headers or body'
    this.detailToggle.setAttribute('aria-expanded', String(this.expanded))
    this.detail.hidden = !open
    if (!open) return void this.detail.replaceChildren()
    const rows = headers.map((header, index) => {
      const key = h('input', { class: 'hx-cell hx-mono', type: 'text', value: header.key, placeholder: 'Header', 'aria-label': `Header ${index + 1} name`, spellcheck: 'false', autocomplete: 'off', dir: 'ltr' })
      const value = h('input', { class: 'hx-cell hx-mono', type: 'text', value: header.value, placeholder: 'Value', 'aria-label': `Header ${index + 1} value`, spellcheck: 'false', autocomplete: 'off', dir: 'ltr' })
      const edit = (): void => this.setHeaders(this.draft.headers.map((entry, at) => (at === index ? { ...entry, key: key.value, value: value.value } : entry)))
      key.addEventListener('input', edit)
      value.addEventListener('input', edit)
      return h('div', { class: 'hx-quick-row' }, key, value, h('button', { class: 'hx-icon small', type: 'button', 'aria-label': `Remove header ${header.key || index + 1}`, title: 'Remove header', onClick: () => { this.setHeaders(this.draft.headers.filter((_, at) => at !== index)); this.renderDetail() } }, icon(HX.x)))
    })
    const text = body.type === 'raw' ? body.text : body.type === 'none' ? '' : null
    const area = text === null ? null : h('textarea', { class: 'hx-quick-body hx-mono', 'aria-label': 'Body', placeholder: 'Body', spellcheck: 'false', rows: '4', dir: 'ltr' }, text)
    area?.addEventListener('input', () => { this.draft = { ...this.draft, body: area.value === '' ? { type: 'none' } : { type: 'raw', language: this.draft.body.type === 'raw' ? this.draft.body.language : 'text', text: area.value } } })
    this.detail.replaceChildren(
      ...rows,
      h('button', { class: 'btn ghost small', type: 'button', onClick: () => { this.setHeaders([...this.draft.headers, { key: '', value: '', enabled: true }]); this.renderDetail(); this.detail.querySelectorAll<HTMLInputElement>('.hx-quick-row:last-of-type input')[0]?.focus() } }, icon(HX.plus), 'Add header'),
      area ?? h('div', { class: 'hx-muted', style: 'font-size:12px' }, `This body is a ${body.type} body and stays as it was.`)
    )
  }

  private openWorkspace(entry?: HistoryEntry): void {
    showHttp(returnFor(this.paneId()))
    if (entry) openDraft(requestFromHistory(entry, cachedResponse(entry.id)))
  }

  private async run(): Promise<void> {
    const text = this.input.value.trim()
    if (text === '' || !this.view) return
    const intent = classifyQuickInput(text, allRequests(), this.method)
    if (intent.kind === 'curl') {
      try {
        const parsed = await http().parseCurl(intent.text)
        if (!parsed.ok) return void this.hint.replaceChildren(parsed.error)
        return void this.sendRequest(parsed.request, null, this.paneDir())
      } catch (error) {
        return void (this.hint.textContent = error instanceof Error ? error.message : 'That curl could not be read.')
      }
    }
    if (intent.kind === 'saved') {
      const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === intent.saved.collectionId)
      const saved = collection?.requests[intent.saved.id]
      if (saved) return void this.sendRequest(saved, collection?.id ?? null, httpUi.state.projectDir)
    }
    if (intent.kind !== 'url') return
    const split = splitQuery(intent.url)
    const method = intent.method as HttpMethod
    this.sendRequest({ ...this.draft, name: split.url, method, url: split.url, params: split.params }, null, this.paneDir())
  }

  private sendingRow(startedAt: number, cancel: () => void): HTMLElement {
    return h('div', { class: 'hx-quick-sending', role: 'status' }, h('span', { style: 'color:var(--hx-blue)' }, 'Sending…'), elapsed(startedAt), h('span', { class: 'hx-grow' }), h('button', { class: 'btn ghost small', type: 'button', id: 'hx-quick-cancel', onClick: cancel }, 'Cancel'))
  }

  private async sendRequest(request: HttpRequest, collectionId: string | null, projectDir: string | null): Promise<void> {
    if (this.send.dataset.sending === '1') return
    this.send.dataset.sending = '1'
    this.send.disabled = true
    const startedAt = Date.now()
    this.hint.replaceChildren(this.sendingRow(startedAt, () => void http().cancel(projectDir, request.id).catch(() => undefined)))
    const environmentId = projectDir === httpUi.state.projectDir ? httpUi.state.workspace?.activeEnvironmentId ?? null : null
    try {
      const result = await http().send({ projectDir, request, collectionId, environmentId, caller: { kind: 'user', paneId: this.paneId() } })
      this.hint.textContent = result.ok ? `Sent. ${result.response.status} ${result.response.statusText} in ${formatMs(result.response.timing.totalMs)}` : result.message
    } catch (error) {
      this.hint.textContent = error instanceof Error ? error.message : 'The request failed.'
    } finally {
      delete this.send.dataset.sending
      this.send.disabled = this.input.value.trim() === ''
    }
    await this.refreshCalls()
  }

  private callCard(entry: HistoryEntry): HTMLElement {
    const open = this.open.has(entry.id)
    const tone = statusTone(entry.status)
    if (open) loadStoredResponse(entry.id, () => this.render(), this.callDirs.get(entry.id) ?? this.paneDir())
    const by = entry.caller.kind === 'agent' ? [mark(entry.caller.agent, true), `${callerName(entry.caller)} · ${clockTime(entry.at)}`] : [`${callerName(entry.caller)} · ${clockTime(entry.at)}`]
    const card = h(
      'div',
      { class: `hx-call${open ? ' open' : ''}`, role: 'listitem', tabindex: '0', 'aria-expanded': String(open), 'data-call': entry.id,
        onClick: () => { this.open = open ? new Set([...this.open].filter((id) => id !== entry.id)) : new Set([...this.open, entry.id]); this.render() },
        onKeydown: (event: Event) => { const key = (event as KeyboardEvent).key; if (key === 'Enter' || key === ' ') { event.preventDefault(); (event.currentTarget as HTMLElement).click() } } },
      h('div', { class: 'top' }, h('span', { class: methodClass(entry.method) }, entry.method), h('span', { class: 'p', title: entry.url }, pathOf(entry.url)), h('span', { class: `hx-status ${tone}` }, entry.status === null ? 'err' : String(entry.status)), h('span', { class: 'hx-muted' }, formatMs(entry.totalMs))),
      h('div', { class: 'by' }, ...by),
      open ? h('div', { class: 'more' }, h('div', { class: 'hx-mono hx-muted', style: 'font-size:11.5px;word-break:break-all;user-select:text' }, entry.url), storedResponseView(cachedResponse(entry.id), entry.status), h('div', {}, h('button', { class: 'btn ghost small', type: 'button', 'data-open-call': entry.id, onClick: (event: Event) => { event.stopPropagation(); entry.collectionId && entry.requestId && httpUi.state.workspace?.collections.some((c) => c.id === entry.collectionId && entry.requestId! in c.requests) ? (showHttp(returnFor(this.paneId())), openSaved(entry.collectionId, entry.requestId)) : this.openWorkspace(entry) } }, icon(HX.ext), 'Open in HTTP'))) : null
    )
    return card
  }

  private render(): void {
    if (!this.view) return
    const paneId = this.paneId()
    const approvals = httpUi.state.approvals.filter((entry) => entry.caller.paneId === paneId)
    const calls = this.calls
    const signature = JSON.stringify([paneId, approvals.map((entry) => entry.id), calls.map((entry) => [entry.id, entry.status, cachedResponse(entry.id) === undefined]), [...this.open], activeEnvironmentName()])
    if (signature === this.signature) return
    this.signature = signature
    this.envButton.replaceChildren(icon(HX.env), h('b', {}, activeEnvironmentName()), icon(HX.chev))
    this.feed.replaceChildren(...approvals.map(approvalCard), ...calls.map((entry) => this.callCard(entry)), ...(approvals.length + calls.length === 0 ? [h('p', { class: 'hx-hint', style: 'padding:6px 4px' }, 'Calls this session makes, by you or the agent, show up here.')] : []))
  }
}
