import { agentLabel } from '../../shared/agents'
import { type PullRequest, type ProjectDelivery } from '../../shared/devops'
import { detectPermissionPrompt } from '../../shared/permissionPrompt'
import { addHomeTodo, clearDoneHomeTodos, moveHomeTodo, removeHomeTodo, toggleHomeTodo, type HomeTodo } from '../../shared/homeTodos'
import { colorOfProject } from '../../shared/projectColor'
import { groupPullRequests, type PrLane } from '../../shared/prBoard'
import { describeSchedule, scheduleNextRun } from '../../shared/schedules'
import { formatDuration } from '../../shared/sessionCost'
import { compareSessionStates, countSessionStates, SESSION_STATE_LABELS, sessionState, type SessionState } from '../../shared/sessionState'
import type { ResumeSession } from '../../shared/types'
import { formatAgo } from '../../shared/updates'
import { formatTokens, formatUsd, type UsageReport } from '../../shared/usage'
import { formatRecapText, type WorkRecapData } from '../../shared/workRecap'
import { activeMs, type WorkReport } from '../../shared/workDashboard'
import { dailyActiveMs, dayBounds, dayKeyOf, daySummary, formatSpan, hourlyMinutes, projectShares, setHomeNote, standupText, streakDays, trendText } from '../../shared/homeStats'
import { columnChart, countUp, donut, progressRing, sparkline } from './homeCharts'
import type { BoardWidgetId, WidgetId } from '../../shared/homeLayout'
import { answerPermission, focusPane, openPalette, permissionTail, openQuickPick, openResumePicker, resumeInNewPane, saveSettings, showView, startSessionIn } from '../actions'
import { api } from '../api'
import { derivePanes, type PaneView } from '../derive'
import { DeliveryFeed, deliveryNotice } from '../devops/deliveryFeed'
import { openPullRequest } from '../devops/navigation'
import { h, icon } from '../dom'
import { enableDrag } from '../drag'
import { ICONS } from '../icons'
import { answerInbox, inboxItems } from '../inbox'
import { sessionNote } from '../sessionNotes'
import { store, type AppState } from '../state'
import { paneTodo } from '../todoFeed'
import { agentMark } from './agentMark'
import { selectMenu, syncSelectMenu } from './selectMenu'
import { toast } from './toast'
import { todayRecap } from './workToday'
import { PortsWidget } from './homePortsWidget'

/** One widget's live body: header tools plus a body it repaints only when what it shows changes. */
export interface HomeWidgetView {
  readonly body: HTMLElement
  readonly tools: HTMLElement[]
  update(state: AppState, visible: boolean): void
}

/** Loads on a timer while someone is looking, and tells its widgets when the answer changes. */
export class Poll<T> {
  data: T | null = null
  loading = false
  failed = false
  private timer: number | undefined
  private readonly listeners = new Set<() => void>()
  private users = 0
  constructor(private readonly load: () => Promise<T>, private readonly everyMs: number) {}

  listen(paint: () => void): void { this.listeners.add(paint) }

  /** Each visible widget holds the poll open; the last to leave stops it. */
  hold(on: boolean): void {
    const before = this.users
    this.users = Math.max(0, this.users + (on ? 1 : -1))
    if (before === 0 && this.users > 0) {
      void this.refresh()
      this.timer = window.setInterval(() => { if (!document.hidden) void this.refresh() }, this.everyMs)
      document.addEventListener('visibilitychange', this.onVisible)
    } else if (this.users === 0) {
      window.clearInterval(this.timer)
      document.removeEventListener('visibilitychange', this.onVisible)
    }
  }

  private readonly onVisible = (): void => { if (!document.hidden) void this.refresh() }

  async refresh(): Promise<void> {
    if (this.loading) return
    this.loading = true
    try {
      this.data = await this.load()
      this.failed = false
    } catch {
      this.failed = true
    } finally {
      this.loading = false
      for (const paint of this.listeners) paint()
    }
  }
}

export const recapPoll = new Poll<WorkRecapData>(() => api.workRecap(), 60_000)
const usagePoll = new Poll<UsageReport>(() => api.usageReport('7d'), 5 * 60_000)
const resumePoll = new Poll<ResumeSession[]>(() => api.listAllResumable({ limit: 8 }), 2 * 60_000)
const yesterdayPoll = new Poll<WorkReport>(() => api.workReport('today', -1), 10 * 60_000)
const weekPoll = new Poll<WorkReport>(() => api.workReport('week', 0), 5 * 60_000)
const lastWeekPoll = new Poll<WorkReport>(() => api.workReport('week', -1), 30 * 60_000)

export const todayStart = (now: number): number => { const day = new Date(now); day.setHours(0, 0, 0, 0); return day.getTime() }
/** A report's active time up to the same point in its period as `now` is in the current one, for fair comparisons. */
const elapsedTotal = (report: WorkReport | null, elapsed: number): number => {
  if (!report) return 0
  const end = Math.min(report.end, report.start + elapsed)
  return report.items.reduce((sum, item) => sum + activeMs(item, report.start, end), 0)
}
const spendToday = (state: AppState): number | null =>
  Object.values(state.usage.projectsToday).reduce<number | null>((sum, project) => project.costUsd === null ? sum : (sum ?? 0) + project.costUsd, null)

