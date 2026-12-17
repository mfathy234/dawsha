import { AGENT_NAMES, MCP_AGENTS } from '../../shared/agents'
import type { McpReport, McpServer, McpWriteResult } from '../../shared/mcp'
import type { McpStatusReport } from '../../shared/mcpStatus'
import type { McpAgent } from '../../shared/agents'
import { api } from '../api'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { agentMark } from './agentMark'
import { openContextMenu } from './contextMenu'
import { confirmDialog } from './dialogs'
import { openMcpForm } from './mcpFormDialog'
import { AGENT_FILES, ageText, serverRow, type RowActions, type RowContext } from './mcpRows'
import { toast } from './toast'
import './mcpPanel.css'

const matches = (server: McpServer, query: string): boolean => query === '' || `${server.name} ${server.scopeLabel}`.toLowerCase().includes(query)

/** Settings > MCP: every agent's servers, read from the agents' own files, with add, edit, remove, the switch and Claude's live status. */
export class McpServersPanel {
  readonly el = h('div', { class: 'mcp-panel', id: 'mcp-panel' })
  private report: McpReport | null = null
  private status: McpStatusReport | null = null
  private state: 'idle' | 'loading' | 'failed' = 'idle'
  private statusLoading = false
  private started = false
  private query = ''
  private readonly open = new Set<string>()
  private readonly busy = new Set<string>()

  private readonly actions: RowActions = {
    toggle: (server) => void this.toggle(server),
    edit: (server) => void this.edit(server),
    remove: (server) => void this.remove(server),
    openFile: (server) => void this.openFile(server),
    menu: (server, anchor) => this.menu(server, anchor),
    recheck: () => void this.checkStatus(true)
  }

  /** Loads the list the first time the section is shown. */
  activate(): void {
    if (this.started) return
    this.started = true
    void this.load(false)
  }

  private async load(force: boolean): Promise<void> {
    this.state = 'loading'
    this.render()
    try {
      this.report = await api.mcp.list()
      this.state = 'idle'
    } catch {
      this.state = 'failed'
    }
    this.render()
    if (this.report) void this.checkStatus(force)
  }

  private async checkStatus(force: boolean): Promise<void> {
    this.statusLoading = true
    this.render()
    this.status = await api.mcp.status({ force }).catch(() => ({ byId: {}, checkedAt: null, error: 'The status could not be read.' }))
    this.statusLoading = false
    this.render()
  }

  private render(): void {
    const loading = this.state === 'loading'
    if (!this.report) {
      this.el.replaceChildren(this.toolbar(true), h('div', { class: 'sr-only', role: 'status', 'aria-live': 'polite' }, this.state === 'failed' ? 'The MCP servers could not be read.' : 'Reading the MCP files of your agents'), ...(this.state === 'failed' ? [this.failed()] : MCP_AGENTS.map((agent) => this.skeleton(agent))))
      return
    }
    const report = this.report
    const visible = report.servers.filter((server) => matches(server, this.query.trim().toLowerCase()))
    const head = h('div', { class: 'mcp-colhead', 'aria-hidden': 'true' }, h('span', {}, `${report.servers.length} server${report.servers.length === 1 ? '' : 's'}`), h('span', {}, 'On in'))
    this.el.replaceChildren(this.toolbar(loading), head, ...MCP_AGENTS.map((agent) => this.agentSection(agent, report, visible.filter((server) => server.agent === agent))))
  }

  private failed(): HTMLElement {
    return h('div', { class: 'mcp-notice err', role: 'alert' }, icon(ICONS.circleAlert), h('span', { class: 'mcp-grow' }, 'The MCP servers could not be read.'), h('button', { class: 'btn small', type: 'button', onClick: () => void this.load(true) }, 'Try again'))
  }

  private skeleton(agent: McpAgent): HTMLElement {
    const head = h('div', { class: 'mcp-agent-head' }, agentMark(agent), h('h3', {}, AGENT_NAMES[agent]), h('span', { class: 'mcp-path', dir: 'ltr' }, AGENT_FILES[agent]))
    return h('section', { class: 'mcp-agent' }, head, h('div', { class: 'mcp-skel' }), agent === 'claude' ? h('div', { class: 'mcp-skel' }) : null)
  }

  private toolbar(loading: boolean): HTMLElement {
    const filter = h('input', { class: 'text-input', type: 'search', 'aria-label': 'Filter servers', placeholder: 'Filter servers', spellcheck: 'false', value: this.query, disabled: loading })
    filter.addEventListener('input', () => {
      this.query = filter.value
      this.render()
      this.el.querySelector<HTMLInputElement>('input[type="search"]')?.focus()
    })
    const checked = this.status?.checkedAt && !loading ? `Checked ${ageText(this.status.checkedAt)}` : ''
    const refresh = h('button', { class: 'btn small', type: 'button', id: 'mcp-refresh', disabled: loading, onClick: () => void this.load(true) }, icon(ICONS.refresh), loading ? 'Reading…' : 'Refresh')
    const add = h('button', { class: 'btn small primary', type: 'button', id: 'mcp-add', disabled: loading, onClick: () => void this.add('claude') }, icon(ICONS.plus), 'Add server')
    return h('div', { class: 'mcp-tools' }, h('div', { class: 'mcp-filter' }, icon(ICONS.search), filter), h('span', { class: 'mcp-grow' }), h('span', { class: 'mcp-note' }, checked), refresh, add)
  }

