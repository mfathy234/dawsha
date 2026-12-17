import type { HttpResponse, SendFailureCode } from '../../shared/http/types'
import { resolveRequest } from '../../shared/http/variables'
import { h } from '../dom'
import { errorHint, unresolvedNames, usesVariables } from './errorHint'
import { formatBytes, formatMs, statusTone } from './format'
import { cancelActive, saveAsExample, sendActive, toggleConsole } from './httpActions'
import { HX } from './httpIcons'
import { currentResponse, currentTab, httpUi, type ResTab } from './httpState'
import { effectiveSetting } from './requestModel'
import { bodyTab } from './responseBody'
import { diffTab } from './responseDiffView'
import { responseDiffers } from '../../shared/http/diff'
import { cookiesTab, headersTab, testsTab, timingTab } from './responseTabs'
import { region } from './region'
import { icon } from '../dom'
import { empty } from './ui'
import { openEnvMenu } from './tabsBar'

export function elapsed(startedAt: number): HTMLElement {
  const label = h('span', { class: 'hx-mono' }, '0.0 s')
  const timer = window.setInterval(() => {
    if (!label.isConnected) return window.clearInterval(timer)
    label.textContent = `${((Date.now() - startedAt) / 1000).toFixed(1)} s`
  }, 100)
  return label
}

function sendingView(startedAt: number, previous: HttpResponse | null): HTMLElement[] {
  return [
    h('div', { class: 'hx-res-meta' }, h('span', { style: 'color:var(--hx-blue)' }, 'Sending…'), elapsed(startedAt), h('span', { class: 'hx-grow' }), h('button', { class: 'btn ghost', type: 'button', onClick: () => void cancelActive() }, 'Cancel ', h('span', { class: 'hx-kb' }, 'Esc'))),
    previous ? h('div', { class: 'hx-previous', 'aria-hidden': 'true', inert: true }, ...doneView(previous)) : h('div', { class: 'hx-loading', 'aria-busy': 'true' }, h('div', { class: 'hx-skel', style: 'width:40%' }), h('div', { class: 'hx-skel', style: 'width:72%' }), h('div', { class: 'hx-skel', style: 'width:58%' }))
  ]
}

function failureHint(code: SendFailureCode): string {
  const tab = currentTab()
  const workspace = httpUi.state.workspace
  if (!tab || !workspace) return 'Open the console for the full exchange.'
  const draft = tab.draft
  const used = [draft.url, ...draft.params.map((item) => item.value), ...draft.headers.map((item) => `${item.key}${item.value}`), JSON.stringify(draft.body)]
  const resolved = resolveRequest(draft, workspace, tab.collectionId, workspace.activeEnvironmentId).request
  const left = [resolved.url, ...resolved.headers.map((item) => `${item.key}${item.value}`), JSON.stringify(resolved.body)]
  return errorHint({
    code,
    resolvedUrl: resolved.url,
    unresolved: unresolvedNames(left),
    usesVariables: usesVariables(used),
    environmentName: workspace.environments.find((entry) => entry.id === workspace.activeEnvironmentId)?.name ?? null,
    timeoutMs: effectiveSetting(draft, 'timeoutMs')
  })
}

function errorView(code: SendFailureCode, message: string, ms: number): HTMLElement[] {
  const env = h('button', { class: 'btn', type: 'button', 'aria-haspopup': 'menu', onClick: () => openEnvMenu(env) }, 'Switch environment')
  return [
    h('div', { class: 'hx-res-meta' }, h('span', { class: 'hx-status bad' }, 'Could not send'), h('span', {}, `after ${formatMs(ms)}`)),
    h('div', { class: 'hx-err' }, h('h4', {}, message.split('\n')[0]), h('p', {}, failureHint(code)), h('div', { style: 'display:flex;gap:8px;margin-top:10px;flex-wrap:wrap' }, h('button', { class: 'btn', type: 'button', onClick: () => void sendActive() }, 'Try again'), env, h('button', { class: 'btn', type: 'button', onClick: () => httpUi.set({ consoleOpen: true }, 'chrome') }, 'Open console')))
  ]
}