export const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? '' : 's'}`
export const toolButton = (label: string, run: () => void, svg?: string): HTMLButtonElement =>
  h('button', { type: 'button', class: 'btn ghost small hw-tool', onClick: run }, svg ? icon(svg) : null, label)
export const empty = (text: string): HTMLElement => h('p', { class: 'hw-empty', role: 'status' }, text)
/** Placeholder rows the size of a short list while a poll answers, so the card does not jump when the data lands. */
export const loading = (label: string): HTMLElement => h('div', { class: 'hw-skeleton', role: 'status', 'aria-label': label }, h('span', {}), h('span', {}), h('span', {}))
/** A line of what went wrong, with a way to try again. */
export const failed = (text: string, retry: () => void): HTMLElement[] => [empty(text), h('button', { type: 'button', class: 'btn small', onClick: retry }, 'Try again')]
export const stateDot = (state: SessionState): HTMLElement => h('span', { class: `hw-dot st-${state}`, title: SESSION_STATE_LABELS[state], 'aria-hidden': 'true' })
export const projectName = (id: string): string => store.state.settings.projects.find(project => project.id === id)?.name ?? ''
export const paneState = (view: PaneView): SessionState => sessionState({ status: view.status, attention: view.attention })

/** Base for widgets that paint from a signature: nothing is rebuilt while the signature holds. */
export abstract class Painted implements HomeWidgetView {
  readonly body = h('div', { class: 'hw-body' })
  /** Where paint() output goes; a widget with parts that must survive a repaint (a text box) points it elsewhere. */
  protected content: HTMLElement = this.body
  tools: HTMLElement[] = []
  private signature = ''
  protected abstract key(state: AppState): string
  protected abstract paint(state: AppState): Node[]
  update(state: AppState, visible: boolean): void {
    if (!visible) return
    const key = this.key(state)
    if (key === this.signature) return
    this.signature = key
    this.content.replaceChildren(...this.paint(state))
  }
  /** Forces the next update to paint, for data that arrives outside the store. */
  protected stale(): void {
    this.signature = ''
    this.update(store.state, true)
  }
}

/** A widget fed by a poll: holds it while shown, repaints when it answers. */
export abstract class Polled<T> extends Painted {
  private held = false
  private readonly polls: Poll<unknown>[]
  constructor(protected readonly poll: Poll<T>, ...more: Poll<unknown>[]) {
    super()
    this.polls = [poll as Poll<unknown>, ...more]
    for (const each of this.polls) each.listen(() => { if (this.held) this.stale() })
  }
  override update(state: AppState, visible: boolean): void {
    if (visible !== this.held) { this.held = visible; for (const each of this.polls) each.hold(visible) }
    super.update(state, visible)
  }
}

class BriefWidget extends Polled<WorkRecapData> {
  constructor() { super(recapPoll, yesterdayPoll as Poll<unknown>) }
  protected key(state: AppState): string {
    const states = derivePanes(state).filter(view => view.agent !== 'shell').map(paneState)
    return JSON.stringify([states, state.usage.projectsToday, this.poll.data?.report.items.map(item => [item.id, item.endedAt]), this.poll.data?.changes, yesterdayPoll.data?.items.length, Math.floor(state.now / 300_000)])
  }
  protected paint(state: AppState): Node[] {
    const counts = countSessionStates(derivePanes(state).filter(view => view.agent !== 'shell').map(paneState))
    const recap = todayRecap(this.poll.data)
    const spend = spendToday(state)
    const start = todayStart(state.now)
    const trend = trendText(recap.totalMs, elapsedTotal(yesterdayPoll.data, state.now - start))
    const stat = (key: string, label: string, value: number, format: (n: number) => string, tone: string, run: () => void, extra?: Node | null): HTMLElement => {
      const figure = h('span', { class: 'hw-stat-value' })
      countUp(figure, `brief.${key}`, value, format)
      return h('button', { type: 'button', class: `hw-stat ${tone}`, onClick: run }, h('span', { class: 'hw-stat-top' }, figure, extra ?? null), h('span', { class: 'hw-stat-label' }, label))
    }
    const whole = (n: number): string => String(Math.round(n))
    const hourly = this.poll.data ? hourlyMinutes(this.poll.data.report.items, start, state.now).slice(0, new Date(state.now).getHours() + 1) : []
    return [h('div', { class: 'hw-stats' },
      stat('needs', 'Need you', counts.needs, whole, counts.needs > 0 ? 'st-needs on' : 'st-needs', () => showView('inbox')),
      stat('working', 'Working', counts.working, whole, 'st-working', () => showView('grid')),
      stat('done', 'Done, unseen', counts.done, whole, 'st-done', () => showView('inbox')),
      h('div', { class: 'hw-stat-wrap' }, stat('time', 'Time today', recap.totalMs, ms => ms > 0 ? formatSpan(ms) : '—', 'plain', () => showView('work'),
        trend ? h('span', { class: `hw-trend ${trend.up ? 'up' : 'down'}`, title: 'Against yesterday at this time' }, trend.text) : null),
      hourly.some(minutes => minutes > 0) ? sparkline(hourly, 'Active minutes in each hour today') : null),
      stat('spend', 'Spend today', spend ?? 0, n => spend === null ? '—' : formatUsd(n), 'plain', () => showView('usage')),
      stat('lines', 'Lines committed', recap.totalAdded + recap.totalRemoved, n => recap.totalFiles > 0 ? whole(n) : '—', 'plain', () => showView('work'),
        recap.totalFiles > 0 ? h('span', { class: 'hw-trend plain' }, `+${recap.totalAdded} −${recap.totalRemoved}`) : null))]
  }
}

class NeedsWidget extends Painted {
  private readonly count = h('span', { class: 'chip needs', hidden: true })
  override tools = [this.count, toolButton('Inbox', () => showView('inbox'))]
  protected key(state: AppState): string {
    return JSON.stringify(this.items(state).map(item => [item.paneId, item.state, item.line, item.question, item.choices, item.waitText]))
  }
  private items(state: AppState) {
    return inboxItems(state).filter(item => item.state === 'needs' || item.unread).slice(0, 6)
  }
  protected paint(state: AppState): Node[] {
    const items = this.items(state)
    const waiting = items.filter(item => item.state === 'needs')
    this.count.hidden = waiting.length === 0
    this.count.textContent = `${waiting.length}${waiting[0] ? ` · ${waiting[0].waitText}` : ''}`
    if (items.length === 0) return [empty('Nothing needs you right now.')]
    return [h('ul', { class: 'hw-list' }, ...items.map(item => h('li', { class: 'hw-row hw-needs' },
      h('button', { type: 'button', class: 'hw-row-main', onClick: () => focusPane(item.paneId) },
        stateDot(item.state), agentMark(item.view.agent),
        h('span', { class: 'hw-row-text' }, h('strong', {}, item.view.title), h('span', { class: 'hw-sub' }, item.question || item.line)),
        h('span', { class: 'hw-meta' }, item.waitText)),
      item.answerable && detectPermissionPrompt(permissionTail(item.paneId), item.view.agent)
        ? h('div', { class: 'hw-choices hw-allow' },
          h('button', { type: 'button', class: 'btn small', 'aria-label': `Deny for ${item.view.title}`, onClick: () => { if (!answerPermission(item.paneId, false)) toast('That question is no longer open.', 'info') } }, 'Deny'),
          h('button', { type: 'button', class: 'btn small primary', 'aria-label': `Allow for ${item.view.title}`, onClick: () => { if (!answerPermission(item.paneId, true)) toast('That question is no longer open.', 'info') } }, 'Allow'))
        : item.answerable ? h('div', { class: 'hw-choices' }, ...item.choices.map(choice => h('button', {
        type: 'button', class: 'btn small', title: choice.label,
        onClick: () => { if (!answerInbox(item.paneId, choice.number)) toast('That question is no longer open.', 'info') }
      }, `${choice.number}. ${choice.label}`))) : null)))]
  }
}

class SessionsWidget extends Painted {
  override tools = [toolButton('New', () => openQuickPick(), ICONS.plus)]
  private views(state: AppState): PaneView[] {
    return derivePanes(state).filter(view => view.agent !== 'shell').sort((a, b) => compareSessionStates(paneState(a), paneState(b)))
  }
  protected key(state: AppState): string {
    return JSON.stringify(this.views(state).map(view => [view.pane.id, view.title, paneState(view), view.branch, view.project?.id, sessionNote(view.pane.id), paneTodo(view.pane.id)]))
  }
  protected paint(state: AppState): Node[] {
    const views = this.views(state)
    if (views.length === 0) return [empty('No sessions open.'), h('button', { type: 'button', class: 'btn primary small', onClick: () => openQuickPick() }, 'Start a session')]
    return [h('ul', { class: 'hw-list' }, ...views.map(view => {
      const todo = paneTodo(view.pane.id)
      const note = sessionNote(view.pane.id)
      const state = paneState(view)
      return h('li', {}, h('button', { type: 'button', class: 'hw-row-main', onClick: () => focusPane(view.pane.id) },
        stateDot(state), agentMark(view.agent),
        h('span', { class: 'hw-row-text' },
          h('strong', {}, view.title),
          h('span', { class: 'hw-sub' }, [view.project?.name, view.branch, todo?.current || note.planNow || note.recap].filter(Boolean).join(' · '))),
        todo && !todo.complete
          ? h('span', { class: 'hw-progress', title: `${todo.done} of ${todo.total} steps`, role: 'img', 'aria-label': `${todo.done} of ${todo.total} steps` }, h('span', { style: `width:${todo.percent}%` }))
          : h('span', { class: 'hw-meta' }, SESSION_STATE_LABELS[state])))
    }))]
  }
}

class ProjectsWidget extends Polled<WorkRecapData> {
  override tools = [toolButton('All', () => showView('projects'))]
  constructor() { super(recapPoll) }
  private ordered(state: AppState) {
    const recent = state.settings.recentProjectIds
    const rank = (id: string): number => { const at = recent.indexOf(id); return at < 0 ? Number.MAX_SAFE_INTEGER : at }
    return [...state.settings.projects].filter(project => !state.missingProjects.includes(project.id))
      .sort((a, b) => Number(Boolean(b.pinned)) - Number(Boolean(a.pinned)) || rank(a.id) - rank(b.id)).slice(0, 8)
  }
  protected key(state: AppState): string {
    const views = derivePanes(state)
    return JSON.stringify([this.poll.data?.report.projects, state.missingProjects, this.ordered(state).map(p => [p.id, p.name, p.color, p.pinned]), views.map(v => [v.project?.id, paneState(v)]), state.usage.projectsToday])
  }
  protected paint(state: AppState): Node[] {
    const projects = this.ordered(state)
    if (projects.length === 0) return [empty('Add a project to get started.')]
    const views = derivePanes(state)
    const rows = todayRecap(this.poll.data).rows
    const timeOf = (name: string): number => rows.filter(row => row.project === name).reduce((sum, row) => sum + row.activeMs, 0)
    const most = Math.max(1, ...projects.map(project => timeOf(project.name)))
    return [h('ul', { class: 'hw-list' }, ...projects.map(project => {
      const time = timeOf(project.name)
      const open = views.filter(view => view.project?.id === project.id && view.agent !== 'shell')
      const needs = open.filter(view => paneState(view) === 'needs').length
      const cost = state.usage.projectsToday[project.id]?.costUsd ?? null
      const meta = [open.length ? plural(open.length, 'open') : 'Nothing open', needs ? `${needs} need you` : '', time ? `${formatSpan(time)} today` : '', cost ? formatUsd(cost) : ''].filter(Boolean).join(' · ')
      const color = colorOfProject(project).color
      return h('li', { class: 'hw-row' },
        h('button', { type: 'button', class: 'hw-row-main', title: project.folder, onClick: () => open[0] ? focusPane(open[0].pane.id) : void startSessionIn(project.id) },
          h('span', { class: 'hw-avatar', style: `--c:${color}`, 'aria-hidden': 'true' }, project.name.slice(0, 2).toUpperCase()),
          h('span', { class: 'hw-row-text' }, h('strong', {}, project.name), h('span', { class: `hw-sub${needs ? ' st-needs-ink' : ''}` }, meta),
            time ? h('span', { class: 'hw-share', 'aria-hidden': 'true' }, h('span', { style: `width:${((time / most) * 100).toFixed(1)}%;background:${color}` })) : null)),
        h('div', { class: 'hw-row-tools' },
          h('button', { type: 'button', class: 'icon-btn', title: `New session in ${project.name}`, 'aria-label': `New session in ${project.name}`, onClick: () => void startSessionIn(project.id) }, icon(ICONS.plus)),
          h('button', { type: 'button', class: 'btn ghost small', title: `Resume a conversation in ${project.name}`, onClick: () => openResumePicker(project.id) }, 'Resume')))
    }))]
  }
}

function saveTodos(todos: HomeTodo[]): void {
  store.set(state => ({ ...state, settings: { ...state.settings, homeTodos: todos } }))
  void saveSettings({ homeTodos: todos })
}

class TodoWidget extends Painted {
  override tools = [toolButton('Clear done', () => saveTodos(clearDoneHomeTodos(store.state.settings.homeTodos)))]
  private readonly input = h('input', { type: 'text', class: 'text-input hw-todo-input', placeholder: 'Add a to-do and press Enter', 'aria-label': 'New to-do', maxlength: '300' }) as HTMLInputElement
  private readonly project = h('select', { 'aria-label': 'Project for the new to-do' }) as HTMLSelectElement
  private readonly projectMenu = selectMenu(this.project)
  private readonly form = h('form', { class: 'hw-todo-form' }, this.input, this.projectMenu)
  constructor() {
    super()
    this.projectMenu.classList.add('hw-todo-project')
    this.projectMenu.querySelector('.select-menu-trigger')?.prepend(icon(ICONS.folder))
    this.project.addEventListener('change', () => this.projectMenu.classList.toggle('assigned', !!this.project.value))
    this.form.addEventListener('submit', event => {
      event.preventDefault()
      const id = `todo-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`
      const next = addHomeTodo(store.state.settings.homeTodos, this.input.value, this.project.value || null, id, Date.now())
      if (next.length === store.state.settings.homeTodos.length) return
      this.input.value = ''
      saveTodos(next)
    })
  }
  protected key(state: AppState): string {
    const plans = derivePanes(state).map(view => [view.pane.id, view.title, paneTodo(view.pane.id)])
    return JSON.stringify([state.settings.homeTodos, state.settings.projects.map(p => [p.id, p.name]), plans])
  }
  protected paint(state: AppState): Node[] {
    const chosen = this.project.value
    this.project.replaceChildren(h('option', { value: '' }, 'No project'), ...state.settings.projects.map(p => h('option', { value: p.id }, p.name)))
    this.project.value = state.settings.projects.some(p => p.id === chosen) ? chosen : ''
    syncSelectMenu(this.project)
    this.projectMenu.classList.toggle('assigned', !!this.project.value)
    const todos = state.settings.homeTodos
    this.tools[0].hidden = !todos.some(todo => todo.done)
    const list = h('ul', { class: 'hw-list hw-todos', 'aria-label': 'Your to-dos' }, ...todos.map((todo, index) => this.row(todo, index)))
    const plans = derivePanes(state).flatMap(view => {
      const todo = paneTodo(view.pane.id)
      return todo && !todo.complete ? [{ view, todo }] : []
    })
    const open = todos.filter(todo => !todo.done).length
    return [this.form,
      todos.length ? list : empty('Nothing on your list.'),
      todos.length ? h('p', { class: 'hw-foot' }, `${open} open · ${todos.length - open} done`) : null,
      plans.length ? h('h3', { class: 'hw-subhead' }, 'Your agents are working on') : null,
      plans.length ? h('ul', { class: 'hw-list' }, ...plans.map(({ view, todo }) => h('li', {}, h('button', { type: 'button', class: 'hw-row-main', onClick: () => focusPane(view.pane.id) },
        agentMark(view.agent), h('span', { class: 'hw-row-text' }, h('strong', {}, view.title), h('span', { class: 'hw-sub' }, todo.current || 'Planning')),
        h('span', { class: 'hw-meta' }, `${todo.done}/${todo.total}`))))) : null
    ].filter((node): node is HTMLElement => node !== null)
  }
  private row(todo: HomeTodo, index: number): HTMLElement {
    const check = h('input', { type: 'checkbox', checked: todo.done, 'aria-label': `Done: ${todo.text}` }) as HTMLInputElement
    check.addEventListener('change', () => saveTodos(toggleHomeTodo(store.state.settings.homeTodos, todo.id)))
    const project = todo.projectId ? projectName(todo.projectId) : ''
    const row = h('li', { class: `hw-todo${todo.done ? ' done' : ''}`, 'data-todo': todo.id, title: 'Drag to reorder, or Alt+Up and Alt+Down' },
      h('label', { class: 'hw-todo-label' }, check, h('span', {}, todo.text)),
      project ? h('span', { class: 'hw-meta hw-todo-project-name' }, project) : null,
      h('button', { type: 'button', class: 'icon-btn hw-todo-remove', title: 'Remove', 'aria-label': `Remove ${todo.text}`, onClick: () => saveTodos(removeHomeTodo(store.state.settings.homeTodos, todo.id)) }, icon(ICONS.close)))
    row.addEventListener('keydown', event => {
      if (!event.altKey || (event.key !== 'ArrowUp' && event.key !== 'ArrowDown')) return
      event.preventDefault()
      saveTodos(moveHomeTodo(store.state.settings.homeTodos, todo.id, index + (event.key === 'ArrowUp' ? -1 : 1)))
      requestAnimationFrame(() => (this.body.querySelector(`[data-todo="${todo.id}"] input`) as HTMLElement | null)?.focus())
    })
    enableDrag(row, {
      ignore: 'button, input',
      targetAt: (x, y) => document.elementFromPoint(x, y)?.closest<HTMLElement>('.hw-todo') ?? null,
      mark: target => this.body.querySelectorAll('.hw-todo').forEach(node => node.classList.toggle('drop-target', node === target && node !== row)),
      drop: target => {
        const to = store.state.settings.homeTodos.findIndex(item => item.id === target.dataset.todo)
        if (to >= 0) saveTodos(moveHomeTodo(store.state.settings.homeTodos, todo.id, to))
      }
    })
    return row
  }
}

class RecapWidget extends Polled<WorkRecapData> {
  constructor() {
    super(recapPoll)
    this.tools = [toolButton('Copy standup', () => {
      const recap = todayRecap(this.poll.data)
      if (recap.rows.length === 0) { toast('Nothing to copy yet today.', 'info'); return }
      api.writeClipboard(formatRecapText(recap)).then(() => toast('Copied', 'info'), () => toast('Could not copy the recap. Try again.'))
    }), toolButton('Work', () => showView('work'))]
  }
  protected key(state: AppState): string { return JSON.stringify([this.poll.data, this.poll.loading && !this.poll.data, state.usage.generatedAt]) }
  protected paint(): Node[] {
    const recap = todayRecap(this.poll.data)
    if (recap.rows.length === 0) return this.poll.data ? [empty('Nothing yet today.')] : this.poll.failed ? failed('Could not read today’s work.', () => void recapPoll.refresh()) : [loading('Reading today’s work')]
    const changes = (row: { files: number; added: number; removed: number }): string => row.files === 0 ? 'Nothing committed' : `${plural(row.files, 'file')} +${row.added} −${row.removed}`
    return [h('ul', { class: 'hw-list' }, ...recap.rows.slice(0, 8).map(row => h('li', { class: 'hw-row' },
      h('div', { class: 'hw-row-main static' }, agentMark(row.agent),
        h('span', { class: 'hw-row-text' }, h('strong', {}, row.title), h('span', { class: 'hw-sub' }, `${row.project} · ${changes(row)}`)),
        h('span', { class: 'hw-meta' }, [formatDuration(row.activeMs), row.costUsd !== null ? formatUsd(row.costUsd) : ''].filter(Boolean).join(' · ')))))),
    h('p', { class: 'hw-foot' }, [`${plural(recap.rows.length, 'session')}`, formatDuration(recap.totalMs), recap.totalFiles ? `${plural(recap.totalFiles, 'file')} committed` : '', recap.totalCostUsd !== null ? formatUsd(recap.totalCostUsd) : ''].filter(Boolean).join(' · '))]
  }
}

type LanePr = PullRequest & { project: ProjectDelivery }
const LANE_TITLE: Record<PrLane, string> = { Inbox: 'Needs you', Replied: 'Waiting on others', Ready: 'Ready to merge' }

class PrsWidget extends Painted {
  private readonly feed = new DeliveryFeed(() => this.stale())
  constructor() {
    super()
    this.tools = [toolButton('Refresh', () => void this.feed.refresh()), toolButton('Board', () => showView('brief'))]
  }
  override update(state: AppState, visible: boolean): void {
    this.feed.update(visible, state.settings.devops.refreshMinutes, JSON.stringify(state.settings.projects.map(p => [p.id, p.folder])))
    super.update(state, visible)
  }
  private projects(state: AppState): ProjectDelivery[] {
    return (this.feed.snapshot?.projects ?? []).filter(project => !state.settings.devops.hiddenProjectIds.includes(project.id))
  }
  protected key(state: AppState): string { return JSON.stringify([this.projects(state), this.feed.loading, this.feed.error]) }
  protected paint(state: AppState): Node[] {
    const projects = this.projects(state)
    const lanes = groupPullRequests<LanePr>(projects.flatMap(project => project.prs.map(pr => ({ ...pr, project }))))
    const notice = deliveryNotice(this.feed, projects)
    const total = lanes.Inbox.length + lanes.Replied.length + lanes.Ready.length
    if (total === 0) return [notice ?? (this.feed.loading ? loading('Loading pull requests') : empty('No open pull requests.'))]
    const order: PrLane[] = ['Inbox', 'Ready', 'Replied']
    return [notice ?? h('span', { hidden: true }),
      h('div', { class: 'hw-lanes' }, ...order.map(lane => h('span', { class: `hw-lane lane-${lane.toLowerCase()}` }, h('strong', {}, String(lanes[lane].length)), ` ${LANE_TITLE[lane]}`))),
      h('ul', { class: 'hw-list' }, ...order.flatMap(lane => lanes[lane]).slice(0, 6).map(pr => h('li', {}, h('button', {
        type: 'button', class: 'hw-row-main', onClick: () => openPullRequest({ projectId: pr.project.id, id: pr.id }, 'home', pr.url)
      }, h('span', { class: 'hw-row-text' }, h('strong', {}, pr.title), h('span', { class: 'hw-sub' }, `#${pr.id} · ${pr.project.name} · ${pr.branch} → ${pr.target}`)),
      pr.newComments ? h('span', { class: 'hw-badge', title: 'New comments' }, `${pr.newComments} new`) : null))))]
  }
}

