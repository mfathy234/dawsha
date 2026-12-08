import { AGENT_NAMES, AGENTS } from '../../shared/agents'
import { MASK, type McpReport, type McpServer } from '../../shared/mcp'
import type { McpDraft, McpDraftErrors, McpDraftPair, McpDraftScope, McpDraftTransport } from '../../shared/mcpDraft'
import { isSecretConfig } from '../../shared/configSecrets'
import type { AgentKind } from '../../shared/types'
import { api } from '../api'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { agentMark } from './agentMark'
import { AGENT_FILES } from './mcpRows'

export interface FormOptions {
  mode: 'add' | 'edit'
  report: McpReport
  /** The agent ticked first in Add. */
  agent?: AgentKind
  /** The server being edited. */
  server?: McpServer
  /** Edit has a Remove button; it closes the form and asks this. */
  onRemove?: (server: McpServer) => void
}

interface Row extends McpDraftPair {
  keep: boolean
}

interface State {
  name: string
  agents: Set<AgentKind>
  scope: McpDraftScope
  projectId: string | null
  transport: McpDraftTransport
  command: string
  args: string
  url: string
  env: Row[]
  headers: Row[]
}

const scopeOf = (server: McpServer): McpDraftScope => (server.id.startsWith('claude:local:') ? 'project' : server.id.startsWith('claude:mcpjson:') ? 'shared' : 'user')

function rowsOf(server: McpServer, group: 'env' | 'headers'): Row[] {
  return server.entries.filter((entry) => entry.group === group).map((entry) => ({ key: entry.key, value: entry.masked ? MASK : (entry.value ?? ''), keep: entry.masked }))
}

function initialState(options: FormOptions): State {
  const { server, report } = options
  const first = report.projects[0]?.id ?? null
  if (!server) return { name: '', agents: new Set([options.agent ?? 'claude']), scope: 'user', projectId: first, transport: 'stdio', command: '', args: '', url: '', env: [], headers: [] }
  const t = server.transport
  const sse = t.kind === 'url' && (t.type === 'sse' || (server.agent === 'gemini' && t.type === null))
  const project = report.projects.find((item) => server.scopeLabel.startsWith(item.name))
  return {
    name: server.name, agents: new Set([server.agent]), scope: scopeOf(server), projectId: project?.id ?? first, transport: t.kind === 'stdio' ? 'stdio' : sse ? 'sse' : 'http',
    command: t.kind === 'stdio' ? t.command : '', args: t.kind === 'stdio' ? t.args.join('\n') : '', url: t.kind === 'url' ? t.url : '', env: rowsOf(server, 'env'), headers: rowsOf(server, 'headers')
  }
}

const toDraft = (state: State): McpDraft => ({
  name: state.name.trim(), agents: [...state.agents], scope: state.scope, projectId: state.scope === 'user' ? null : state.projectId, transport: state.transport,
  command: state.command, args: state.args.split('\n').filter((line) => line.trim() !== ''), url: state.url.trim(),
  env: state.env.map(({ key, value, keep }) => ({ key: key.trim(), value, keep })), headers: state.headers.map(({ key, value, keep }) => ({ key: key.trim(), value, keep }))
})

const errorLine = (id: string, text: string): HTMLElement => h('p', { class: 'mcp-err', id, role: 'alert' }, icon(ICONS.circleAlert), text)

function field(label: string, id: string, input: HTMLElement, help: string | null, error: string | undefined): HTMLElement {
  return h('div', { class: 'mcp-fld' }, h('label', { for: id }, label), input, help ? h('p', { class: 'mcp-help' }, help) : null, error ? errorLine(`e-${id}`, error) : null)
}

function textInput(state: State, key: 'name' | 'command' | 'url', id: string, errors: McpDraftErrors, extra: { mono?: boolean; placeholder?: string } = {}): HTMLInputElement {
  const bad = Boolean(errors[key])
  const input = h('input', { class: `text-input${extra.mono ? ' mono' : ''}${bad ? ' bad' : ''}`, id, value: state[key], spellcheck: 'false', placeholder: extra.placeholder, 'aria-invalid': bad ? 'true' : undefined, 'aria-describedby': bad ? `e-${id}` : undefined })
  input.addEventListener('input', () => void (state[key] = input.value))
  return input
}