function doneView(response: HttpResponse): HTMLElement[] {
  const failed = response.tests.filter((test) => !test.passed).length
  const tab = (id: ResTab, label: string, extra?: Node | null): HTMLElement => h('button', { class: `rp-tab${resTab === id ? ' selected' : ''}`, type: 'button', role: 'tab', 'aria-selected': String(resTab === id), 'data-res-tab': id, onClick: () => httpUi.set({ resTab: id }, 'response') }, label, extra)
  const redraw = (): void => httpUi.set({}, 'response')
  const active = currentTab()
  const baseline = active ? httpUi.state.baselines[active.id] ?? null : null
  const pinned = baseline !== null && baseline === response
  const comparable = baseline !== null && !pinned
  const resTab = httpUi.state.resTab === 'diff' && !comparable ? 'body' : httpUi.state.resTab
  const pin = (): void => { if (active) httpUi.set((state) => ({ baselines: { ...state.baselines, [active.id]: response } }), 'response') }
  const unpin = (): void => { if (active) httpUi.set((state) => ({ baselines: Object.fromEntries(Object.entries(state.baselines).filter(([id]) => id !== active.id)), resTab: state.resTab === 'diff' ? 'body' : state.resTab }), 'response') }
  const content = { body: () => bodyTab(response), cookies: () => cookiesTab(response), headers: () => headersTab(response), tests: () => testsTab(response, redraw), timing: () => timingTab(response), diff: () => (baseline ? diffTab(baseline, response, redraw) : bodyTab(response)) }[resTab]()
  return [
    h('div', { class: 'hx-res-meta' }, h('span', { class: `hx-status ${statusTone(response.status)}`, 'data-status': String(response.status) }, `${response.status} ${response.statusText}`), h('span', {}, formatMs(response.timing.totalMs)), h('span', {}, formatBytes(response.bodyBytes)), h('span', { class: 'hx-grow' }), baseline ? h('button', { class: 'btn ghost small', type: 'button', id: 'hx-unpin-baseline', title: 'Stop comparing with the pinned response', onClick: unpin }, 'Unpin baseline') : null, pinned ? null : h('button', { class: 'btn ghost small', type: 'button', id: 'hx-pin-baseline', title: 'Compare later responses of this request with this one', onClick: pin }, 'Pin as baseline'), h('button', { class: 'btn ghost small', type: 'button', onClick: () => void saveAsExample() }, icon(HX.save), 'Save as example')),
    h('div', { class: 'rp-tabs hx-response-tabs', role: 'tablist' }, tab('body', 'Body'), tab('cookies', 'Cookies', response.cookies.length > 0 ? h('span', { class: 'hx-n' }, String(response.cookies.length)) : null), tab('headers', 'Headers', h('span', { class: 'hx-n' }, String(response.headers.length))), tab('tests', 'Test results', response.tests.length > 0 ? h('span', { class: `hx-n ${failed ? 'bad' : 'ok'}` }, `${response.tests.length - failed}/${response.tests.length}`) : null), tab('timing', 'Timing'), comparable ? tab('diff', 'Diff', responseDiffers(baseline, response) ? h('span', { class: 'hx-n bad', 'data-diff-badge': 'changed' }, 'changed') : h('span', { class: 'hx-n ok' }, 'same')) : null),
    content
  ]
}

export function responsePane(): HTMLElement {
  return region('div', 'hx-resarea', ['response'], (el) => {
    const tab = currentTab()
    if (!tab || tab.draft.kind === 'websocket') {
      el.hidden = true
      return el.replaceChildren()
    }
    el.hidden = false
    const state = currentResponse()
    el.setAttribute('aria-label', 'Response')
    if (state.kind === 'sending') el.replaceChildren(...sendingView(state.startedAt, state.previous?.kind === 'done' ? state.previous.response : null))
    else if (state.kind === 'error') el.replaceChildren(...errorView(state.code, state.message, state.ms))
    else if (state.kind === 'done') el.replaceChildren(...doneView(state.response))
    else el.replaceChildren(empty('Send the request to see a response', 'Ctrl+Enter sends. Paste a curl into the URL bar to import it.', h('button', { class: 'btn', type: 'button', onClick: () => void sendActive() }, 'Send'), h('button', { class: 'btn', type: 'button', onClick: toggleConsole }, 'Open console')))
  })
}
