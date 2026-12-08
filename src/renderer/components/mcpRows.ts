import { AGENT_MARKS, AGENT_NAMES, AGENTS } from '../../shared/agents'
import { transportLine, MASK, type McpPublicEntry, type McpServer } from '../../shared/mcp'
import type { McpStatusReport } from '../../shared/mcpStatus'
import { api } from '../api'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { toast } from './toast'

export const AGENT_FILES = { claude: '~/.claude.json', codex: '~/.codex/config.toml', gemini: '~/.gemini/settings.json' } as const
const SWITCH_REASON = { claude: 'Claude Code has no off switch for this kind of server. Edit or remove it instead.', codex: '', gemini: 'Gemini CLI has no off switch Dawsha can use. Edit or remove it instead.' } as const
const LOCKED_REASON = 'This file cannot be written right now.'
const REVEAL_MS = 10_000

export interface RowActions {
  toggle(server: McpServer): void
  edit(server: McpServer): void
  remove(server: McpServer): void
  openFile(server: McpServer): void
  menu(server: McpServer, anchor: HTMLElement): void
  recheck(): void
}

export interface RowContext {
  servers: readonly McpServer[]
  status: McpStatusReport | null
  statusLoading: boolean
  open: Set<string>
  busy: ReadonlySet<string>
  /** Dawsha cannot write this agent's file right now. */
  locked: boolean
  actions: RowActions
}

export function statusView(server: McpServer, ctx: Pick<RowContext, 'status' | 'statusLoading'>): { cls: string; text: string; reason: string | null } {
  if (!server.enabled) return { cls: 'off', text: 'Off', reason: null }
  if (server.agent !== 'claude') return { cls: 'unk', text: 'Not checked', reason: null }
  const found = ctx.status?.byId[server.id]
  if (found?.health === 'skipped') return { cls: 'unk', text: 'Not checked: folder not trusted', reason: null }
  if (found) return { cls: found.health === 'connected' ? 'ok' : 'down', text: found.health === 'connected' ? 'Connected' : found.health === 'auth' ? 'Needs sign-in' : 'Not connected', reason: found.reason }
  return { cls: 'unk', text: ctx.statusLoading ? 'Checking…' : 'Not checked', reason: null }
}

const statusEl = (view: ReturnType<typeof statusView>): HTMLElement => h('span', { class: `mcp-st ${view.cls}` }, h('i', { 'aria-hidden': 'true' }), view.text)

function onInMarks(server: McpServer, all: readonly McpServer[]): HTMLElement {
  const marks = AGENTS.map((agent) => {
    const same = all.find((item) => item.agent === agent && item.name === server.name)
    const state = !same ? 'none' : same.enabled ? '' : 'off'
    const label = !same ? `Not set up in ${AGENT_NAMES[agent]}` : same.enabled ? `On in ${AGENT_NAMES[agent]}` : `Off in ${AGENT_NAMES[agent]}`
    return h('span', { class: `mcp-wm ${agent} ${state}`.trim(), role: 'img', 'aria-label': label, title: label }, AGENT_MARKS[agent])
  })
  return h('span', { class: 'mcp-where', role: 'group', 'aria-label': 'On in' }, ...marks)
}

function switchEl(server: McpServer, ctx: RowContext): HTMLElement {
  const reason = server.toggle !== 'file' ? SWITCH_REASON[server.agent] || 'Dawsha cannot switch this server. Edit the file instead.' : ctx.locked ? LOCKED_REASON : ''
  return h('button', {
    class: 'toggle mcp-sw', type: 'button', role: 'switch', 'aria-checked': String(server.enabled), 'aria-label': reason ? `${server.name} on or off. ${reason}` : `${server.name} on or off`,
    'aria-disabled': reason || ctx.busy.has(server.id) ? 'true' : undefined, title: reason,
    onClick: (event) => {
      event.stopPropagation()
      if (!reason && !ctx.busy.has(server.id)) ctx.actions.toggle(server)
    }
  })
}

function secretValue(server: McpServer, entry: McpPublicEntry): HTMLElement {
  const value = h('span', { class: 'mcp-mono' }, entry.masked ? MASK : (entry.value ?? ''))
  if (!entry.masked) return value
  const note = h('span', { class: 'mcp-note', 'aria-live': 'polite' })
  const show = h('button', { class: 'mcp-sec-btn', type: 'button', 'aria-label': `Show ${entry.key}` }, 'Show')
  const copy = h('button', { class: 'mcp-sec-btn', type: 'button', 'aria-label': `Copy ${entry.key}` }, 'Copy')
  let timer: ReturnType<typeof setTimeout> | undefined
  const hide = (): void => {
    clearTimeout(timer)
    value.textContent = MASK
    show.textContent = 'Show'
    show.setAttribute('aria-label', `Show ${entry.key}`)
    note.textContent = ''
  }
  const fetchValue = (): Promise<string | null> => api.mcp.reveal({ id: server.id, key: entry.key, group: entry.group }).then((result) => (result.ok ? result.value : null), () => null)
  show.addEventListener('click', async (event) => {
    event.stopPropagation()
    if (show.textContent === 'Hide') return hide()
    const real = await fetchValue()
    if (real === null) return void (show.textContent = 'Not found')
    value.textContent = real
    show.textContent = 'Hide'
    show.setAttribute('aria-label', `Hide ${entry.key}`)
    note.textContent = 'hides in 10 s'
    timer = setTimeout(hide, REVEAL_MS)
  })
  copy.addEventListener('click', async (event) => {
    event.stopPropagation()
    const real = await fetchValue()
    if (real === null) return toast('That value could not be found.')
    await navigator.clipboard.writeText(real).then(() => (copy.textContent = 'Copied'), () => toast('The value could not be copied.'))
    setTimeout(() => (copy.textContent = 'Copy'), 1400)
  })
  return h('span', { class: 'mcp-inline' }, value, show, copy, note)
}