function segment(label: string, options: ReadonlyArray<{ value: string; text: string; disabled?: boolean }>, current: string, pick: (value: string) => void): HTMLElement {
  const seg = h('div', { class: 'mcp-seg', role: 'group', 'aria-label': label })
  for (const option of options) seg.append(h('button', { type: 'button', 'aria-pressed': String(option.value === current), disabled: option.disabled === true, onClick: () => pick(option.value) }, option.text))
  return seg
}

function pairRow(rows: Row[], index: number, group: 'env' | 'headers', error: string | undefined, id: string | null, redraw: () => void): HTMLElement[] {
  const row = rows[index]
  const noun = group === 'env' ? 'Variable' : 'Header'
  const key = h('input', { class: `text-input mono${error ? ' bad' : ''}`, value: row.key, 'aria-label': `${noun} name`, 'aria-invalid': error ? 'true' : undefined, spellcheck: 'false' })
  key.addEventListener('input', () => void (row.key = key.value))
  const secret = row.keep || isSecretConfig(row.key, row.value)
  const value = h('input', { class: 'text-input mono', type: secret ? 'password' : 'text', value: row.value, 'aria-label': `${row.key || 'New'} value`, spellcheck: 'false', placeholder: 'value' })
  value.addEventListener('input', () => {
    row.value = value.value
    row.keep = false
  })
  const show = secret ? h('button', { class: 'mcp-sec-btn', type: 'button', 'aria-label': `Show ${row.key}`}, 'Show') : null
  if (show) show.addEventListener('click', () => void reveal(row, value, show, id, group))
  const remove = h('button', { class: 'mcp-kv-x', type: 'button', 'aria-label': `Remove ${row.key || 'row'}`, onClick: () => (rows.splice(index, 1), redraw()) }, icon(ICONS.closeSmall))
  return [h('div', { class: 'mcp-kv' }, key, h('span', { class: 'mcp-kv-val' }, value, show), remove), ...(error ? [errorLine(`e-${group}${index}`, error)] : [])]
}

async function reveal(row: Row, input: HTMLInputElement, button: HTMLElement, id: string | null, group: 'env' | 'headers'): Promise<void> {
  if (input.type === 'text') {
    input.type = 'password'
    button.textContent = 'Show'
    return
  }
  if (row.keep && id) {
    const result = await api.mcp.reveal({ id, key: row.key, group }).catch(() => null)
    if (!result?.ok) return void (button.textContent = 'Not found')
    input.value = result.value
    row.value = result.value
    row.keep = false
  }
  input.type = 'text'
  button.textContent = 'Hide'
}

function pairList(rows: Row[], group: 'env' | 'headers', errors: McpDraftErrors, id: string | null, redraw: () => void): HTMLElement {
  const prefix = group === 'env' ? 'env' : 'hdr'
  const noun = group === 'env' ? 'Environment' : 'Headers'
  const list = h('div', { class: 'mcp-fld' }, h('span', { class: 'mcp-lab' }, noun))
  rows.forEach((_, index) => list.append(...pairRow(rows, index, group, errors[`${prefix}${index}`], id, redraw)))
  const add = h('button', { class: 'btn small ghost', type: 'button', onClick: () => (rows.push({ key: '', value: '', keep: false }), redraw()) }, icon(ICONS.plus), group === 'env' ? 'Add variable' : 'Add header')
  list.append(h('div', {}, add))
  return list
}

function agentField(state: State, options: FormOptions, errors: McpDraftErrors, redraw: () => void): HTMLElement {
  if (options.mode === 'edit' && options.server) {
    const agent = options.server.agent
    return h('div', { class: 'mcp-fld' }, h('span', { class: 'mcp-lab' }, 'Agent and file'), h('div', { class: 'mcp-inline', style: 'display:flex;gap:8px;align-items:center' }, agentMark(agent), AGENT_NAMES[agent], h('span', { class: 'mcp-mono mcp-note' }, AGENT_FILES[agent])))
  }
  const chips = h('div', { class: 'mcp-chips', role: 'group', 'aria-label': 'Agents' })
  for (const agent of AGENTS) {
    const on = state.agents.has(agent)
    chips.append(h('button', { class: 'mcp-chip', type: 'button', 'aria-pressed': String(on), onClick: () => (on ? state.agents.delete(agent) : state.agents.add(agent), redraw()) }, h('span', { class: 'mcp-ck' }, icon(ICONS.check)), agentMark(agent) ?? '', AGENT_NAMES[agent]))
  }
  return h('div', { class: 'mcp-fld' }, h('span', { class: 'mcp-lab' }, 'Add to'), chips, h('p', { class: 'mcp-help' }, "Dawsha writes the server into each agent's own file. Ticking two adds it to both."), errors.agents ? errorLine('e-agents', errors.agents) : null)
}