class UsageWidget extends Polled<UsageReport> {
  override tools = [toolButton('Usage', () => showView('usage'))]
  constructor() { super(usagePoll) }
  protected key(): string { return JSON.stringify([this.poll.data?.generatedAt, this.poll.failed]) }
  protected paint(): Node[] {
    const report = this.poll.data
    if (!report) return this.poll.failed ? failed('Could not read usage.', () => void usagePoll.refresh()) : [loading('Reading usage')]
    const cost = report.hasCost
    const amount = (bucket: UsageReport['buckets'][number]): number => Object.values(bucket.perAgent).reduce((sum, part) => sum + (cost ? part.costUsd ?? 0 : part.tokens), 0)
    const format = (value: number): string => cost ? formatUsd(value) : formatTokens(value)
    const values = report.buckets.map(amount)
    const total = values.reduce((sum, value) => sum + value, 0)
    const figure = h('strong', { class: 'hw-big' })
    countUp(figure, `usage.${cost ? 'cost' : 'tokens'}`, total, format)
    const day = (key: string): Date => { const [y, m, d] = key.split('-').map(Number); return new Date(y, m - 1, d) }
    const agents = report.byAgent.filter(agent => agent.tokens > 0)
    return [h('div', { class: 'hw-week-head' },
      h('div', {}, figure, h('span', { class: 'hw-sub' }, cost ? ' spent in 7 days' : ' tokens in 7 days')),
      h('div', { class: 'hw-week-facts' }, ...agents.map(agent => h('span', {}, h('strong', {}, cost ? formatUsd(agent.costUsd ?? 0) : formatTokens(agent.tokens)), ` ${agentLabel(agent.agent)}`)))),
    columnChart(report.buckets.map((bucket, index) => ({ value: values[index], label: report.hourly ? bucket.key.slice(11) : day(bucket.key).toLocaleDateString([], { weekday: 'short' }), title: `${bucket.key}: ${format(values[index])}` })),
      { highlight: report.buckets.length - 1, height: 110, ariaLabel: `${cost ? 'Spend' : 'Tokens'} each day for 7 days, ${format(total)} in all` })]
  }
}

