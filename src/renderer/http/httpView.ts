import { isOverlayOpen } from '../overlayOpen'
import { h } from '../dom'
import type { AppState } from '../state'
import { codeDrawer, consolePanel, statusBar } from './drawers'
import { envPage } from './envPage'
import { historyPage } from './historyPage'
import { cancelActive, cycle, closeById, saveActive, sendActive, toggleCode, toggleConsole } from './httpActions'
import { currentResponse, currentTab, httpUi, type HttpPage } from './httpState'
import { loadWorkspace, openBlankTab } from './httpWorkspace'
import { encryptPage } from './encryptPage'
import { jsonPage } from './jsonPage'
import { jwtPage } from './jwtPage'
import { mocksPage } from './mocksPage'
import { openEnvMenu } from './tabsBar'
import { sectionSlot, sectionTabs } from './sectionTabs'
import { region, setHttpVisible } from './region'
import { crumbs, requestArea, urlLine } from './requestPane'
import { responsePane } from './responsePane'
import { runnerPage } from './runnerPage'
import { sidebar } from './sidebar'
import { tabsBar } from './tabsBar'
import { empty } from './ui'
import { ensureStarted } from './httpStart'
import { enterHttp } from './httpReturn'
import { applyRatio, splitGutter } from './splitGutter'
import { focusUrl } from './httpWorkspace'
import './http.css'

function workspacePage(): HTMLElement {
  const split = h('div', { class: 'hx-split stack' })
  split.append(requestArea(), splitGutter(split), responsePane())
  httpUi.subscribe(() => {
    const tab = currentTab()
    split.className = `hx-split ${httpUi.state.layout}${tab?.draft.kind === 'websocket' ? ' ws' : ''}`
    split.style.gridTemplateRows = tab?.draft.kind === 'websocket' ? '1fr' : ''
    applyRatio(split, httpUi.state.split)
  })
  const pane = h('div', { class: 'hx-reqpane' }, crumbs(), urlLine(), split, consolePanel(), statusBar())
  return h('div', { class: 'hx-ws-page', style: 'display:flex;flex:1;min-width:0;min-height:0' }, sidebar(), h('div', { class: 'hx-work' }, tabsBar(), pane), codeDrawer())
}

function loadingOrError(): HTMLElement {
  return region('div', 'hx-status-host', ['page'], (el) => {
    const { loading, loadError } = httpUi.state
    el.hidden = !loadError
    if (loadError) el.replaceChildren(empty('The HTTP workspace did not load', loadError, h('button', { class: 'btn', type: 'button', onClick: () => void loadWorkspace(httpUi.state.projectDir) }, 'Try again')))
    else el.replaceChildren()
    void loading
  })
}

export class HttpViewComponent {
  readonly el = h('section', { class: 'hx', id: 'http-view', hidden: true, 'aria-label': 'HTTP' })
  private readonly pages: Record<HttpPage, HTMLElement>
  private readonly sections = sectionTabs()

  constructor() {
    this.pages = {
      workspace: workspacePage(),
      env: envPage(),
      runner: h('div', { class: 'hx-runner-page hx-sectioned' }, sectionSlot(), runnerPage()),
      mocks: h('div', { class: 'hx-mocks-page hx-sectioned' }, sectionSlot(), mocksPage()),
      history: h('div', { class: 'hx-history-page hx-sectioned' }, sectionSlot(), historyPage()),
      jwt: jwtPage(),
      json: jsonPage(),
      encrypt: encryptPage()
    }
    this.el.append(...Object.values(this.pages), loadingOrError())
    httpUi.subscribe(() => this.showPage())
    document.addEventListener('keydown', this.onKey, true)
  }

  private showPage(): void {
    const { page } = httpUi.state
    for (const [id, el] of Object.entries(this.pages)) el.hidden = id !== page
    const slot = this.pages[page].querySelector('.hx-sections-slot')
    if (slot && this.sections.parentElement !== slot) slot.append(this.sections)
  }

  update(state: AppState): void {
    const visible = state.view === 'http'
    const opening = visible && this.el.hidden
    this.el.hidden = !visible
    if (visible) {
      ensureStarted()
      if (opening) enterHttp(state)
      setHttpVisible(true)
      this.showPage()
      if (opening) focusUrl()
    } else setHttpVisible(false)
  }

  private readonly onKey = (event: KeyboardEvent): void => {
    if (this.el.hidden || event.isComposing) return
    if (isOverlayOpen() && !document.querySelector('.hx-menu')) return
    const ctrl = event.ctrlKey || event.metaKey
    const key = event.key.toLowerCase()
    const stop = (): void => { event.preventDefault(); event.stopPropagation() }
    if (ctrl && !event.altKey && key === 't') { stop(); openBlankTab(); focusUrl() }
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