function scopeField(state: State, options: FormOptions, errors: McpDraftErrors, redraw: () => void): HTMLElement {
  const others = [...state.agents].some((agent) => agent !== 'claude')
  if (others && state.scope !== 'user') state.scope = 'user'
  const projects = options.report.projects
  const project = projects.find((item) => item.id === state.projectId)
  const pick = (value: string): void => ((state.scope = value as McpDraftScope), redraw())
  const items = [{ value: 'user', text: 'User' }, { value: 'project', text: `This project${project ? `: ${project.name}` : ''}`, disabled: others || projects.length === 0 }, { value: 'shared', text: 'Shared .mcp.json', disabled: others || projects.length === 0 }]
  const help = others ? 'Codex and Gemini keep servers in one user file, so the project choices are off while they are ticked.' : state.scope === 'user' ? 'Available in every project you open with Claude Code.' : state.scope === 'project' ? 'Stored in your local Claude config for this project only.' : "Stored in the project's .mcp.json, shared with everyone who uses the repo."
  const control = options.mode === 'edit' ? h('span', { class: 'mcp-mono' }, options.server?.scopeLabel ?? '') : segment('Scope', items, state.scope, pick)
  const chooser = state.scope !== 'user' && projects.length > 1 && options.mode === 'add' ? projectSelect(state, projects, redraw) : null
  return h('div', { class: 'mcp-fld' }, h('span', { class: 'mcp-lab' }, 'Scope'), control, chooser, options.mode === 'add' ? h('p', { class: 'mcp-help' }, help) : null, errors.scope ? errorLine('e-scope', errors.scope) : null)
}

function projectSelect(state: State, projects: McpReport['projects'], redraw: () => void): HTMLElement {
  const select = h('select', { class: 'text-input', 'aria-label': 'Project' }, ...projects.map((item) => h('option', { value: item.id, selected: item.id === state.projectId }, item.name)))
  select.addEventListener('change', () => ((state.projectId = select.value), redraw()))
  return select
}

export function buildForm(state: State, options: FormOptions, errors: McpDraftErrors, redraw: () => void): HTMLElement {
  const root = h('div', {})
  root.append(field('Name', 'f-name', textInput(state, 'name', 'f-name', errors, { placeholder: 'for example context7' }), null, errors.name))
  root.append(agentField(state, options, errors, redraw), scopeField(state, options, errors, redraw))
  const types = [{ value: 'stdio', text: 'Command' }, { value: 'http', text: 'HTTP' }, { value: 'sse', text: 'SSE' }]
  root.append(h('div', { class: 'mcp-fld' }, h('span', { class: 'mcp-lab' }, 'Connection'), segment('Connection', types, state.transport, (value) => ((state.transport = value as McpDraftTransport), redraw())), h('p', { class: 'mcp-help' }, 'Command starts a program on this computer. HTTP and SSE connect to a URL.'), errors.transport ? errorLine('e-transport', errors.transport) : null))
  const id = options.server?.id ?? null
  if (state.transport === 'stdio') {
    const args = h('textarea', { class: 'text-input mono', id: 'f-args', rows: '3', spellcheck: 'false' }, state.args)
    args.addEventListener('input', () => void (state.args = args.value))
    root.append(field('Command', 'f-command', textInput(state, 'command', 'f-command', errors, { mono: true, placeholder: 'npx' }), null, errors.command), field('Arguments', 'f-args', args, 'One argument per line. Values that look like keys are hidden after saving.', errors.args), pairList(state.env, 'env', errors, id, redraw))
  } else {
    root.append(field('URL', 'f-url', textInput(state, 'url', 'f-url', errors, { mono: true, placeholder: 'https://example.com/mcp' }), null, errors.url), pairList(state.headers, 'headers', errors, id, redraw))
  }
  return root
}

export { initialState, toDraft }
export type { State }