class ScheduledWidget extends Painted {
  override tools = [toolButton('Manage', () => showView('work'))]
  protected key(state: AppState): string { return JSON.stringify([state.settings.scheduledRuns.map(run => [run.id, run.name, scheduleNextRun(run, state.now)]), state.settings.queuedPrompts.map(q => q.state)]) }
  protected paint(state: AppState): Node[] {
    const next = state.settings.scheduledRuns.map(run => ({ run, at: scheduleNextRun(run, state.now) })).filter((entry): entry is { run: typeof entry.run; at: number } => entry.at !== null)
      .sort((a, b) => a.at - b.at).slice(0, 4)
    const queue = state.settings.queuedPrompts
    const running = queue.filter(q => q.state === 'running').length
    const waiting = queue.filter(q => q.state === 'queued').length
    return [next.length ? h('ul', { class: 'hw-list' }, ...next.map(({ run, at }) => h('li', { class: 'hw-row' }, h('div', { class: 'hw-row-main static' },
      h('span', { class: 'hw-row-text' }, h('strong', {}, run.name), h('span', { class: 'hw-sub' }, `${projectName(run.projectId)} · ${describeSchedule(run)}`)),
      h('span', { class: 'hw-meta' }, new Date(at).toLocaleString([], { weekday: 'short', hour: '2-digit', minute: '2-digit' })))))) : empty('Nothing scheduled.'),
    h('p', { class: 'hw-foot' }, queue.length ? `Queue: ${running} running · ${waiting} waiting` : 'The prompt queue is empty.')]
  }
}

