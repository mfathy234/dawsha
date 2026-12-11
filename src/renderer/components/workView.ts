import { activeMs, WORK_TYPES, WORK_LABELS, WORK_NOUNS, workTickets, workWindow, type WorkItem, type WorkPeriod, type WorkReport } from '../../shared/workDashboard'
import { filterWorkReport, workProjectOptions } from '../../shared/workSearch'
import { agentLabel } from '../../shared/agents'
import { api } from '../api'
import { resumeInNewPane } from '../actions'
import { h } from '../dom'
import { agentMark } from './agentMark'
import type { AppState } from '../state'
import { buildStackedBars } from './usageChart'
import { store } from '../state'
import type { TicketNotes } from '../../shared/ticketNotes'
import { TicketsPanel } from './workTickets'
import { selectMenu } from './selectMenu'
import { formatWorkSummary } from '../../shared/workSummary'
import type { WorkRecapData } from '../../shared/workRecap'
import { todaySection } from './workToday'
import { toast } from './toast'
import { pageHeader } from './pageHeader'
import { scheduledSection } from './scheduledSection'
import { queueSection, queueViewKey } from './queueSection'
import { DeliveryWork } from './deliveryWork'
import './workView.css'
import './automation.css'

type WorkMode = 'sessions' | 'tickets' | 'scheduled' | 'delivery'
const MODES: { value: WorkMode; label: string }[] = [{ value: 'sessions', label: 'Sessions' }, { value: 'tickets', label: 'Tickets' }, { value: 'scheduled', label: 'Scheduled' }, { value: 'delivery', label: 'Pull requests' }]
const UNIT: Record<WorkPeriod, string> = { today: 'day', week: 'week', month: 'month' }
const PERIODS: { value: WorkPeriod; label: string }[] = [{ value: 'today', label: 'Today' }, { value: 'week', label: 'This week' }, { value: 'month', label: 'This month' }]
const duration = (ms: number): string => {
  const minutes = Math.floor(Math.max(0, ms) / 60_000)
  return minutes < 60 ? `${minutes}m` : `${Math.floor(minutes / 60)}h ${minutes % 60}m`
}

export class WorkViewComponent {
  readonly el = h('main', { class: 'work-view', 'aria-label': 'Work dashboard' })
  private period: WorkPeriod = 'today'
  private report: WorkReport | null = null
  private recap: WorkRecapData | null = null
  private projectId: string | null = null
  private projectLabel = ''
  private search = ''
  private visible = false
  private loading = false
  private error: string | null = null
  private token = 0
  private timer: number | undefined
  private mode: WorkMode = 'sessions'
  /** Periods back from now: 0 is now, -1 the day, week or month before. */
  private offset = 0
  private notes: TicketNotes = {}
  private automationKey = ''
  private readonly tickets = new TicketsPanel()
  private readonly delivery = new DeliveryWork()

  /** An item's active time inside the shown period, the same measure the per-project totals use. */
  private itemTime(item: WorkItem): number {
    const { start, end } = this.shownWindow()
    return activeMs(item, start, end)
  }

  /** The period on screen, cut at now: the report's own range once it has loaded. */
  private shownWindow(): { start: number; end: number } {
    const now = Date.now()
    const window = this.report ? { start: this.report.start, end: this.report.end } : workWindow(this.period, now)
    return { start: window.start, end: Math.min(window.end, now) }
  }

  private step(by: number): void {
    const next = Math.min(0, this.offset + by)
    if (next === this.offset) return
    this.offset = next
    this.report = null
    void this.load()
  }

  /** "Today", "Yesterday", "Thu, Oct 15"; "This week", "Oct 5 – Oct 11"; "This month", "September 2026". */
  private periodLabel(): string {
    if (this.offset === 0) return PERIODS.find(p => p.value === this.period)?.label ?? ''
    if (!this.report) return '…'
    const start = new Date(this.report.start)
    if (this.period === 'today') return this.offset === -1 ? 'Yesterday' : start.toLocaleDateString([], { weekday: 'short', month: 'short', day: 'numeric' })
    if (this.period === 'month') return start.toLocaleDateString([], { month: 'long', year: 'numeric' })
    const last = new Date(this.report.end - 1)
    return `${start.toLocaleDateString([], { month: 'short', day: 'numeric' })} – ${last.toLocaleDateString([], { month: 'short', day: 'numeric' })}`
  }

