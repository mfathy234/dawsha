import { canOfferStop, formatUptime, portUrl, visiblePorts, type DevPort } from '../../shared/devPorts'
import { planRowUpdate, serviceLines, type LogRow } from '../../shared/serviceLogs'
import type { ServiceResources } from '../../shared/serviceResources'
import type { RunSnapshot } from '../../shared/runCommands'
import { addProject, focusPane } from '../actions'
import { api } from '../api'
import { RunCommandsPanel } from '../components/runCommandsPanel'
import { selectMenu, syncSelectMenu } from '../components/selectMenu'
import { devPortsStore } from '../devPorts/devPortsStore'
import { copyPortUrl, openPort, stopPort } from '../devPorts/portActions'
import { portsBody, sessionOfTab } from '../devPorts/portsView'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { store, type AppState } from '../state'
import { DatabasesTab } from './databasesTab'
import { askAgentAboutService, rowCanAsk } from './serviceAgent'
import { PerformanceTab } from './performanceTab'
import { ServiceFeed } from './serviceFeed'
import { moreMenu } from './moreMenu'
import { SERVICE_ICONS } from './serviceIcons'
import './services.css'

const pages = ['Overview', 'Logs', 'Containers', 'Environments', 'Ports', 'Performance', 'Databases'] as const
type Page = typeof pages[number]
const mainTabs = [['Performance', ICONS.chart], ['Databases', SERVICE_ICONS.database]] as const
const overflowPages = pages.filter(name => !mainTabs.some(([tab]) => tab === name))
const button = (text: string, action: () => void, svg?: string) =>
  h('button', { type: 'button', class: 'btn small', onClick: action }, svg ? icon(svg) : null, text)
const note = (text: string) => h('p', { class: 'svc-note', role: 'status' }, text)
const portId = (p: DevPort) => [p.pid, p.port, p.startedAt].join('-')

export class ServicesView {
  private page: Page = 'Overview'
  private selected = ''
  private resources?: ServiceResources
  private request = 0
  private projectKey = ''
  private timer?: number
  private envPage = 0
  private sourceKey = ''
  private readonly feed = new ServiceFeed(() => this.paintLogs(), () => {
    this.source.value = this.search.value = this.level.value = ''
    syncSelectMenu(this.level)
    syncSelectMenu(this.source)
    this.projectOutput()
  })
  private logRuns: RunSnapshot[] = []
  private runner?: RunCommandsPanel
  private performance?: PerformanceTab
  private databases?: DatabasesTab
  private readonly project = h('select', { 'aria-label': 'Project for commands and environment files', onChange: () => this.changeProject() })
  private readonly search = h('input', { type: 'search', placeholder: 'Search logs', 'aria-label': 'Search logs', onInput: () => this.searchLogs() })
  private readonly level = h('select', { id: 'service-level', 'aria-label': 'Log level', onChange: () => this.paintLogs() },
    ...['All levels','Info','Warnings','Errors'].map((label,i) => h('option', { value: ['', 'info', 'warn', 'error'][i] }, label)))
  private readonly source = h('select', { 'aria-label': 'Run', onChange: () => this.projectOutput() })
  private readonly more = moreMenu(overflowPages, name => this.show(name as Page))
  private readonly tabs = h('div', { class: 'svc-tabs layout-switch' },
    ...mainTabs.map(([name, svg]) => h('button', { type: 'button', class: 'btn small', 'data-page': name, onClick: () => this.show(name) }, icon(svg), name)), this.more.el)
  private readonly toolSlot = h('div', { class: 'svc-slot' })
  private readonly body = h('div', { class: 'svc-body' })
  private readonly lines = h('div', { class: 'svc-lines', tabindex: 0, 'aria-label': 'Run command output' })
  private readonly askLogs = h('button', { type: 'button', class: 'btn small', id: 'svc-ask-agent', title: 'Add the errors and warnings shown here to a session prompt', disabled: true, onClick: () => this.askAgent(this.askLogs) }, 'Send to agent')
  private readonly logs = h('section', { class: 'svc-logs' },
    this.feed.el,
    h('div', { class: 'svc-tools' }, this.search, selectMenu(this.level), selectMenu(this.source),
      button('Clear filters', () => {
        this.search.value = this.level.value = ''
        syncSelectMenu(this.level)
        syncSelectMenu(this.source)
        this.paintLogs()
      }), this.askLogs), this.lines)
  private readonly runButton = button('Run commands', () => this.toggleRuns(), ICONS.play)
  readonly el = h('section', { class: 'services-view', hidden: true, 'aria-label': 'Services' },
    h('div', { class: 'svc-tools svc-head' }, h('h2', {}, 'Services'), this.tabs, this.toolSlot,
      h('div', { class: 'svc-project-tools' }, selectMenu(this.project), button('Add project', () => void this.add(), ICONS.plus), button('Refresh', () => this.refresh(), ICONS.refresh), this.runButton)),
    this.body, this.logs)

