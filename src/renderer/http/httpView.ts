import { isOverlayOpen } from '../overlayOpen'
import { h } from '../dom'
import type { AppState } from '../state'
import { codeDrawer, consolePanel, statusBar } from './drawers'
import { envPage } from './envPage'
import { cancelActive, cycle, closeById, saveActive, sendActive, toggleCode, toggleConsole } from './httpActions'
import { http } from './httpClient'
import { currentResponse, currentTab, httpUi } from './httpState'
import { defaultProjectDir, loadWorkspace, openBlankTab, reloadWorkspace } from './httpWorkspace'
import { mocksPage } from './mocksPage'
import { openEnvMenu } from './tabsBar'
import { railNav } from './railNav'
import { region, setHttpVisible } from './region'
import { crumbs, requestArea, urlLine } from './requestPane'
import { responsePane } from './responsePane'
import { runnerPage } from './runnerPage'
import { sidebar } from './sidebar'
import { tabsBar } from './tabsBar'
import { empty } from './ui'
import './http.css'

let started = false

function start(): void {
  if (started) return
  started = true
  const api = http()
  api.onHistory(() => void api.history(httpUi.state.projectDir, { limit: 200 }).then((history) => httpUi.set({ history }, 'side')))
  api.onWorkspaceChanged((dir) => {
    if (dir === httpUi.state.projectDir) void reloadWorkspace()
  })
  api.onApproval((approvals) => httpUi.set({ approvals }, 'chrome', 'side'))
  void api.approvals().then((approvals) => httpUi.set({ approvals }, 'chrome', 'side'))
  void loadWorkspace(defaultProjectDir())
}

function workspacePage(): HTMLElement {
  const split = h('div', { class: 'hx-split stack' }, requestArea(), responsePane())
  httpUi.subscribe(() => {
    const tab = currentTab()
    split.className = `hx-split ${httpUi.state.layout}${tab?.draft.kind === 'websocket' ? ' ws' : ''}`
    split.style.gridTemplateRows = tab?.draft.kind === 'websocket' ? '1fr' : ''
  })
  const pane = h('div', { class: 'hx-reqpane' }, crumbs(), urlLine(), split, consolePanel(), statusBar())
  return h('div', { class: 'hx-ws-page', style: 'display:flex;flex:1;min-width:0;min-height:0' }, sidebar(), h('div', { class: 'hx-work' }, tabsBar(), pane), codeDrawer())
}

function loadingOrError(): HTMLElement {
  return region('div', 'hx-status-host', ['page'], (el) => {
    const { loading, loadError } = httpUi.state
    el.hidden = !loadError
    if (loadError) el.replaceChildren(empty('The HTTP workspace did not load', loadError, h('button', { class: 'hx-btn', type: 'button', onClick: () => void loadWorkspace(httpUi.state.projectDir) }, 'Try again')))
    else el.replaceChildren()
    void loading
  })
}

export class HttpViewComponent {
  readonly el = h('section', { class: 'hx', id: 'http-view', hidden: true, 'aria-label': 'HTTP' })
  private readonly pages: Record<'workspace' | 'env' | 'runner' | 'mocks', HTMLElement>

  constructor() {
    this.pages = {
      workspace: workspacePage(),
      env: envPage(),
      runner: h('div', { class: 'hx-runner-page', style: 'display:flex;flex:1;min-width:0;min-height:0' }, runnerPage()),
      mocks: h('div', { class: 'hx-mocks-page', style: 'display:flex;flex:1;min-width:0;min-height:0' }, mocksPage())
    }
    this.el.append(railNav(), ...Object.values(this.pages), loadingOrError())
    httpUi.subscribe(() => this.showPage())
    document.addEventListener('keydown', this.onKey, true)
  }

  private showPage(): void {
    const { page } = httpUi.state
    for (const [id, el] of Object.entries(this.pages)) el.hidden = id !== page
  }

  update(state: AppState): void {
    const visible = state.view === 'http'
    this.el.hidden = !visible
    if (visible) {
      start()
      setHttpVisible(true)
      this.showPage()
    } else setHttpVisible(false)
  }

  private readonly onKey = (event: KeyboardEvent): void => {
    if (this.el.hidden || event.isComposing) return
    if (isOverlayOpen() && !document.querySelector('.hx-menu')) return
    const ctrl = event.ctrlKey || event.metaKey
    const key = event.key.toLowerCase()
    const stop = (): void => { event.preventDefault(); event.stopPropagation() }
    if (ctrl && !event.altKey && key === 't') { stop(); openBlankTab() }
    else if (ctrl && !event.altKey && key === 'w') { stop(); const tab = currentTab(); if (tab) void closeById(tab.id) }
    else if (ctrl && !event.altKey && key === 's') { stop(); void saveActive() }
    else if (ctrl && !event.altKey && key === 'e') { stop(); const button = document.getElementById('hx-env'); if (button) openEnvMenu(button) }
    else if (ctrl && !event.altKey && key === 'enter') { stop(); void sendActive() }
    else if (ctrl && !event.altKey && key === 'p') { stop(); document.getElementById('hx-find')?.focus() }
    else if (ctrl && event.altKey && key === 'c') { stop(); toggleConsole() }
    else if (ctrl && event.altKey && key === 'k') { stop(); toggleCode() }
    else if (ctrl && event.key === 'Tab') { stop(); cycle(event.shiftKey ? -1 : 1) }
    else if (event.key === 'Escape' && currentResponse().kind === 'sending' && !document.querySelector('.hx-menu')) { stop(); void cancelActive() }
  }
}