class ResumeWidget extends Polled<ResumeSession[]> {
  override tools = [toolButton('More', () => openResumePicker())]
  constructor() { super(resumePoll) }
  protected key(state: AppState): string { return JSON.stringify([this.poll.data?.map(s => [s.id, s.title, s.modifiedAt]), this.poll.failed, Math.floor(state.now / 60_000)]) }
  protected paint(state: AppState): Node[] {
    const sessions = this.poll.data
    if (!sessions) return this.poll.failed ? failed('Could not read past conversations.', () => void resumePoll.refresh()) : [loading('Reading past conversations')]
    if (sessions.length === 0) return [empty('No past conversations yet.')]
    return [h('ul', { class: 'hw-list' }, ...sessions.slice(0, 6).map(session => h('li', {}, h('button', {
      type: 'button', class: 'hw-row-main', title: session.firstPrompt ?? session.title,
      onClick: () => void resumeInNewPane(session).catch(() => toast('Could not resume that conversation.'))
    }, agentMark(session.agent), h('span', { class: 'hw-row-text' }, h('strong', {}, session.title), h('span', { class: 'hw-sub' }, [projectName(session.projectId), plural(session.messageCount, 'message')].filter(Boolean).join(' · '))),
    h('span', { class: 'hw-meta' }, formatAgo(session.modifiedAt, state.now))))))]
  }
}