  constructor() {
    devPortsStore.listen(() => {
      if (!this.el.hidden && (this.page === 'Overview' || this.page === 'Ports')) this.paint()
    })
  }

  update(state: AppState): void {
    const active = state.view === 'services'
    const entered = active && this.el.hidden
    if (active !== !this.el.hidden) {
      this.el.hidden = !active
      devPortsStore.hold(active)
      if (!active) {
        this.request++
        window.clearTimeout(this.timer)
        this.timer = undefined
        this.runner?.dispose()
        this.runner = undefined
        this.showTools(undefined)
        this.logRuns = []
        this.feed.show(false)
        this.feed.select()
        this.clearLogs()
        return
      }
    }
    if (!active) return
    if (entered) {
      this.projectKey = ''
    }
    const projects = state.settings.projects
    const key = JSON.stringify(projects.map(p => [p.id, p.folder, p.name]))
    if (entered || this.projectKey !== key) {
      this.projectKey = key
      const previous = this.project.value || state.panes.find(p => p.id === state.focusedId)?.projectId
      this.project.replaceChildren(...projects.map(p => h('option', { value: p.id }, p.name)))
      if (!projects.length) this.project.append(h('option', { value: '' }, 'No project'))
      if (previous && projects.some(p => p.id === previous)) this.project.value = previous
      this.project.disabled = !projects.length
      syncSelectMenu(this.project)
      this.changeProject()
      this.show(this.page)
    }
  }

  private toggleRuns(open = this.runner?.el.hidden): void {
    this.runButton.setAttribute('aria-expanded', String(!!open))
    if (open) {
      const project = this.currentProject()
      if (project) this.runner?.setTarget({ projectId: project.id, folder: project.folder })
      this.runner?.show()
      this.runner?.focusPicker()
    } else this.runner?.hide()
  }

  private currentProject() {
    return store.state.settings.projects.find(p => p.id === this.project.value)
  }

  private async add(): Promise<void> {
    const project = await addProject()
    if (!project || this.el.hidden) return
    this.update(store.state)
    this.selectProject(project.id)
    this.toggleRuns(true)
  }

  private selectProject(id: string): void {
    if (this.project.value === id) return
    this.project.value = id
    syncSelectMenu(this.project)
    this.changeProject()
  }

  private projectOutput(): void {
    this.selected = ''
    this.feed.select()
    if (this.page === 'Containers') this.show('Logs')
    else this.paint()
  }

  private follow(port: DevPort): void {
    if (port.run && store.state.settings.projects.some(p => p.id === port.run?.projectId)) {
      this.selectProject(port.run.projectId)
    }
    this.selected = portId(port)
    this.search.value = this.level.value = ''
    syncSelectMenu(this.level)
    this.sourceKey = ''
    this.source.value = port.run?.id ?? ''
    this.clearLogs()
    this.feed.select(port)
    this.queueLogs()
    this.paint()
  }