  update(state: AppState): void {
    const visible = state.view === 'work'
    this.delivery.update(state, visible && this.mode === 'delivery')
    // A saved ticket name or link shows at once.
    if (state.settings.ticketNotes !== this.notes) {
      this.notes = state.settings.ticketNotes
      if (visible && this.visible) this.render()
    }
    const key = this.mode === 'scheduled' ? JSON.stringify([state.settings.scheduledRuns, state.settings.queuedPrompts, state.settings.queueConcurrency, state.settings.queueAgent, state.settings.projects, queueViewKey()]) : ''
    if (key !== this.automationKey) {
      this.automationKey = key
      if (visible && this.visible) this.render()
    }
    if (visible === this.visible) return
    this.visible = visible
    window.clearInterval(this.timer)
    if (!visible) { this.token++; return }
    void this.load()
    this.timer = window.setInterval(() => void this.load(), 30_000)
  }

  private async load(): Promise<void> {
    const token = ++this.token
    this.loading = true
    this.render()
    try {
      const [report, recap] = await Promise.all([api.workReport(this.period, this.offset), api.workRecap().catch(() => this.recap)])
      if (token !== this.token) return
      this.report = report
      this.recap = recap
      this.error = null
    } catch {
      if (token !== this.token) return
      this.error = 'Could not read your work history. Try refreshing.'
    }
    this.loading = false
    this.render()
  }

  private changePeriod(period: WorkPeriod): void {
    if (period === this.period) return
    this.period = period
    this.offset = 0
    this.report = null
    void this.load()
  }

  private async copySummary(): Promise<void> {
    if (!this.report || this.loading) return
    const text = formatWorkSummary(this.report, {
      now: Date.now(), periodLabel: this.periodLabel(), mode: this.mode === 'tickets' ? 'tickets' : 'sessions',
      query: this.search, projectId: this.projectId, notes: this.notes
    })
    try {
      await api.writeClipboard(text)
      toast('Copied', 'info')
    } catch { toast('Could not copy the summary. Try again.') }
  }

  private render(): void {
    const focused = document.activeElement
    // The 30-second refresh rebuilds the view, so the search box and an open ticket editor keep focus.
    const restoreSelector = !(focused instanceof HTMLInputElement) ? null
      : focused.id === 'work-search' ? '#work-search'
        : focused.closest('.work-ticket-form') ? `.work-ticket-form input[aria-label="${focused.getAttribute('aria-label')}"]` : null
    const selection = restoreSelector && focused instanceof HTMLInputElement ? [focused.selectionStart, focused.selectionEnd] : null
    this.renderContent()
    const input = restoreSelector ? this.el.querySelector<HTMLInputElement>(restoreSelector) : null
    if (!input) return
    input.focus()
    if (selection) input.setSelectionRange(selection[0], selection[1])
  }

  private renderContent(): void {
    this.el.setAttribute('aria-busy', String(this.loading))
    this.el.replaceChildren(this.header(), h('div', { class: 'work-body' }, ...this.bodyNodes()))
  }

  private header(): HTMLElement {
    return pageHeader({ title: 'Work', subtitle: `What got done · ${this.periodLabel()}`, actions: [
      h('div', { class: 'rp-tabs work-periods', role: 'tablist', 'aria-label': 'Work period' }, ...PERIODS.map(p => h('button', {
        class: `rp-tab${this.period === p.value ? ' selected' : ''}`, type: 'button', role: 'tab', 'aria-selected': String(this.period === p.value),
        onClick: () => this.changePeriod(p.value)
      }, p.label))),
      h('div', { class: 'work-step', role: 'group', 'aria-label': 'Move through periods' },
        h('button', { class: 'btn ghost work-step-btn', type: 'button', id: 'work-prev', 'aria-label': `Previous ${UNIT[this.period]}`, title: `Previous ${UNIT[this.period]}`, disabled: this.loading && !this.report, onClick: () => this.step(-1) }, '‹'),
        h('span', { class: 'work-step-label', id: 'work-period-label', 'aria-live': 'polite' }, this.periodLabel()),
        h('button', { class: 'btn ghost work-step-btn', type: 'button', id: 'work-next', 'aria-label': `Next ${UNIT[this.period]}`, title: `Next ${UNIT[this.period]}`, disabled: this.offset === 0, onClick: () => this.step(1) }, '›')),
      h('button', { class: 'btn ghost', type: 'button', disabled: this.loading || !this.report, onClick: () => void this.copySummary() }, 'Copy summary'),
      h('button', { class: 'btn ghost', type: 'button', disabled: this.loading, onClick: () => void this.load() }, 'Refresh')
    ] })
  }