const SHARE_COLORS = ['var(--accent)', 'var(--st-working)', 'var(--st-needs)', 'var(--text-2)', 'var(--text-3)']

function saveNotes(notes: Record<string, string>): void {
  store.set(state => ({ ...state, settings: { ...state.settings, homeNotes: notes } }))
  void saveSettings({ homeNotes: notes })
}

/** Today's report rows as title, project and time, longest first, for a standup. */
const standupRows = (report: WorkReport | null, end: number): { title: string; project: string; ms: number }[] =>
  (report?.items ?? []).map(item => ({ title: item.title, project: item.project, ms: activeMs(item, report!.start, Math.min(report!.end, end)) }))
    .filter(row => row.ms > 0).sort((a, b) => b.ms - a.ms)

class SummaryWidget extends Polled<WorkRecapData> {
  private readonly notes = h('textarea', { class: 'text-input hw-notes', rows: '3', maxlength: '4000', 'aria-label': 'Notes for today',
    placeholder: 'Notes for today: decisions, blockers, what to pick up tomorrow…' }) as HTMLTextAreaElement
  private readonly saved = h('span', { class: 'hw-saved', 'aria-live': 'polite' })
  private noteDay = ''
  private timer = 0

  constructor() {
    super(recapPoll, yesterdayPoll as Poll<unknown>)
    this.content = h('div', { class: 'hw-summary' })
    this.body.append(this.content, h('div', { class: 'hw-notes-box' },
      h('div', { class: 'hw-notes-head' }, h('h3', { class: 'hw-subhead' }, 'My notes'), this.saved), this.notes))
    this.notes.addEventListener('input', () => {
      window.clearTimeout(this.timer)
      this.saved.textContent = ''
      this.timer = window.setTimeout(() => {
        saveNotes(setHomeNote(store.state.settings.homeNotes, this.noteDay, this.notes.value))
        this.saved.textContent = 'Saved'
      }, 600)
    })
    this.tools = [toolButton('Copy summary', () => this.copy(false), ICONS.copy), toolButton('Copy standup', () => this.copy(true))]
  }