  private changeProject(): void {
    this.selected = ''
    this.feed.select()
    this.runner?.dispose()
    const project = this.currentProject()
    this.logRuns = []
    // Keep controls checkout-specific while allowing linked worktrees in the read-only log picker.
    const projectRuns = (rows: RunSnapshot[]) => rows.filter(r => r.projectId === project?.id)
    const controls = (rows: RunSnapshot[]) => rows.filter(r => r.folder === project?.folder)
    let receivedUpdate = false
    const runs = api.runs
    const runner: RunCommandsPanel = new RunCommandsPanel({
      ...runs,
      list: async () => {
        const rows = projectRuns(await runs.list())
        if (!receivedUpdate && this.runner === runner) this.logRuns = rows
        return controls(rows)
      },
      onChanged: listener => runs.onChanged(items => {
        receivedUpdate = true
        const rows = projectRuns(items)
        if (this.runner === runner) this.logRuns = rows
        listener(controls(rows))
      })
    }, 'svc-')
    this.runner = runner
    runner.dismiss = () => this.toggleRuns(false)
    runner.onRuns(() => { if (this.runner === runner) this.queueLogs() })
    this.el.insertBefore(runner.el, this.body)
    this.toggleRuns(false)
    this.runButton.disabled = !project
    this.clearLogs()
    this.sourceKey = ''
    this.source.replaceChildren()
    syncSelectMenu(this.source)
    this.envPage = 0
    this.resources = undefined
    void this.readResources()
    this.paint()
    this.queueLogs()
  }

  private refresh(): void {
    this.feed.refreshNow()
    void devPortsStore.refresh()
    void this.readResources()
  }

  private async readResources(): Promise<void> {
    const ticket = ++this.request
    const result = await api.serviceResources(this.currentProject()?.folder ?? '').catch(() => undefined)
    if (ticket !== this.request) return
    this.resources = result ?? { containers: [], processes: [], environments: [], dockerError: 'Could not read containers.', envError: 'Could not read environment files.' }
    this.paint()
  }

  private show(page: Page): void {
    this.page = page
    for (const tab of this.tabs.querySelectorAll('[data-page]')) tab.setAttribute('aria-pressed', String(tab.getAttribute('data-page') === page))
    this.more.mark(overflowPages.includes(page) ? page : undefined)
    this.paintHead(page)
    this.body.hidden = page === 'Logs'
    if (page === 'Overview' && this.feed.container) this.feed.select()
    if (page === 'Containers' && this.feed.port) {
      this.selected = ''
      this.feed.select()
    }
    this.logs.hidden = page !== 'Overview' && page !== 'Logs' && page !== 'Containers'
    this.showTools(page)
    this.feed.show(!this.logs.hidden)
    this.paint()
    this.queueLogs()
  }

  private paintHead(page: Page): void {
    const tool = this.tool(page)
    this.el.classList.toggle('svc-tool-page', !!tool)
    this.toolSlot.replaceChildren(...(tool ? [tool.toolbar] : []))
  }

  /** Performance and Databases own their body; they sample or connect only while their tab is the one on screen. */
  private tool(page: Page): { el: HTMLElement; toolbar: HTMLElement; show(visible: boolean, containers?: ServiceResources['containers']): void } | undefined {
    if (page === 'Performance') return this.performance ??= new PerformanceTab(() => this.show('Databases'))
    if (page === 'Databases') return this.databases ??= new DatabasesTab()
    return undefined
  }

  private showTools(page: Page | undefined): void {
    for (const name of ['Performance', 'Databases'] as const) {
      const instance = name === 'Performance' ? this.performance : this.databases
      if (name !== page) instance?.show(false)
    }
  }

  private mountTool(): void {
    const tool = this.tool(this.page)
    if (!tool) return
    if (this.body.firstElementChild !== tool.el || this.body.children.length !== 1) this.body.replaceChildren(tool.el)
    tool.show(true, this.resources?.containers)
  }

