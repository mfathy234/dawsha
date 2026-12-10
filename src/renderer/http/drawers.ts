import type { CodeLanguage, MockServer } from '../../shared/http/types'
import { toast } from '../components/toast'
import { h, icon } from '../dom'
import { formatMs, methodClass } from './format'
import { http } from './httpClient'
import { toggleCode, toggleConsole } from './httpActions'
import { HX } from './httpIcons'
import { currentTab, httpUi } from './httpState'
import { openMenu, openPopover } from './menus'
import { region } from './region'
import { hxCheck, hxIconButton } from './ui'

const LANGS: { id: CodeLanguage; label: string }[] = [{ id: 'curl', label: 'cURL' }, { id: 'fetch', label: 'JavaScript fetch' }, { id: 'csharp', label: 'C# HttpClient' }, { id: 'python', label: 'Python requests' }, { id: 'http', label: 'Raw HTTP' }]

export function codeDrawer(): HTMLElement {
  const el = h('aside', { class: 'hx-drawer', 'aria-label': 'Code snippet', hidden: true })
  const pre = h('pre', { class: 'hx-code', style: 'flex:1;margin:0 14px 10px;background:var(--well);border-radius:8px;white-space:pre-wrap;word-break:break-all;overflow:auto' })
  let timer = 0
  let last = ''
  const fill = (): void => {
    const tab = currentTab()
    const { workspace, projectDir, codeLanguage, includeSecrets, drawer } = httpUi.state
    el.hidden = drawer !== 'code'
    if (el.hidden || !tab) return
    const key = JSON.stringify([tab.draft, codeLanguage, includeSecrets, workspace?.activeEnvironmentId])
    if (key === last) return
    last = key
    window.clearTimeout(timer)
    timer = window.setTimeout(() => void http().snippet(projectDir, tab.draft, workspace?.activeEnvironmentId ?? null, codeLanguage, includeSecrets).then((text) => { pre.textContent = text }), 120)
  }
  const lang = h('button', { class: 'hx-btn', type: 'button', style: 'flex:1;justify-content:space-between', 'aria-haspopup': 'menu', onClick: () => openMenu(lang, LANGS.map((entry) => ({ label: entry.label, tick: httpUi.state.codeLanguage === entry.id, onSelect: () => httpUi.set({ codeLanguage: entry.id }, 'chrome') })), 210) })
  const secrets = h('label', { class: 'hx-always', style: 'padding:0 14px 12px;font-size:var(--fs-2)' })
  const draw = (): void => {
    const { codeLanguage, includeSecrets } = httpUi.state
    lang.replaceChildren(LANGS.find((entry) => entry.id === codeLanguage)?.label ?? 'cURL', icon(HX.chev))
    secrets.replaceChildren(hxCheck(includeSecrets, 'Include secrets when copying', (value) => httpUi.set({ includeSecrets: value }, 'chrome')), 'Include secrets when copying')
    fill()
  }
  el.append(
    h('div', { class: 'hx-drawer-head' }, h('b', {}, 'Code snippet'), hxIconButton('Close code snippet', HX.x, toggleCode)),
    h('div', { style: 'padding:0 14px 8px;display:flex;gap:6px' }, lang, h('button', { class: 'hx-btn', type: 'button', onClick: () => void navigator.clipboard.writeText(pre.textContent ?? '').then(() => toast(httpUi.state.includeSecrets ? 'Copied, with secrets.' : "Copied. Secrets are shown as dots; tick 'Include secrets' to copy the real ones.", 'info')) }, icon(HX.copy), 'Copy')),
    pre,
    secrets
  )
  httpUi.subscribe((scopes) => {
    if (scopes.has('chrome') || scopes.has('tabs')) draw()
  })
  return el
}