function detailsGrid(server: McpServer, ctx: RowContext): HTMLElement {
  const grid = h('dl', { class: 'mcp-grid' })
  const row = (key: string, value: Node | string): void => void grid.append(h('dt', {}, key), h('dd', {}, value))
  const view = statusView(server, ctx)
  const recheck = server.agent === 'claude' ? h('button', { class: 'btn small ghost', type: 'button', onClick: () => ctx.actions.recheck() }, icon(ICONS.refresh), 'Check again') : null
  const checked = server.agent === 'claude' ? (ctx.status?.checkedAt ? `checked ${ageText(ctx.status.checkedAt)}` : '') : `${AGENT_NAMES[server.agent]} has no health check`
  row('Status', h('span', { class: 'mcp-inline' }, statusEl(view), view.reason ? h('span', { class: 'mcp-note', dir: 'auto' }, view.reason) : null, h('span', { class: 'mcp-note' }, checked), recheck))
  row('File', h('span', { class: 'mcp-inline' }, h('span', { class: 'mcp-mono' }, server.file), h('button', { class: 'mcp-link', type: 'button', onClick: () => ctx.actions.openFile(server) }, 'Open file')))
  row(server.transport.kind === 'url' ? 'URL' : 'Command', h('span', { class: 'mcp-mono' }, transportLine(server.transport)))
  for (const entry of server.entries) row(entry.group === 'env' ? entry.key : `header ${entry.key}`, secretValue(server, entry))
  return grid
}

export const ageText = (at: number, now = Date.now()): string => {
  const minutes = Math.floor((now - at) / 60_000)
  return minutes < 1 ? 'just now' : minutes === 1 ? '1 min ago' : `${minutes} min ago`
}

function detailsBody(server: McpServer, ctx: RowContext): HTMLElement {
  const shared = server.id.startsWith('claude:mcpjson:')
  const notice = shared ? h('div', { class: 'mcp-notice' }, icon(ICONS.info), h('span', { class: 'mcp-grow' }, "This server lives in the project's shared .mcp.json, so a change is a change for everyone who uses the repo.")) : null
  const actions = h('div', { class: 'mcp-actions' },
    h('button', { class: 'btn small', type: 'button', disabled: ctx.locked, onClick: () => ctx.actions.edit(server) }, 'Edit'),
    h('button', { class: 'btn small mcp-txt-danger mcp-push', type: 'button', disabled: ctx.locked, onClick: () => ctx.actions.remove(server) }, `Remove ${server.name}`))
  return h('div', { class: 'mcp-det-body' }, detailsGrid(server, ctx), notice, actions)
}

/** One server row: name, scope and transport, the command line, status, the "On in" marks, the switch and the menu. Click it to open the details. */
export function serverRow(server: McpServer, ctx: RowContext): HTMLElement {
  const el = h('div', { class: `mcp-row${ctx.open.has(server.id) ? ' open' : ''}${server.enabled ? '' : ' off'}`, 'data-server': server.id })
  const transport = server.transport.kind === 'stdio' ? 'stdio' : server.transport.kind === 'url' ? (server.transport.type ?? 'http') : '?'
  const main = h('button', { class: 'mcp-row-main', type: 'button', 'aria-expanded': String(ctx.open.has(server.id)) },
    h('span', { class: 'mcp-row-name' }, h('span', { class: 'mcp-name', dir: 'auto', title: server.name }, server.name), h('span', { class: 'mcp-badge' }, server.scopeLabel), h('span', { class: 'mcp-badge mono' }, transport)),
    h('span', { class: 'mcp-cmd', dir: 'ltr' }, transportLine(server.transport)))
  main.addEventListener('click', () => {
    const open = el.classList.toggle('open')
    main.setAttribute('aria-expanded', String(open))
    if (open) ctx.open.add(server.id)
    else ctx.open.delete(server.id)
  })
  const more = h('button', { class: 'mcp-more', type: 'button', 'aria-haspopup': 'menu', 'aria-label': `More actions for ${server.name}`, disabled: ctx.locked }, icon(ICONS.more))
  more.addEventListener('click', (event) => {
    event.stopPropagation()
    ctx.actions.menu(server, more)
  })
  const side = h('span', { class: 'mcp-row-side' }, statusEl(statusView(server, ctx)), onInMarks(server, ctx.servers), switchEl(server, ctx), more)
  el.append(h('div', { class: 'mcp-row-top' }, main, side), h('div', { class: 'mcp-det' }, h('div', { class: 'mcp-det-in' }, detailsBody(server, ctx))))
  return el
}