  private queueLogs(): void {
    if (this.timer !== undefined) return
    this.timer = window.setTimeout(() => {
      this.timer = undefined
      if (!this.runner || this.logs.hidden) return
      const runs = this.logRuns
      const sourceKey = JSON.stringify(runs.map(r => r.id))
      if (this.sourceKey !== sourceKey) {
        this.sourceKey = sourceKey
        const id = this.feed.port?.run?.id ?? this.source.value
        this.source.replaceChildren(h('option', { value: '' }, 'All project runs'),
          ...runs.map(r => h('option', { value: r.id }, r.name + ' · ' + new Date(r.startedAt).toLocaleTimeString())))
        this.source.value = runs.some(r => r.id === id) ? id : ''
        syncSelectMenu(this.source)
      }
      this.paintLogs()
    }, 100)
  }

  private searchTimer?: number
  private shownRows: LogRow[] = []
  private shownKey = ''

  private clearLogs(): void {
    this.shownRows = []
    this.shownKey = ''
    this.lines.replaceChildren()
  }

  private searchLogs(): void {
    window.clearTimeout(this.searchTimer)
    this.searchTimer = window.setTimeout(() => this.paintLogs(), 150)
  }

  private logRow(row: LogRow): HTMLElement {
    const ask = rowCanAsk(row) ? h('button', { type: 'button', class: 'svc-line-ask', title: 'Ask an agent about this line', 'aria-label': `Ask an agent about ${row.message.slice(0, 60)}`, onClick: (event: Event) => this.askAgent(event.currentTarget as HTMLElement, row) }, 'Ask agent') : null
    return h('div', { class: 'svc-line', 'data-level': row.level }, h('span', {}, row.level), h('b', { title: row.name }, row.name), h('span', {}, row.message), ask)
  }

  private askAgent(anchor: HTMLElement, row?: LogRow): void {
    const port = this.feed.port
    const project = this.currentProject()
    const name = this.feed.container?.name ?? port?.name ?? row?.name ?? 'the selected run'
    askAgentAboutService(anchor, { name, port: port?.port, container: this.feed.container?.name, project: project && { name: project.name, folder: project.folder } }, this.shownRows, row)
  }

  /** New rows are appended and old ones trimmed from the front; only a different view of the logs rebuilds the list. */
  private paintRows(rows: LogRow[], key: string): void {
    const plan = key === this.shownKey ? planRowUpdate(this.shownRows, rows) : { mode: 'rebuild' as const }
    const stick = this.lines.scrollHeight - this.lines.scrollTop - this.lines.clientHeight < 30
    if (plan.mode === 'same') return
    if (plan.mode === 'rebuild') this.lines.replaceChildren(...rows.map((row) => this.logRow(row)))
    else {
      for (let i = 0; i < plan.drop; i++) this.lines.firstElementChild?.remove()
      this.lines.append(...rows.slice(plan.from).map((row) => this.logRow(row)))
    }
    this.shownRows = rows
    this.shownKey = key
    if (stick) this.lines.scrollTop = this.lines.scrollHeight
  }

  private noteLogs(text: string): void {
    this.askLogs.disabled = true
    this.shownRows = []
    this.shownKey = ''
    this.lines.replaceChildren(note(text))
  }

  private paintLogs(): void {
    const selected = this.feed.port ?? this.feed.container
    const id = this.feed.port?.run?.id ?? this.source.value
    const picker = this.source.closest<HTMLElement>('.select-menu')
    if (picker) picker.hidden = this.feed.custom || this.page === 'Containers'
    if (this.page === 'Containers' && !this.feed.container) {
      this.noteLogs('Select a container above to follow its Docker logs.')
      return
    }
    if (this.feed.message) {
      this.noteLogs(this.feed.message)
      return
    }
    const runs = this.feed.custom && selected
      ? [{ name: this.feed.file?.name ?? selected.name, output: this.feed.output }]
      : this.logRuns.filter(r => !id || r.id === id)
    const rows = serviceLines(runs, this.search.value, this.level.value)
    if (!rows.length) {
      this.noteLogs(this.search.value || this.level.value ? 'No output matches these filters.'
        : selected ? 'Waiting for log output…' : 'Select a service or start a project command to see its output here.')
      return
    }
    this.askLogs.disabled = false
    this.paintRows(rows, JSON.stringify([this.search.value, this.level.value, id, selected?.name, this.feed.custom]))
  }