  private bodyNodes(): Node[] {
    const nodes: Node[] = [this.toolbar()]
    if (this.mode === 'delivery') return [...nodes, this.delivery.el]
    if (this.mode === 'scheduled') return [...nodes, scheduledSection(), queueSection()]
    nodes.unshift(todaySection(this.recap, this.loading))
    if (this.projectId) nodes.push(this.selectedProject())
    if (this.error) nodes.push(h('p', { class: 'field-error', role: 'alert' }, this.error))
    const source = this.report
    if (!source) {
      if (this.loading) nodes.push(h('p', { class: 'usage-empty', role: 'status' }, 'Reading your work history…'))
      return nodes
    }
    if (this.mode === 'tickets') {
      nodes.push(...this.tickets.render(source, {
        notes: this.notes, query: this.search, projectId: this.projectId, window: this.shownWindow(), duration,
        renderItem: (item) => this.item(item), setProject: (id) => this.setProject(id), rerender: () => this.render()
      }))
      return nodes
    }
    const searched = filterWorkReport(source, this.search, null, this.shownWindow().end)
    const report = filterWorkReport(source, this.search, this.projectId, this.shownWindow().end)
    nodes.push(this.stats(report))
    if (report.total === 0) {
      nodes.push(h('p', { class: 'usage-empty', role: 'status' }, this.search.trim()
        ? `No matches for “${this.search.trim()}”. Clear the search to see more work.`
        : this.projectId ? 'No work for this project in this period.' : 'No work in this period. Sessions in your Dawsha projects appear here.'))
      if (searched.total) nodes.push(this.projects(searched))
      return nodes
    }
    if (this.period !== 'today') nodes.push(this.chart(report))
    nodes.push(this.projects(searched), this.items(report), h('p', { class: 'usage-local muted' },
      'One item per session, counted on its last activity day. Time spent is active time in this period (breaks over 5 minutes do not count). The type comes from the branch and your own commits.'))
    return nodes
  }

  private toolbar(): HTMLElement {
    return h('div', { class: 'work-toolbar' },
      h('div', { class: 'rp-tabs', role: 'tablist', 'aria-label': 'Count by' }, ...MODES.map(m => h('button', {
        class: `rp-tab${this.mode === m.value ? ' selected' : ''}`, type: 'button', role: 'tab', 'aria-selected': String(this.mode === m.value), id: `work-mode-${m.value}`,
        onClick: () => {
          this.mode = m.value
          this.automationKey = ''
          this.delivery.update(store.state, this.mode === 'delivery')
          this.render()
        }
      }, m.label))),
      h('span', { class: 'spacer' }),
      this.mode === 'scheduled' || this.mode === 'delivery' ? null : this.filters())
  }

  private stats(report: WorkReport): HTMLElement {
    const parts = [...WORK_TYPES.map((type) => ({ id: `work-${type}`, count: report.counts[type], ...WORK_NOUNS[type] })), { id: 'work-total', count: report.total, one: 'total', many: 'total' }]
    return h('div', { class: 'work-stats', role: 'group', 'aria-label': 'Work summary' }, ...parts.map(part => h('span', { class: `work-stat${part.id === 'work-total' ? ' total' : ''}`, id: part.id },
      h('span', { class: 'count-value' }, String(part.count)), ` ${part.count === 1 ? part.one : part.many}`)))
  }

  private setProject(id: string | null): void {
    this.projectId = id
    this.projectLabel = this.report?.projects.find(p => p.projectId === id)?.project ?? this.projectLabel
    this.render()
  }

  private clearSearch(): void {
    this.search = ''
    this.render()
    this.el.querySelector<HTMLInputElement>('#work-search')?.focus()
  }

  private selectedProject(): HTMLElement {
    return h('div', { class: 'work-filter-bar' }, h('span', { class: 'work-selected-project' }, this.projectLabel,
      h('button', { class: 'btn ghost', type: 'button', 'aria-label': 'Remove project filter', onClick: () => this.setProject(null) }, '×')))
  }

  private filters(): HTMLElement {
    const input = h('input', { class: 'text-input', id: 'work-search', type: 'search', value: this.search,
      placeholder: 'Search work…', 'aria-label': 'Search work',
      onInput: (event: Event) => {
        if ((event as InputEvent).isComposing) return
        this.search = (event.target as HTMLInputElement).value
        this.render()
      },
      onCompositionend: (event: Event) => { this.search = (event.target as HTMLInputElement).value; this.render() },
      onKeydown: (event: Event) => {
        if ((event as KeyboardEvent).key === 'Escape') { event.preventDefault(); event.stopPropagation(); this.clearSearch() }
      }
    })
    const rows = this.report ? this.mode === 'sessions' ? this.report.items : workTickets(this.report.items, this.shownWindow().start, this.shownWindow().end) : []
    const options = workProjectOptions(rows)
    // A retained selection stays removable even in a period with no work from that project.
    if (this.projectId && !options.some(p => p.projectId === this.projectId)) options.push({ projectId: this.projectId, project: this.projectLabel, count: 0 })
    const select = h('select', { id: 'work-project-filter', 'aria-label': 'Filter by project',
      onChange: (event: Event) => this.setProject((event.target as HTMLSelectElement).value || null)
    }, h('option', { value: '' }, `All projects (${rows.length})`),
    ...options.map(p => h('option', { value: p.projectId }, `${p.project} (${p.count})`)))
    select.value = this.projectId ?? ''
    return h('div', { class: 'work-filters', role: 'group', 'aria-label': 'Search and project filters' },
      h('div', { class: 'work-search' }, input,
        this.search ? h('button', { class: 'btn ghost work-search-clear', type: 'button', 'aria-label': 'Clear search', onClick: () => this.clearSearch() }, '×') : null),
      selectMenu(select))
  }