  private agentSection(agent: McpAgent, report: McpReport, servers: McpServer[]): HTMLElement {
    const locked = !report.writable[agent]
    const all = report.servers.filter((server) => server.agent === agent)
    const count = all.length > 0 ? `${all.length} server${all.length === 1 ? '' : 's'}` : ''
    const add = h('button', { class: 'btn small ghost', type: 'button', disabled: locked, 'aria-label': `Add a server to ${AGENT_NAMES[agent]}`, onClick: () => void this.add(agent) }, icon(ICONS.plus), 'Add')
    const head = h('div', { class: 'mcp-agent-head' }, agentMark(agent), h('h3', {}, AGENT_NAMES[agent]), h('span', { class: 'mcp-path', dir: 'ltr' }, AGENT_FILES[agent]), h('span', { class: 'mcp-grow' }), h('span', { class: 'mcp-count' }, count), add)
    const ctx: RowContext = { servers: report.servers, status: this.status, statusLoading: this.statusLoading, open: this.open, busy: this.busy, locked, actions: this.actions }
    const body = all.length === 0 ? [this.empty(agent, locked)] : servers.map((server) => serverRow(server, ctx))
    return h('section', { class: 'mcp-agent', 'aria-label': AGENT_NAMES[agent] }, head, locked ? this.lockedNotice(agent, all[0]) : null, ...body)
  }

  private lockedNotice(agent: McpAgent, first: McpServer | undefined): HTMLElement {
    const open = first ? h('button', { class: 'btn small', type: 'button', onClick: () => void this.openFile(first) }, 'Open file') : null
    const text = `Dawsha cannot write ${AGENT_FILES[agent]}. It is read-only, or another program has it open. Switches and edits are paused for ${AGENT_NAMES[agent]}.`
    return h('div', { class: 'mcp-notice err', role: 'alert', style: 'margin-bottom:6px' }, icon(ICONS.circleAlert), h('span', { class: 'mcp-grow' }, text), open, h('button', { class: 'btn small', type: 'button', onClick: () => void this.load(false) }, 'Try again'))
  }

  private empty(agent: McpAgent, locked: boolean): HTMLElement {
    const add = h('button', { class: 'btn small primary', type: 'button', disabled: locked, onClick: () => void this.add(agent) }, icon(ICONS.plus), 'Add server')
    return h('div', { class: 'mcp-empty' }, h('span', {}, h('b', {}, `No MCP servers for ${AGENT_NAMES[agent]}`), ' in ', h('span', { class: 'mcp-mono' }, AGENT_FILES[agent])), h('span', {}, 'Add one here.'), h('span', { class: 'mcp-empty-actions' }, add))
  }

  private apply(result: McpWriteResult | null, failure: string): boolean {
    if (result?.ok) {
      this.report = result.report
      this.render()
      void this.checkStatus(true)
      return true
    }
    toast(result && !result.ok ? result.error : failure)
    return false
  }

  private async add(agent: McpAgent): Promise<void> {
    if (!this.report) return
    const report = await openMcpForm({ mode: 'add', report: this.report, agent })
    if (report) this.apply({ ok: true, report }, '')
  }

  private async edit(server: McpServer): Promise<void> {
    if (!this.report) return
    const report = await openMcpForm({ mode: 'edit', report: this.report, server, onRemove: (item) => void this.remove(item) })
    if (report) this.apply({ ok: true, report }, '')
  }

  private async remove(server: McpServer): Promise<void> {
    const where = `${AGENT_NAMES[server.agent]} (${server.scopeLabel}, ${AGENT_FILES[server.agent]})`
    const sure = await confirmDialog({ title: `Remove ${server.name}?`, body: `This takes ${server.name} out of ${where}. Sessions that are already running keep it until they restart. Dawsha saves a copy of the file first.`, confirmLabel: `Remove ${server.name}` })
    if (!sure) return
    this.open.delete(server.id)
    this.apply(await api.mcp.remove({ id: server.id }).catch(() => null), 'The server could not be removed.')
  }

  private menu(server: McpServer, anchor: HTMLElement): void {
    const rect = anchor.getBoundingClientRect()
    openContextMenu({
      x: rect.left, y: rect.bottom, anchor: rect, label: `Actions for ${server.name}`, returnFocus: anchor,
      entries: [{ label: 'Edit', run: () => void this.edit(server) }, { label: 'Open file', run: () => void this.openFile(server) }, 'separator', { label: `Remove ${server.name}`, run: () => void this.remove(server) }]
    })
  }

  private async toggle(server: McpServer): Promise<void> {
    this.busy.add(server.id)
    this.render()
    const result = await api.mcp.toggle({ id: server.id, enabled: !server.enabled }).catch(() => null)
    this.busy.delete(server.id)
    if (result?.ok) this.report = result.report
    else toast(result && !result.ok ? result.error : 'The server could not be switched.')
    this.render()
  }

  private async openFile(server: McpServer): Promise<void> {
    const result = await api.mcp.openFile({ id: server.id }).catch(() => null)
    if (!result?.ok) toast(result && !result.ok ? result.error : 'The file could not be opened.')
  }
}