  private paint(): void {
    if (this.el.hidden || this.page === 'Logs') return
    if (this.page === 'Performance' || this.page === 'Databases') { this.mountTool(); return }
    const active = document.activeElement
    const focus = active instanceof HTMLElement && this.body.contains(active) ? active.dataset.key : undefined
    const top = this.body.scrollTop
    if (this.page === 'Ports') {
      this.body.replaceChildren(...portsBody(store.state, {}, { empty: 'No dev ports found.', emptyHint: 'Start a local server to see its address.' }))
    } else if (this.page === 'Overview') this.overview()
    else if (!this.resources) this.body.replaceChildren(note('Reading local resources…'))
    else if (this.page === 'Containers') {
      const { containers, dockerError } = this.resources
      if (!dockerError && this.feed.container && !containers.some(c => c.id === this.feed.container?.id)) this.feed.select()
      this.body.replaceChildren(containers.length ? this.containerTable(containers) : note(dockerError || 'No containers found on this computer.'))
    } else {
      const { environments, envError } = this.resources
      const keys = [...new Set(environments.flatMap(e => e.keys))].sort()
      const batch = 100
      const last = Math.max(0, Math.ceil(keys.length / batch) - 1)
      this.envPage = Math.min(this.envPage, last)
      const offset = this.envPage * batch
      const columns = environments.map(e => new Set(e.keys))
      this.table(['Variable', ...environments.map(e => e.file)],
        keys.slice(offset, offset + batch).map(k => [k, ...columns.map(column => column.has(k) ? 'Defined' : 'Missing')]),
        envError || 'No variables found in project .env files.')
      if (last) {
        const prev = button('Previous', () => { this.envPage--; this.paint() })
        const next = button('Next', () => { this.envPage++; this.paint() })
        prev.disabled = !this.envPage
        next.disabled = this.envPage >= last
        this.body.prepend(h('div', { class: 'svc-tools' }, prev, 'Page ' + (this.envPage + 1) + ' of ' + (last + 1), next))
      }
      if (keys.length && envError) this.body.prepend(note(envError))
      this.body.prepend(note('Only variable names are compared. Values stay in the files.'))
    }
    if (focus) this.body.querySelector<HTMLElement>(`[data-key="${focus}"]`)?.focus({ preventScroll: true })
    this.body.scrollTop = top
  }

  private containerTable(containers: ServiceResources['containers']): HTMLElement {
    const rows = containers.map(container => {
      const selected = container.id === this.feed.container?.id
      const action = h('button', { type: 'button', class: 'btn small' }, icon(ICONS.reading), selected ? 'Following' : 'Logs')
      action.setAttribute('aria-label', 'Logs for ' + container.name)
      action.setAttribute('aria-pressed', String(selected))
      action.dataset.key = container.id
      return h('tr', { class: 'svc-container', 'data-selected': String(selected), onClick: () => {
        if (selected) return
        this.search.value = this.level.value = ''
        syncSelectMenu(this.level)
        this.clearLogs()
        this.feed.select(undefined, container)
        this.paint()
      } },
        h('td', {}, h('strong', {}, container.name)), h('td', {}, container.image),
        h('td', {}, h('span', { class: container.state === 'running' ? 'svc-live' : 'svc-warn' }, container.state)),
        h('td', {}, h('code', {}, container.ports || '—')), h('td', {}, action))
    })
    return h('table', { class: 'svc-table svc-containers' },
      h('thead', {}, h('tr', {}, ...['Container', 'Image', 'State', 'Ports', 'Output'].map(label => h('th', {}, label)))),
      h('tbody', {}, ...rows))
  }