  private chart(report: WorkReport): HTMLElement {
    return h('section', { class: 'usage-panel', 'aria-label': 'Items per day' },
      h('div', { class: 'usage-panel-head' }, h('h2', {}, 'Items per day'), h('span', { class: 'spacer' }),
        h('div', { class: 'usage-legend' }, ...WORK_TYPES.map(type => h('span', { class: 'usage-key' }, h('span', { class: `usage-swatch work-${type}` }), WORK_LABELS[type])))),
      buildStackedBars(report.buckets.map((b, i) => ({ key: b.key,
        label: report.buckets.length <= 7 ? new Date(`${b.key}T12:00:00`).toLocaleDateString([], { weekday: 'short' }) : i % 5 === 0 || i === report.buckets.length - 1 ? String(Number(b.key.slice(-2))) : '',
        title: `${b.key}: ${WORK_TYPES.map(t => `${WORK_LABELS[t]} ${b.counts[t]}`).join(', ')}`,
        segments: WORK_TYPES.map(t => ({ className: `work-${t}`, value: b.counts[t] }))
      })), n => String(n)))
  }

  private projects(report: WorkReport): HTMLElement {
    return h('section', { class: 'usage-panel work-projects', 'aria-label': 'Per project' }, h('h2', {}, 'Per project'),
      h('div', { class: 'work-table-scroll' }, h('table', { class: 'usage-table work-table', id: 'work-by-project' },
        h('thead', {}, h('tr', {}, ...['Project', ...WORK_TYPES.map(t => WORK_LABELS[t]), 'Total', 'Time spent'].map((text, i) => h('th', { scope: 'col', class: i ? 'num' : '' }, text)))),
        h('tbody', {}, ...report.projects.map(row => h('tr', { 'data-project': row.projectId },
          h('td', {}, h('button', { class: 'usage-sort work-project-button', type: 'button', 'aria-label': `Filter by ${row.project}`, 'aria-pressed': String(this.projectId === row.projectId), onClick: () => this.setProject(this.projectId === row.projectId ? null : row.projectId) }, row.project)),
          ...WORK_TYPES.map(t => h('td', { class: 'num' }, String(row.counts[t]))), h('td', { class: 'num' }, String(row.total)), h('td', { class: 'num' }, duration(row.durationMs))))))))
  }

  private items(report: WorkReport): HTMLElement {
    const items = report.items
    return h('section', { class: 'usage-panel', 'aria-label': 'Items' },
      h('div', { class: 'usage-panel-head' }, h('h2', {}, `Items · ${items.length}`), this.projectId ? h('button', { class: 'btn ghost', type: 'button', onClick: () => this.setProject(null) }, 'All projects') : null),
      h('ul', { class: 'work-items' }, ...items.map(item => this.item(item))))
  }

  private item(item: WorkItem): HTMLElement {
    return h('li', {}, h('button', { class: 'work-item', type: 'button', onClick: () => void this.open(item) },
      h('span', { class: 'work-item-main' }, h('strong', {}, item.title), h('span', { class: `work-chip work-${item.type}` }, WORK_LABELS[item.type]),
        !this.projectId ? h('span', { class: 'work-project-chip' }, item.project) : null, item.ticket ? h('span', { class: 'work-ticket' }, item.ticket) : null),
      h('span', { class: 'work-item-meta' }, agentMark(item.agent), agentLabel(item.agent), ' · ',
        item.worktree ? `${item.worktree} · ` : '', item.branch ?? 'Unknown branch',
        ' · ', new Date(item.endedAt).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }), ' · ', duration(this.itemTime(item)))))
  }

  private async open(item: WorkItem): Promise<void> {
    try {
      if (item.session) await resumeInNewPane(item.session)
    } catch {
      this.error = 'Could not open this item. Its project may no longer be available.'
      this.render()
    }
  }

}