export function consolePanel(): HTMLElement {
  return region('div', 'hx-console-host', ['chrome'], (el) => {
    const { consoleOpen, consoleLines } = httpUi.state
    el.hidden = !consoleOpen
    if (!consoleOpen) return el.replaceChildren()
    const lines = consoleLines.map((line) => {
      const time = new Date(line.at).toLocaleTimeString([], { hour12: false })
      const tone = line.status === undefined || line.status === null ? 'var(--danger)' : line.status < 400 ? 'var(--hx-green)' : 'var(--danger)'
      return h('div', {}, h('span', { class: 'hx-muted' }, time), h('span', { class: line.method ? methodClass(line.method) : 'hx-muted', style: 'width:44px;flex:none' }, line.method ?? (line.kind === 'request' ? '' : line.kind)), h('span', { style: `flex:1;overflow:hidden;text-overflow:ellipsis;${line.kind === 'error' ? 'color:var(--danger)' : ''}` }, line.text), line.status !== undefined ? h('span', { style: `color:${tone}` }, line.status === null ? 'err' : String(line.status)) : null, line.ms ? h('span', { class: 'hx-muted' }, formatMs(line.ms)) : null)
    })
    el.replaceChildren(h('div', { class: 'hx-console', role: 'region', 'aria-label': 'Console' }, h('div', { class: 'hx-drawer-head' }, h('b', {}, 'Console'), h('span', { class: 'hx-muted' }, 'every request, with script logs'), h('span', { class: 'hx-grow' }), h('button', { class: 'hx-ghost small', type: 'button', onClick: () => httpUi.set({ consoleLines: [] }, 'chrome') }, 'Clear'), hxIconButton('Close console', HX.x, toggleConsole)), h('div', { class: 'hx-lines' }, ...lines, lines.length === 0 ? h('div', { class: 'hx-muted' }, 'Nothing yet. Send a request.') : null)))
  })
}

const SHORTCUTS: [string, string][] = [['Send', 'Ctrl ⏎'], ['Save', 'Ctrl S'], ['New request tab', 'Ctrl T'], ['Close tab', 'Ctrl W'], ['Switch environment', 'Ctrl E'], ['Find request', 'Ctrl P'], ['Cancel a request', 'Esc'], ['Console', 'Ctrl Alt C'], ['Code snippet', 'Ctrl Alt K']]

function mockLabel(mocks: readonly MockServer[]): Node | string {
  const running = mocks.filter((mock) => mock.running)
  if (running.length === 0) return 'off'
  return h('span', { style: 'color:var(--hx-green)' }, `localhost:${running[0].port}${running.length > 1 ? ` +${running.length - 1}` : ''}`)
}

export function statusBar(): HTMLElement {
  return region('div', 'hx-statusbar', ['chrome'], (el) => {
    const { consoleOpen, workspace, projectDir, mocks } = httpUi.state
    const running = workspace?.environments.length ?? 0
    const shortcuts = h('button', { class: 'hx-sb-shortcuts', type: 'button', 'aria-haspopup': 'dialog', onClick: () => openPopover(shortcuts, h('div', {}, ...SHORTCUTS.map(([name, keys]) => h('div', { style: 'display:flex;padding:4px 8px' }, h('span', { style: 'flex:1' }, name), h('span', { class: 'hx-kb' }, keys)))), 290) }, 'Shortcuts')
    el.replaceChildren(
      h('button', { class: consoleOpen ? 'on' : '', type: 'button', 'aria-pressed': String(consoleOpen), onClick: toggleConsole }, icon(HX.term), 'Console'),
      h('button', { type: 'button', onClick: () => httpUi.set({ page: 'runner' }, 'page', 'side') }, icon(HX.run), 'Runner'),
      h('button', { type: 'button', id: 'hx-mock-status', onClick: () => httpUi.set({ page: 'mocks' }, 'page', 'side') }, icon(HX.mock), 'Mock: ', mockLabel(mocks)),
      h('span', { class: 'hx-grow' }),
      h('span', { class: 'hx-sb-workspace', title: `${projectDir === null ? 'Personal' : 'Project'} workspace · ${running} environments` }, `${projectDir === null ? 'Personal' : 'Project'} workspace`, h('span', { class: 'hx-sb-count' }, ` · ${running} environments`)),
      shortcuts
    )
  })
}