  private table(headers: string[], rows: string[][], empty: string): void {
    this.body.replaceChildren(rows.length ? h('table', { class: 'svc-table' },
      h('thead', {}, h('tr', {}, ...headers.map(label => h('th', {}, label)))),
      h('tbody', {}, ...rows.map(row => h('tr', {}, ...row.map(value => h('td', {}, value)))))) : note(empty))
  }

  private overview(): void {
    const result = devPortsStore.result
    if (!result?.ok) {
      this.body.replaceChildren(note(result ? result.error : 'Looking for local services…'))
      return
    }
    const ports = visiblePorts(result.ports, false)
    const match = ports.find(p => portId(p) === this.selected)
    if (!match && this.feed.port) {
      this.feed.select()
      this.selected = ''
    }
    const current = match
    if (!ports.length) {
      this.body.replaceChildren(note('No local development servers detected. Start a server with Run commands or inspect all ports in Ports.'))
      return
    }
    const processes = new Map(this.resources?.processes.map(p => [p.pid, p]))
    const rows = ports.map(p => {
      const memory = processes.get(p.pid)?.memoryMB
      const conflict = result.conflicts.some(c => c.port === p.port && c.holderPid === p.pid)
      return h('button', { class: 'svc-row', 'data-key': portId(p), 'aria-pressed': String(current === p),
        onClick: () => this.follow(p) },
        h('strong', { title: p.name }, icon(ICONS.terminal), p.name),
        h('span', { class: 'svc-origin' }, p.run?.name ?? (p.tabId ? 'Terminal' : 'External')),
        h('span', { class: 'svc-pid' }, String(p.pid)),
        h('span', { class: 'svc-up' }, p.startedAt ? formatUptime(Date.now() - p.startedAt) : '—'),
        h('span', { class: conflict ? 'svc-warn' : 'svc-live' }, conflict ? 'Conflict' : 'Listening'),
        h('code', {}, ':' + p.port), h('span', {}, memory == null ? '—' : memory + ' MB'))
    })
    const table = h('div', {}, h('div', { class: 'svc-row' },
      ...['Local service', 'Source', 'PID', 'Uptime', 'Status', 'Port', 'Memory'].map((label,i) =>
        h('span', { class: ['', 'svc-origin', 'svc-pid', 'svc-up'][i] }, label))), ...rows)
    if (!current) {
      this.body.replaceChildren(table)
      return
    }
    const session = sessionOfTab(store.state, current.tabId)
    const owner = current.run?.name ?? session?.title ?? null
    const cpu = processes.get(current.pid)?.cpu
    const uptime = current.startedAt ? formatUptime(Date.now() - current.startedAt) : 'Unknown'
    const actions = [button('Open', () => openPort(current), ICONS.toolWeb), button('Copy URL', () => copyPortUrl(current), ICONS.copy)]
    if (canOfferStop(current)) actions.push(button('Stop…', () => void stopPort(current, owner)))
    const run = current.run
    const logs = run && store.state.settings.projects.some(p => p.id === run.projectId)
      ? button('View logs', () => { this.follow(current); this.show('Logs') }, ICONS.reading)
      : session ? button('Open session', () => focusPane(session.paneId), ICONS.terminal) : null
    if (logs) logs.dataset.key = 'logs'
    actions.forEach((el,i) => { el.dataset.key = 'action-' + i })
    this.body.replaceChildren(h('div', { class: 'svc-split' },
      table,
      h('aside', { class: 'svc-details' }, h('h3', {}, current.name), h('code', {}, portUrl(current)),
        h('dl', {}, h('dt', {}, 'Process ID'), h('dd', {}, String(current.pid)), h('dt', {}, 'Uptime'), h('dd', {}, uptime),
          h('dt', {}, 'CPU snapshot'), h('dd', {}, cpu == null ? '—' : cpu.toFixed(1) + '%'),
          h('dt', {}, current.run ? 'Command' : 'Session'), h('dd', {}, owner || 'Unlinked')),
        h('div', { class: 'svc-actions' }, ...actions),
        h('div', { class: 'svc-log-link' }, logs || button('Expand logs', () => this.show('Logs'), ICONS.maximize)))))
  }
}
