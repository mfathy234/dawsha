import { h, icon } from '../dom'
import { store, type AppState } from '../state'
import { HX } from '../http/httpIcons'
import { encryptPage } from '../http/encryptPage'
import { jsonPage } from '../http/jsonPage'
import { jwtPage } from '../http/jwtPage'
import { regexPage } from '../http/regexPage'
import { diffPage } from '../http/diffPage'
import { converterPage } from '../http/converterPage'
import '../http/toolPages.css'

const tools = [
  { id: 'jwt', label: 'JWT decoder', svg: HX.key, build: jwtPage },
  { id: 'json', label: 'JSON tools', svg: HX.braces, build: jsonPage },
  { id: 'encrypt', label: 'Encrypt & decrypt', svg: HX.lock, build: encryptPage },
  { id: 'regex', label: 'Regex tester', svg: HX.search, build: regexPage },
  { id: 'diff', label: 'Text diff', svg: HX.swap, build: diffPage },
  { id: 'converter', label: 'Dev converter', svg: HX.term, build: converterPage }
] as const

export class ToolsView {
  private readonly tabs = h('nav', { class: 'hx-tabs tools-nav', 'aria-label': 'Tools' })
  readonly el = h('section', { class: 'hx', id: 'tools-view', hidden: true, 'aria-label': 'Tools' }, this.tabs)
  private readonly pages = new Map<string, HTMLElement>()
  private active = ''

  constructor() {
    for (const tool of tools) {
      this.tabs.append(h('button', {
        class: 'hx-tab', type: 'button', 'data-rail': tool.id,
        onClick: () => store.patch({ toolPage: tool.id })
      }, icon(tool.svg), tool.label))
    }
  }

  update(state: AppState): void {
    this.el.hidden = state.view !== 'tools'
    const current = state.toolPage ?? 'jwt'
    if (this.el.hidden || this.active === current) return
    this.active = current
    tools.forEach((tool, index) => {
      const selected = current === tool.id
      const tab = this.tabs.children[index]
      tab.classList.toggle('on', selected)
      tab.setAttribute('aria-pressed', String(selected))
      if (selected && !this.pages.has(tool.id)) {
        const page = tool.build()
        this.pages.set(tool.id, page)
        this.el.append(page)
      }
      const page = this.pages.get(tool.id)
      if (page) page.hidden = !selected
    })
  }
}
