import type { HttpResponse } from '../../shared/http/types'
import { h } from '../dom'
import { formatBytes, formatMs, statusTone } from './format'
import { cancelActive, saveAsExample, sendActive, toggleConsole } from './httpActions'
import { HX } from './httpIcons'
import { currentResponse, currentTab, httpUi, type ResTab } from './httpState'
import { bodyTab } from './responseBody'
import { cookiesTab, headersTab, testsTab, timingBar, timingTab } from './responseTabs'
import { region } from './region'
import { icon } from '../dom'
import { empty } from './ui'
import { openEnvMenu } from './tabsBar'

function elapsed(startedAt: number): HTMLElement {
  const label = h('span', { class: 'hx-mono' }, '0.0 s')
  const timer = window.setInterval(() => {
    if (!label.isConnected) return window.clearInterval(timer)
    label.textContent = `${((Date.now() - startedAt) / 1000).toFixed(1)} s`
  }, 100)
  return label
}

function sendingView(startedAt: number): HTMLElement[] {
  return [
    h('div', { class: 'hx-res-meta' }, h('span', { style: 'color:var(--hx-blue)' }, 'Sending…'), elapsed(startedAt), h('span', { class: 'hx-grow' }), h('button', { class: 'hx-ghost', type: 'button', onClick: () => void cancelActive() }, 'Cancel ', h('span', { class: 'hx-kb' }, 'Esc'))),
    h('div', { class: 'hx-loading', 'aria-busy': 'true' }, h('div', { class: 'hx-skel', style: 'width:40%' }), h('div', { class: 'hx-skel', style: 'width:72%' }), h('div', { class: 'hx-skel', style: 'width:58%' }))
  ]
}

function errorView(message: string, ms: number): HTMLElement[] {
  const env = h('button', { class: 'hx-btn', type: 'button', 'aria-haspopup': 'menu', onClick: () => openEnvMenu(env) }, 'Switch environment')
  return [
    h('div', { class: 'hx-res-meta' }, h('span', { class: 'hx-status bad' }, 'Could not send'), h('span', {}, `after ${formatMs(ms)}`)),
    h('div', { class: 'hx-err' }, h('h4', {}, message.split('\n')[0]), h('p', {}, `The environment is ${httpUi.state.workspace?.environments.find((entry) => entry.id === httpUi.state.workspace?.activeEnvironmentId)?.name ?? 'not set'}. Open the console for the full exchange.`), h('div', { style: 'display:flex;gap:8px;margin-top:10px;flex-wrap:wrap' }, h('button', { class: 'hx-btn', type: 'button', onClick: () => void sendActive() }, 'Try again'), env, h('button', { class: 'hx-btn', type: 'button', onClick: () => httpUi.set({ consoleOpen: true }, 'chrome') }, 'Open console')))
  ]
}

function doneView(response: HttpResponse): HTMLElement[] {
  const failed = response.tests.filter((test) => !test.passed).length
  const tab = (id: ResTab, label: string, extra?: Node | null): HTMLElement => h('button', { class: `hx-tab${httpUi.state.resTab === id ? ' on' : ''}`, type: 'button', role: 'tab', 'aria-selected': String(httpUi.state.resTab === id), 'data-res-tab': id, onClick: () => httpUi.set({ resTab: id }, 'response') }, label, extra)
  const redraw = (): void => httpUi.set({}, 'response')
  const content = { body: () => bodyTab(response), cookies: () => cookiesTab(response), headers: () => headersTab(response), tests: () => testsTab(response, redraw), timing: () => timingTab(response) }[httpUi.state.resTab]()
  return [
    h('div', { class: 'hx-res-meta' }, h('span', { class: `hx-status ${statusTone(response.status)}`, 'data-status': String(response.status) }, `${response.status} ${response.statusText}`), h('span', {}, formatMs(response.timing.totalMs)), timingBar(response), h('span', {}, formatBytes(response.bodyBytes)), h('span', { class: 'hx-grow' }), h('button', { class: 'hx-ghost', type: 'button', onClick: () => void saveAsExample() }, icon(HX.save), 'Save as example')),
    h('div', { class: 'hx-tabs', style: 'padding:6px 8px', role: 'tablist' }, tab('body', 'Body'), tab('cookies', 'Cookies', response.cookies.length > 0 ? h('span', { class: 'hx-n' }, String(response.cookies.length)) : null), tab('headers', 'Headers', h('span', { class: 'hx-n' }, String(response.headers.length))), tab('tests', 'Test results', response.tests.length > 0 ? h('span', { class: `hx-n ${failed ? 'bad' : 'ok'}` }, `${response.tests.length - failed}/${response.tests.length}`) : null), tab('timing', 'Timing')),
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
    if (state.kind === 'sending') el.replaceChildren(...sendingView(state.startedAt))
    else if (state.kind === 'error') el.replaceChildren(...errorView(state.message, state.ms))
    else if (state.kind === 'done') el.replaceChildren(...doneView(state.response))
    else el.replaceChildren(empty('Send the request to see a response', 'Ctrl+Enter sends. Paste a curl into the URL bar to import it.', h('button', { class: 'hx-btn', type: 'button', onClick: () => void sendActive() }, 'Send'), h('button', { class: 'hx-btn', type: 'button', onClick: toggleConsole }, 'Open console')))
  })
}