  private copy(standup: boolean): void {
    const state = store.state
    const text = standup
      ? standupText({ yesterday: standupRows(yesterdayPoll.data, Number.MAX_SAFE_INTEGER), today: standupRows(this.poll.data?.report ?? null, state.now),
        notes: this.notes.value, needs: inboxItems(state).filter(item => item.state === 'needs').length })
      : [`Day summary · ${new Date(state.now).toLocaleDateString([], { weekday: 'long', month: 'short', day: 'numeric' })}`, '', ...this.sentences(state),
        ...(this.notes.value.trim() ? ['', 'Notes', this.notes.value.trim()] : [])].join('\n')
    api.writeClipboard(text).then(() => toast(standup ? 'Standup copied' : 'Summary copied', 'info'), () => toast('Could not copy. Try again.'))
  }

  private sentences(state: AppState): string[] {
    const recap = todayRecap(this.poll.data)
    const start = todayStart(state.now)
    const bounds = this.poll.data ? dayBounds(this.poll.data.report.items, start, state.now) : { first: null, last: null }
    const counts = countSessionStates(derivePanes(state).filter(view => view.agent !== 'shell').map(paneState))
    return daySummary({ totalMs: recap.totalMs, sessions: recap.rows.length, projects: projectShares(recap.rows), files: recap.totalFiles, added: recap.totalAdded,
      removed: recap.totalRemoved, costUsd: recap.totalCostUsd ?? spendToday(state), firstAt: bounds.first, lastAt: bounds.last, needs: counts.needs, working: counts.working })
  }

  protected key(state: AppState): string {
    return JSON.stringify([this.poll.data?.report.items.map(item => [item.id, item.endedAt, item.spans?.length]), this.poll.data?.changes, this.poll.failed,
      state.usage.projectsToday, derivePanes(state).map(view => paneState(view)), Math.floor(state.now / 60_000), dayKeyOf(state.now)])
  }

  protected paint(state: AppState): Node[] {
    const day = dayKeyOf(state.now)
    if (day !== this.noteDay && document.activeElement !== this.notes) {
      this.noteDay = day
      this.notes.value = state.settings.homeNotes[day] ?? ''
    }
    if (!this.poll.data) return this.poll.failed ? failed('Could not read today’s work.', () => void recapPoll.refresh()) : [loading('Reading today’s work')]
    const recap = todayRecap(this.poll.data)
    const start = todayStart(state.now)
    const hour = new Date(state.now).getHours()
    const minutes = hourlyMinutes(this.poll.data.report.items, start, state.now)
    const shares = projectShares(recap.rows)
    const [lead, ...rest] = this.sentences(state)
    const busiest = minutes.indexOf(Math.max(...minutes))
    const longest = recap.rows[0]
    const chips = [
      longest ? h('span', { class: 'hw-fact', title: longest.title }, icon(ICONS.bolt), `Longest: ${longest.title.length > 32 ? `${longest.title.slice(0, 31)}…` : longest.title} · ${formatSpan(longest.activeMs)}`) : null,
      minutes[busiest] > 0 ? h('span', { class: 'hw-fact' }, icon(ICONS.chart), `Busiest hour: ${String(busiest).padStart(2, '0')}:00`) : null,
      recap.totalFiles > 0 ? h('span', { class: 'hw-fact' }, icon(ICONS.commit), `${plural(recap.totalFiles, 'file')} committed`) : null
    ]
    const hours = columnChart(minutes.map((value, index) => ({ value, label: index % 3 === 0 ? String(index).padStart(2, '0') : '', title: `${String(index).padStart(2, '0')}:00 · ${value} min active` })),
      { highlight: hour, height: 96, ariaLabel: `Active minutes per hour today; busiest ${String(busiest).padStart(2, '0')}:00` })
    const total = shares.reduce((sum, share) => sum + share.ms, 0)
    const chart = shares.length
      ? h('div', { class: 'hw-split' },
        donut(shares.map((share, index) => ({ label: share.label, value: share.ms, color: SHARE_COLORS[index % SHARE_COLORS.length] })), { value: formatSpan(total), caption: 'today' },
          `Time by project: ${shares.map(share => `${share.label} ${formatSpan(share.ms)}`).join(', ')}`),
        h('ul', { class: 'hw-legend-list' }, ...shares.map((share, index) => h('li', {},
          h('span', { class: 'hw-key', style: `background:${SHARE_COLORS[index % SHARE_COLORS.length]}`, 'aria-hidden': 'true' }),
          h('span', { class: 'hw-legend-name' }, share.label), h('span', { class: 'hw-meta' }, `${formatSpan(share.ms)} · ${Math.round((share.ms / total) * 100)}%`)))))
      : null
    return [h('div', { class: 'hw-summary-grid' },
      h('div', { class: 'hw-summary-main' },
        h('p', { class: 'hw-lead' }, lead), rest.length ? h('p', { class: 'hw-prose' }, rest.join(' ')) : null,
        chips.some(Boolean) ? h('div', { class: 'hw-facts' }, ...chips) : null,
        h('h3', { class: 'hw-subhead' }, 'Your day, hour by hour'), hours),
      chart ? h('div', { class: 'hw-summary-side' }, h('h3', { class: 'hw-subhead' }, 'Time by project'), chart) : null)]
  }
}

const WEEKDAY = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']

class WeekWidget extends Polled<WorkReport> {
  override tools = [toolButton('Work', () => showView('work'))]
  constructor() { super(weekPoll, lastWeekPoll as Poll<unknown>) }
  protected key(state: AppState): string { return JSON.stringify([this.poll.data?.items.map(item => [item.id, item.endedAt]), lastWeekPoll.data?.items.length, this.poll.failed, Math.floor(state.now / 300_000)]) }
  protected paint(state: AppState): Node[] {
    const report = this.poll.data
    if (!report) return this.poll.failed ? failed('Could not read this week.', () => void weekPoll.refresh()) : [loading('Reading this week')]
    const daily = dailyActiveMs(report.items, report.start, 7, state.now)
    const today = Math.min(6, Math.floor((todayStart(state.now) - report.start) / 86_400_000 + 0.5))
    const total = daily.reduce((sum, ms) => sum + ms, 0)
    const worked = daily.filter(ms => ms > 0).length
    const trend = trendText(total, elapsedTotal(lastWeekPoll.data, state.now - report.start))
    const figure = h('strong', { class: 'hw-big' })
    countUp(figure, 'week.total', total, formatSpan)
    return [h('div', { class: 'hw-week-head' },
      h('div', {}, figure, h('span', { class: 'hw-sub' }, ' this week'), trend ? h('span', { class: `hw-trend ${trend.up ? 'up' : 'down'}`, title: 'Against last week at this point' }, trend.text) : null),
      h('div', { class: 'hw-week-facts' },
        h('span', {}, h('strong', {}, worked ? formatSpan(total / worked) : '—'), ' avg/day'),
        h('span', {}, h('strong', {}, String(streakDays(daily, today))), '-day streak'))),
    columnChart(daily.map((ms, index) => ({ value: ms, label: WEEKDAY[index], title: `${WEEKDAY[index]}: ${ms > 0 ? formatSpan(ms) : 'nothing recorded'}` })),
      { highlight: today, height: 110, ariaLabel: `Hours worked each day this week, ${formatSpan(total)} in all` })]
  }
}

type FocusMode = 'focus' | 'break'
const FOCUS_MS: Record<FocusMode, number> = { focus: 25 * 60_000, break: 5 * 60_000 }

/** A focus timer that keeps time from timestamps, so it stays right while Home is hidden. */
class FocusWidget implements HomeWidgetView {
  readonly body = h('div', { class: 'hw-body hw-focus' })
  readonly tools: HTMLElement[] = []
  private mode: FocusMode = 'focus'
  private endsAt: number | null = null
  private left = FOCUS_MS.focus
  private done = 0
  private ticker = 0
  private readonly ring = progressRing(0)
  private readonly time = h('strong', { class: 'hw-focus-time', role: 'timer', 'aria-live': 'off' })
  private readonly caption = h('span', { class: 'hw-focus-caption' })
  private readonly toggle = h('button', { type: 'button', class: 'btn primary small', onClick: () => this.startPause() }) as HTMLButtonElement
  private readonly count = h('p', { class: 'hw-foot' })

  constructor() {
    this.body.append(h('div', { class: 'hw-focus-dial' }, this.ring.el, h('div', { class: 'hw-focus-center' }, this.time, this.caption)),
      h('div', { class: 'hw-focus-buttons' }, this.toggle,
        h('button', { type: 'button', class: 'btn ghost small', onClick: () => this.reset(this.mode) }, 'Reset'),
        h('button', { type: 'button', class: 'btn ghost small', onClick: () => this.reset(this.mode === 'focus' ? 'break' : 'focus') }, 'Skip')),
      this.count)
    this.render()
  }

  update(): void { this.render() }

  private remaining(): number { return this.endsAt === null ? this.left : Math.max(0, this.endsAt - Date.now()) }

  private startPause(): void {
    if (this.endsAt === null) {
      this.endsAt = Date.now() + this.left
      this.ticker = window.setInterval(() => this.tick(), 1000)
    } else {
      this.left = this.remaining()
      this.endsAt = null
      window.clearInterval(this.ticker)
    }
    this.render()
  }

  private tick(): void {
    if (this.remaining() > 0) { this.render(); return }
    const finished = this.mode
    if (finished === 'focus') this.done += 1
    this.reset(finished === 'focus' ? 'break' : 'focus')
    toast(finished === 'focus' ? 'Focus block done. Take a 5-minute break.' : 'Break over. Ready for the next focus block?', 'info')
  }

  private reset(mode: FocusMode): void {
    window.clearInterval(this.ticker)
    this.mode = mode
    this.endsAt = null
    this.left = FOCUS_MS[mode]
    this.render()
  }

  private render(): void {
    const left = this.remaining()
    const seconds = Math.ceil(left / 1000)
    this.time.textContent = `${String(Math.floor(seconds / 60)).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`
    this.caption.textContent = this.mode === 'focus' ? 'Focus' : 'Break'
    this.ring.set(1 - left / FOCUS_MS[this.mode])
    this.body.classList.toggle('running', this.endsAt !== null)
    this.body.classList.toggle('break', this.mode === 'break')
    this.toggle.textContent = this.endsAt !== null ? 'Pause' : left < FOCUS_MS[this.mode] ? 'Resume' : 'Start'
    this.count.textContent = this.done ? `${plural(this.done, 'focus block')} done this session` : 'Work in 25-minute blocks with 5-minute breaks.'
  }
}

class ActionsWidget extends Painted {
  protected key(): string { return 'static' }
  protected paint(): Node[] {
    const action = (label: string, svg: string, run: () => void): HTMLElement => h('button', { type: 'button', class: 'hw-action', onClick: run }, icon(svg), h('span', {}, label))
    return [h('div', { class: 'hw-actions' },
      action('New session', ICONS.plus, () => openQuickPick()),
      action('Resume', ICONS.terminal, () => openResumePicker()),
      action('Board', ICONS.navBrief, () => showView('brief')),
      action('Work', ICONS.navWork, () => showView('work')),
      action('Files', ICONS.folder, () => showView('files')),
      action('Commands', ICONS.navViews, () => openPalette()))]
  }
}

export const WIDGET_FACTORY: Record<Exclude<WidgetId, BoardWidgetId>, () => HomeWidgetView> = {
  brief: () => new BriefWidget(),
  summary: () => new SummaryWidget(),
  week: () => new WeekWidget(),
  focus: () => new FocusWidget(),
  needs: () => new NeedsWidget(),
  sessions: () => new SessionsWidget(),
  projects: () => new ProjectsWidget(),
  todo: () => new TodoWidget(),
  recap: () => new RecapWidget(),
  prs: () => new PrsWidget(),
  usage: () => new UsageWidget(),
  scheduled: () => new ScheduledWidget(),
  resume: () => new ResumeWidget(),
  actions: () => new ActionsWidget(),
  ports: () => new PortsWidget()
}
