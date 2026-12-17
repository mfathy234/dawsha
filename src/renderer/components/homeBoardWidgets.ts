import { agentLabel, AGENTS } from '../../shared/agents'
import { agentLimits, recordLimits, type AgentLimitStore, type KnownLimits } from '../../shared/agentLimits'
import { PALETTE_COLOURS } from '../../shared/companion'
import { isBestCheerDay, pipStreak, pipToday } from '../../shared/companionStats'
import {
  axisLabels, axisPercent, dayAxis, dayBarState, DAY_STATE_LABEL, dayFooter, footerText, layoutLanes, leadWindow, pipLine, prSteps, resetText, tokenHours,
  type DayPlan, type DaySession, type PrStepState
} from '../../shared/homeBoard'
import type { BoardWidgetId } from '../../shared/homeLayout'
import { formatSpan } from '../../shared/homeStats'
import { scheduleNextRun } from '../../shared/schedules'
import { countSessionStates } from '../../shared/sessionState'
import type { AgentKind } from '../../shared/types'
import { formatTokens, formatUsd, type UsageReport } from '../../shared/usage'
import { visibleLimitAgents } from '../../shared/visibleAgents'
import type { WorkRecapData } from '../../shared/workRecap'
import { focusPane, openPalette, openSettings, showView } from '../actions'
import { api } from '../api'
import { artFor, renderAccessory, renderPuppy } from '../companionArt'
import { derivePanes, primaryTab } from '../derive'
import { h } from '../dom'
import { openMenu } from '../http/menus'
import { inboxItems } from '../inbox'
import { mergeWhenGreenOn, openPullRequest, toggleMergeWhenGreen } from '../prWatch'
import { store, type AppState } from '../state'
import { agentMark } from './agentMark'
import { columnChart } from './homeCharts'
import './homeBoard.css'
import { companionMood, petCompanion, setCompanionNest } from './companion'
import { empty, failed, loading, paneState, Painted, Poll, Polled, projectName, recapPoll, todayStart, type HomeWidgetView } from './homeWidgets'

const limitsPoll = new Poll<KnownLimits>(() => api.knownLimits(), 60_000)
const tokensPoll = new Poll<UsageReport>(() => api.usageReport('today'), 2 * 60_000)

/** A round status chip: fixed height, centred text. */
const chip = (text: string, tone = ''): HTMLElement => h('span', { class: `chip${tone ? ` ${tone}` : ''}` }, text)

const pad = (n: number): string => String(n).padStart(2, '0')
const clock = (at: number): string => `${pad(new Date(at).getHours())}:${pad(new Date(at).getMinutes())}`

function greeting(now: number): string {
  const hour = new Date(now).getHours()
  return hour < 5 ? 'Working late' : hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening'
}

let limitStore: AgentLimitStore = {}

/** Everything known about each agent's limits: what main read, folded with what the open sessions report. */
function limitsNow(state: AppState): AgentLimitStore {
  const known = limitsPoll.data
  const observations = [
    ...(known?.claude ? [{ agent: 'claude' as const, windows: known.claude.windows, at: known.claude.at }] : []),
    ...(known?.codex ? [{ agent: 'codex' as const, windows: known.codex.windows, at: known.codex.at }] : []),
    ...(known?.agy ? [{ agent: 'agy' as const, windows: known.agy.windows, at: known.agy.at }] : []),
    ...derivePanes(state).map(view => ({ agent: view.agent, windows: view.info.limits, at: view.info.limitsAt ?? state.now }))
  ]
  limitStore = recordLimits(limitStore, observations)
  return limitStore
}

/** Installed agents, plus any with a reading; the same rule as the top bar's limits list. */
function shownAgents(state: AppState, store2: AgentLimitStore): AgentKind[] {
  const withData = AGENTS.filter(agent => (store2[agent]?.windows.length ?? 0) > 0)
  return visibleLimitAgents({ report: state.agents.report?.tools ?? null, withData, signedIn: [], focused: null })
}

const limitsKey = (state: AppState): string => JSON.stringify([AGENTS.map(agent => limitsNow(state)[agent]), state.agents.report?.tools.map(tool => [tool.agent, tool.present]), Math.floor(state.now / 60_000)])

/** The live and finished sessions of today as bars. */
function todaySessions(state: AppState, recap: WorkRecapData | null): DaySession[] {
  const views = derivePanes(state).filter(view => view.agent !== 'shell')
  const live = new Map(views.flatMap(view => { const id = primaryTab(view.pane).sessionId; return id ? [[id, view] as const] : [] }))
  const start = todayStart(state.now)
  const sessions: DaySession[] = []
  for (const item of recap?.report.items ?? []) {
    const view = item.session ? live.get(item.session.id) : undefined
    if (item.endedAt < start) continue
    if (view) continue
    sessions.push({ id: item.id, agent: item.agent, title: item.title, state: 'done', start: Math.max(start, item.startedAt), end: Math.max(item.endedAt, item.startedAt + 5 * 60_000) })
  }
  for (const view of views) {
    const tab = primaryTab(view.pane)
    const state2 = dayBarState(paneState(view))
    const begin = Math.max(start, tab.startedAt)
    const item = recap?.report.items.find(candidate => candidate.session?.id === tab.sessionId)
    const first = item ? Math.max(start, Math.min(item.startedAt, tab.startedAt)) : begin
    sessions.push({ id: view.pane.id, agent: view.agent as AgentKind, title: view.title, state: state2, start: first, end: Math.max(state.now, first + 5 * 60_000), paneId: view.pane.id })
  }
  return sessions
}

const stateChipTone = (state: DaySession['state']): string => state === 'working' ? 'accent' : state === 'needs' ? 'needs' : state === 'done' ? 'ok' : 'muted'

const plansToday = (state: AppState): DayPlan[] => state.settings.scheduledRuns
  .flatMap(run => { const at = scheduleNextRun(run, state.now); return at === null ? [] : [{ id: run.id, title: run.name, at }] })
  .filter(plan => plan.at - state.now < 36 * 3_600_000)

class WelcomeWidget extends Polled<WorkRecapData> {
  constructor() { super(recapPoll, limitsPoll as Poll<unknown>) }
  protected key(state: AppState): string {
    return JSON.stringify([derivePanes(state).map(view => [view.pane.id, view.title, paneState(view)]), this.poll.data?.report.items.map(item => item.id), limitsKey(state),
      state.settings.scheduledRuns.map(run => run.id), Object.values(state.prWatch).map(pr => pr.phase), Math.floor(state.now / 60_000), state.settings.companion.palette])
  }
  protected paint(state: AppState): Node[] {
    const views = derivePanes(state).filter(view => view.agent !== 'shell')
    const counts = countSessionStates(views.map(paneState))
    const sessions = todaySessions(state, this.poll.data)
    const doneCount = sessions.filter(item => item.state === 'done').length
    const merged = Object.values(state.prWatch).filter(pr => pr.phase === 'merged').length
    const needs = inboxItems(state).find(item => item.state === 'needs')
    const limits = limitsNow(state)
    const shown = shownAgents(state, limits)
    const leads = shown.flatMap(agent => { const window = leadWindow(agentLimits(limits, agent, state.now).windows, state.now); return window ? [{ agent, window }] : [] })
    const top = leads.reduce<(typeof leads)[number] | null>((best, item) => best === null || item.window.percent > best.window.percent ? item : best, null)
    const next = state.settings.scheduledRuns.map(run => ({ run, at: scheduleNextRun(run, state.now) })).filter((entry): entry is { run: typeof entry.run; at: number } => entry.at !== null).sort((a, b) => a.at - b.at)[0]
    const live = counts.working + counts.needs > 0 ? `${counts.working} working${counts.needs ? ` · ${counts.needs} needs you` : ''}` : views.length ? `${views.length} open` : 'All quiet'
    const stat = h('div', { class: 'hb-stat' },
      h('div', { class: 'hb-stat-main' },
        h('div', { class: 'hb-big' }, String(doneCount), h('small', {}, ` / ${sessions.length} done today`)),
        h('div', { class: 'hb-stat-sub' }, `${sessions.length} session${sessions.length === 1 ? '' : 's'}${merged ? ` · ${merged} PR${merged === 1 ? '' : 's'} merged` : ''}`)),
      h('div', { class: 'hb-stat-limits' },
        top ? h('div', { class: 'stripe-bar hb-stripe', role: 'img', 'aria-label': `${agentLabel(top.agent)} ${top.window.label} ${Math.round(top.window.percent)}% used` }, h('i', { style: `width:${Math.min(100, Math.max(0, top.window.percent))}%` }))
          : h('div', { class: 'hb-stripe hb-stripe-empty', role: 'img', 'aria-label': 'No limits reported' }),
        h('div', { class: 'hb-facts' },
          ...leads.map(({ agent, window }) => h('span', {}, `${agentLabel(agent)} ${window.label}`, h('b', {}, `${Math.round(window.percent)}%${window.resetsAt ? ` · resets ${resetText(window.resetsAt, state.now)}` : ''}`))),
          next ? h('span', {}, 'Next run', h('b', {}, `${next.run.name} · ${new Date(next.at).toDateString() === new Date(state.now).toDateString() ? clock(next.at) : new Date(next.at).toLocaleDateString([], { weekday: 'short' })}`)) : null,
          leads.length === 0 && !next ? h('span', {}, 'No limits reported yet') : null)))
    return [h('div', { class: 'hb-welcome' },
      h('div', { class: 'hb-row' },
        h('h2', { class: 'hb-hello' }, greeting(state.now)),
        h('span', { class: `chip on-dark${counts.needs ? ' needs' : ''}` }, h('span', { class: `hb-dot${counts.needs ? ' needs' : counts.working ? ' work' : ''}`, 'aria-hidden': 'true' }), live),
        h('button', { type: 'button', class: 'hb-search', onClick: () => openPalette() }, h('span', {}, 'Search sessions, files, commands'), h('kbd', {}, 'Ctrl K'))),
      stat,
      h('div', { class: 'hb-row hb-bottom' },
        ...(needs
          ? [h('span', { class: 'chip needs' }, h('span', { class: 'hb-dot needs', 'aria-hidden': 'true' }), `Needs you: ${needs.view.project?.name ?? needs.view.title} · ${(needs.question || needs.line).slice(0, 60)}`),
            h('button', { type: 'button', class: 'hb-go', onClick: () => focusPane(needs.paneId) }, 'Go there')]
          : [h('span', { class: 'chip on-dark' }, 'Nothing needs you right now')])),
      h('div', { class: 'hb-peek', 'aria-hidden': 'true', innerHTML: renderPuppy(artFor({ mood: counts.needs ? 'waiting' : counts.working ? 'working' : 'idle', yawning: false, happy: false, confused: false, barking: false, waving: null })) }))]
  }
  override update(state: AppState, visible: boolean): void {
    if (visible) for (const [name, value] of Object.entries(petVars(state))) this.body.style.setProperty(name, value)
    super.update(state, visible)
  }
}

function petVars(state: AppState): Record<string, string> {
  const [body, shade, accent, ink, cheek] = PALETTE_COLOURS[state.settings.companion.palette]
  return { '--pet-body': body, '--pet-shade': shade, '--pet-accent': accent, '--pet-ink': ink, '--pet-cheek': cheek, '--pet-acc': '#fbbf24' }
}

class LimitsWidget extends Polled<KnownLimits> {
  constructor() { super(limitsPoll) }
  protected key(state: AppState): string { return limitsKey(state) }
  protected paint(state: AppState): Node[] {
    const limits = limitsNow(state)
    const agents = shownAgents(state, limits)
    if (agents.length === 0) return [this.poll.data || this.poll.failed ? empty('No agents are installed.') : loading('Reading limits')]
    return [h('div', { class: 'hb-limits' }, ...agents.map(agent => {
      const entry = agentLimits(limits, agent, state.now)
      const window = leadWindow(entry.windows, state.now)
      const percent = window ? Math.min(100, Math.max(0, Math.round(window.percent))) : 0
      return h('article', { class: 'hb-card hb-limit', 'data-agent': agent },
        h('div', { class: 'hb-card-head' }, agentMark(agent), h('strong', {}, agentLabel(agent)), window ? chip(window.label, agent === 'claude' ? 'accent' : '') : null, entry.state === 'stale' ? chip('stale', 'muted') : null),
        ...(window
          ? [h('div', { class: 'hb-metric' }, `${percent}%`, h('small', {}, ` used${window.resetsAt ? ` · ${resetText(window.resetsAt, state.now)}` : ''}`)),
            h('div', { class: 'stripe-bar', role: 'img', 'aria-label': `${agentLabel(agent)} ${window.label}: ${percent}% used` }, h('i', { style: `width:${percent}%` }))]
          : [h('div', { class: 'hb-metric muted' }, 'No reading', h('small', {}, ' yet')), h('div', { class: 'stripe-bar' }, h('i', { style: 'width:0%' }))]))
    }))]
  }
}

class DayWidget extends Polled<WorkRecapData> {
  private filter: AgentKind | 'all' = 'all'
  private readonly filterChip = h('button', { type: 'button', class: 'chip hb-filter', 'aria-haspopup': 'menu', onClick: () => this.menu() }) as HTMLButtonElement
  private readonly dateChip = h('span', { class: 'chip' })
  constructor() {
    super(recapPoll)
    this.tools = [this.dateChip, this.filterChip]
    this.syncChips(Date.now())
  }
  private syncChips(now: number): void {
    this.dateChip.textContent = `${new Date(now).toLocaleDateString([], { weekday: 'short', day: 'numeric' })} · Today`
    this.filterChip.textContent = `${this.filter === 'all' ? 'All agents' : agentLabel(this.filter)} ▾`
  }
  private menu(): void {
    const options: ('all' | AgentKind)[] = ['all', ...AGENTS]
    openMenu(this.filterChip, options.map(value => ({ id: `home-day-${value}`, label: value === 'all' ? 'All agents' : agentLabel(value), tick: this.filter === value, onSelect: () => { this.filter = value; this.syncChips(Date.now()); this.stale() } })), 180)
  }
  protected key(state: AppState): string {
    return JSON.stringify([todaySessions(state, this.poll.data).map(item => [item.id, item.state, item.start, Math.floor(item.end / 60_000)]), this.filter, plansToday(state), this.poll.failed, !!this.poll.data, Math.floor(state.now / 60_000)])
  }
  protected paint(state: AppState): Node[] {
    this.syncChips(state.now)
    const all = todaySessions(state, this.poll.data).filter(item => this.filter === 'all' || item.agent === this.filter)
    if (all.length === 0 && !this.poll.data && !this.poll.failed) return [loading('Reading today’s sessions')]
    const dayStart = todayStart(state.now)
    if (all.length === 0) return [empty(this.filter === 'all' ? 'No sessions yet today.' : `No ${agentLabel(this.filter)} sessions today.`)]
    const axis = dayAxis(all, state.now, dayStart)
    const plans = plansToday(state)
    const { lanes, hidden } = layoutLanes(all, plans, axis, dayStart)
    const nowAt = axisPercent(state.now, dayStart, axis)
    const footer = dayFooter(all, state.now)
    const waiting = all.filter(item => item.state === 'needs')
    const [count, active, wait] = footerText(footer)
    return [h('div', { class: 'hb-day' },
      h('div', { class: 'hb-day-row' }, h('span', { class: 'hb-day-name' }),
        h('div', { class: 'hb-hours', 'aria-hidden': 'true' }, ...axisLabels(axis, state.now, dayStart).map(label => h('span', { class: label.now ? 'now' : '', style: `inset-inline-start:${label.percent.toFixed(2)}%` }, label.text)))),
      h('div', { class: 'hb-lanes' }, ...lanes.map(lane => {
        const lead = lane.bars[0]?.session
        return h('div', { class: 'hb-day-row' },
          lead ? h('button', { type: 'button', class: 'hb-day-name', title: lead.title, onClick: () => lead.paneId ? focusPane(lead.paneId) : showView('work') }, agentMark(lead.agent), h('span', { class: 'hb-ttl', dir: 'auto' }, lane.bars.length > 1 ? `${lead.title} +${lane.bars.length - 1}` : lead.title)) : h('span', { class: 'hb-day-name' }),
          h('div', { class: 'hb-track' },
            h('i', { class: 'hb-now', style: `inset-inline-start:${nowAt.toFixed(2)}%` }),
            ...lane.bars.map(bar => {
              const session = bar.session
              const span = Math.max(0, Math.min(session.end, state.now) - session.start)
              const fact = session.state === 'needs' ? DAY_STATE_LABEL.needs : `${DAY_STATE_LABEL[session.state]} · ${formatSpan(span)}`
              const label = `${session.title}: ${fact}`
              return h(session.paneId ? 'button' : 'div', { type: session.paneId ? 'button' : undefined, class: `hb-bar st-${session.state}`, title: label, 'aria-label': label,
                style: `inset-inline-start:${bar.left.toFixed(2)}%;width:${bar.width.toFixed(2)}%`, onClick: session.paneId ? () => focusPane(session.paneId as string) : undefined },
              chip(fact, stateChipTone(session.state)))
            }),
            ...lane.plans.map(({ plan, left, edge }) => h('span', { class: `hb-bar st-plan${edge ? ' edge' : ''}`, title: `${plan.title} at ${clock(plan.at)}`, style: edge ? 'inset-inline-end:2px' : `inset-inline-start:${left.toFixed(2)}%` }, `${clock(plan.at)}${edge ? ' →' : ''}`))))
      })),
      h('div', { class: 'hb-foot' },
        h('span', { class: 'hb-foot-facts' }, h('span', {}, count), h('span', {}, active), h('span', {}, `${wait}${waiting.length ? ' · ' + waiting.length + ' needs you' : ''}`), hidden ? h('span', {}, `+${hidden} more`) : null),
        h('span', { class: 'hb-legend' }, ...(['done', 'working', 'needs', 'idle'] as const).map(key => h('span', { class: 'hb-lg' }, h('i', { class: `d-${key}` }), key === 'needs' ? 'Needs you' : key[0].toUpperCase() + key.slice(1))))))]
  }
}

class PullRequestWidget extends Painted {
  private readonly number = h('span', { class: 'chip', hidden: true })
  constructor() { super(); this.tools = [this.number] }
  private pick(state: AppState): { paneId: string; pr: AppState['prWatch'][string] } | null {
    const rank: Record<string, number> = { ready: 0, failed: 1, conflicts: 2, running: 3, waiting: 4, draft: 5 }
    const open = Object.entries(state.prWatch).filter(([, pr]) => pr.state === 'OPEN' && pr.phase !== 'link').sort(([, a], [, b]) => (rank[a.phase] ?? 9) - (rank[b.phase] ?? 9))
    return open[0] ? { paneId: open[0][0], pr: open[0][1] } : null
  }
  protected key(state: AppState): string {
    const found = this.pick(state)
    return JSON.stringify([found?.paneId, found?.pr, found ? mergeWhenGreenOn(found.paneId) : null])
  }
  protected paint(state: AppState): Node[] {
    const found = this.pick(state)
    this.number.hidden = !found
    if (!found) return [empty('No open pull request from your sessions.')]
    const { paneId, pr } = found
    this.number.textContent = `#${pr.number}`
    const steps = prSteps(pr)
    const total = pr.passed + pr.failedCount + pr.pending
    const view = derivePanes(state).find(candidate => candidate.pane.id === paneId)
    const stepClass = (value: PrStepState): string => value === 'ok' ? 'ok' : value === 'active' ? 'ac' : value === 'fail' ? 'fail' : ''
    const green = mergeWhenGreenOn(paneId)
    return [h('div', { class: 'hb-pr' },
      h('div', { class: 'hb-pr-box' },
        h('strong', { dir: 'auto' }, pr.title),
        h('div', { class: 'hb-sub' }, `${view?.project?.name ?? projectName(view?.project?.id ?? '')} · ${total > 0 ? `${pr.passed} of ${total} checks passed` : 'no checks'}${pr.failedCount ? ` · ${pr.failedCount} failed` : ''}`),
        h('div', { class: 'hb-steps', role: 'img', 'aria-label': `Checks ${steps.checks}, review ${steps.review}, merge ${steps.merge}` }, ...[steps.checks, steps.review, steps.merge].map(value => h('span', { class: stepClass(value) }))),
        h('div', { class: 'hb-step-names' }, h('span', {}, 'Checks'), h('span', {}, 'Review'), h('span', {}, 'Merge'))),
      h('div', { class: 'hb-actions' },
        h('button', { type: 'button', class: 'btn small', onClick: () => openPullRequest(paneId) }, 'Open'),
        h('button', { type: 'button', class: `btn small${green ? ' primary' : ''}`, 'aria-pressed': String(green), onClick: () => { void toggleMergeWhenGreen(paneId).then(() => this.stale()) } }, 'Merge when green')))]
  }
}

class UpNextWidget extends Painted {
  private readonly count = h('span', { class: 'chip' })
  constructor() { super(); this.tools = [this.count] }
  protected key(state: AppState): string {
    return JSON.stringify([state.settings.scheduledRuns.map(run => [run.id, run.name, scheduleNextRun(run, state.now)]), limitsKey(state)])
  }
  protected paint(state: AppState): Node[] {
    const limits = limitsNow(state)
    const slots = [
      ...state.settings.scheduledRuns.flatMap(run => { const at = scheduleNextRun(run, state.now); return at === null ? [] : [{ at, title: run.name, sub: `${projectName(run.projectId)} · ${agentLabel(run.agent)}` }] }),
      ...shownAgents(state, limits).flatMap(agent => agentLimits(limits, agent, state.now).windows.filter(window => window.resetsAt !== null && window.resetsAt > state.now).map(window => ({ at: window.resetsAt as number, title: `${agentLabel(agent)} resets`, sub: `${window.label} limit` })))
    ].sort((a, b) => a.at - b.at)
    this.count.textContent = slots.length ? `${slots.length} ahead` : 'Nothing queued'
    this.count.className = `chip${slots.length ? ' ok' : ' muted'}`
    if (slots.length === 0) return [empty('No scheduled runs or limit resets.')]
    const today = new Date(state.now).toDateString()
    return [h('div', { class: 'hb-slots' }, ...slots.slice(0, 2).map((slot, index) => h('div', { class: `hb-slot${index === 0 ? ' first' : ''}` },
      h('div', { class: 'hb-slot-time' }, h('b', {}, new Date(slot.at).toDateString() === today ? clock(slot.at) : new Date(slot.at).toLocaleDateString([], { weekday: 'short' })), index === 0 ? chip('Next', 'ok') : null),
      h('div', { class: 'hb-slot-title' }, slot.title), h('div', { class: 'hb-sub' }, slot.sub))))]
  }
}

const MOOD_CHIP = { idle: 'Resting', working: 'Watching', waiting: 'Calling you', done: 'Cheering', sleeping: 'Napping', held: 'Held', focused: 'Focused' } as const

class PipWidget extends Painted {
  private readonly content2 = h('div', { class: 'hb-pip-content' })
  private readonly perch = h('div', { class: 'hb-perch', 'aria-hidden': 'true' })
  private observer: ResizeObserver | null = null
  private scroller: HTMLElement | null = null
  private watching = false
  private readonly onScroll = (): void => this.sync()
  constructor() {
    super()
    this.content = this.content2
    this.body.classList.add('hb-pip-body')
    this.body.append(this.content2, this.perch)
  }
  protected key(state: AppState): string {
    const views = derivePanes(state).filter(view => view.agent !== 'shell')
    return JSON.stringify([views.map(view => [view.pane.id, view.title, paneState(view)]), companionMood(), state.settings.companion, Math.floor(state.now / 60_000)])
  }
  protected paint(state: AppState): Node[] {
    const settings = state.settings.companion
    const views = derivePanes(state).filter(view => view.agent !== 'shell')
    const states = views.map(view => ({ view, state: paneState(view) }))
    const pick = (wanted: string): { title: string; paneId: string }[] => states.filter(item => item.state === wanted).map(item => ({ title: item.view.title, paneId: item.view.pane.id }))
    const line = pipLine({ needs: pick('needs'), working: pick('working'), done: pick('done'), total: views.length })
    const mood = companionMood() ?? (pick('needs').length ? 'waiting' : pick('working').length ? 'working' : 'idle')
    const counts = countSessionStates(states.map(item => item.state))
    const today = pipToday(settings.stats, state.now)
    const streak = pipStreak(settings.stats, state.now)
    for (const [name, value] of Object.entries(petVars(state))) this.body.style.setProperty(name, value)
    const art = h('button', { type: 'button', class: 'hb-pip-art', 'aria-label': 'Pet Pip', title: 'Pet Pip', onClick: () => { petCompanion(); this.stale() } }) as HTMLButtonElement
    art.innerHTML = renderPuppy(artFor({ mood, yawning: false, happy: false, confused: false, barking: false, waving: null }))
    const worn = h('span', { class: 'hb-pip-acc', 'aria-hidden': 'true' })
    worn.innerHTML = renderAccessory(settings.accessory)
    art.append(worn)
    const tile = (label: string, value: string): HTMLElement => h('div', { class: 'hb-tile' }, label, h('b', {}, value))
    return [
      h('div', { class: 'hb-pip-head' }, h('span', { class: 'hb-pip-heart', 'aria-hidden': 'true' }, '♥'), h('strong', {}, 'Pip'),
        chip(`${MOOD_CHIP[mood]}${counts.working ? ` · ${counts.working} agent${counts.working === 1 ? '' : 's'} working` : ''}`, 'on-dark')),
      h('div', { class: 'hb-pip-label' }, 'Sessions Pip cheered today'),
      h('div', { class: 'hb-big' }, String(today.cheers), isBestCheerDay(settings.stats, state.now) ? h('small', {}, ' · best day this week') : null),
      h('div', { class: 'hb-tiles' }, tile('Pets', String(today.pets)), tile('Naps', String(today.naps)), tile('Streak', streak === 1 ? '1 day' : `${streak} days`)),
      h('div', { class: 'hb-pip-foot' }, `${settings.palette[0].toUpperCase()}${settings.palette.slice(1)}${settings.accessory === 'none' ? '' : ` · ${settings.accessory.replace('-', ' ')}`} · `, h('button', { type: 'button', class: 'hb-link', onClick: () => openSettings('appearance') }, 'Customize Pip')),
      h('button', { type: 'button', class: `hb-say${line.paneId ? '' : ' plain'}`, disabled: line.paneId === null, onClick: () => { if (line.paneId) focusPane(line.paneId) } }, line.text),
      art]
  }
  override update(state: AppState, visible: boolean): void {
    super.update(state, visible)
    this.watch(visible && state.settings.companion.enabled)
    this.perch.hidden = !state.settings.companion.enabled
  }
  private watch(on: boolean): void {
    if (on === this.watching) return
    this.watching = on
    if (on) {
      this.scroller = this.body.closest<HTMLElement>('.home-view')
      this.scroller?.addEventListener('scroll', this.onScroll, { passive: true })
      this.observer = new ResizeObserver(() => this.sync())
      this.observer.observe(this.perch)
      window.addEventListener('resize', this.onScroll)
      requestAnimationFrame(() => this.sync())
    } else {
      this.scroller?.removeEventListener('scroll', this.onScroll)
      window.removeEventListener('resize', this.onScroll)
      this.observer?.disconnect()
      this.observer = null
      setCompanionNest(null)
    }
  }
  private sync(): void {
    if (!this.watching) return
    const rect = this.perch.getBoundingClientRect()
    const view = this.scroller?.getBoundingClientRect()
    const visible = rect.width > 0 && (!view || (rect.bottom > view.top + 20 && rect.top < view.bottom))
    setCompanionNest(visible ? { left: rect.left, top: rect.top, width: rect.width, height: rect.height } : null)
  }
}

class TokensWidget extends Polled<UsageReport> {
  constructor() { super(tokensPoll) }
  protected key(state: AppState): string { return JSON.stringify([this.poll.data?.generatedAt, this.poll.failed, new Date(state.now).getHours()]) }
  protected paint(state: AppState): Node[] {
    const report = this.poll.data
    if (!report) return this.poll.failed ? failed('Could not read usage.', () => void tokensPoll.refresh()) : [loading('Reading usage')]
    const perHour = report.buckets.map(bucket => Object.values(bucket.perAgent).reduce((sum, part) => sum + part.tokens, 0))
    const total = perHour.reduce((sum, value) => sum + value, 0)
    const nowHour = new Date(state.now).getHours()
    if (total === 0) return [empty('No tokens used yet today.')]
    const cost = report.hasCost ? report.byAgent.reduce((sum, agent) => sum + (agent.costUsd ?? 0), 0) : null
    const hours = tokenHours(perHour, nowHour)
    const peak = hours.reduce((best, item) => item.tokens > best.tokens ? item : best, hours[0])
    return [h('div', { class: 'hb-tokens' },
      h('div', { class: 'hb-tokens-top' }, h('span', { class: 'hb-metric' }, formatTokens(total)), cost !== null ? h('span', { class: 'hb-sub' }, `${formatUsd(cost)} · peak ${pad(peak.hour)}:00`) : h('span', { class: 'hb-sub' }, `peak ${pad(peak.hour)}:00`)),
      columnChart(hours.map(item => ({ value: item.tokens, label: item.hour % 3 === 0 || item.now ? pad(item.hour) : '', title: `${pad(item.hour)}:00: ${formatTokens(item.tokens)} tokens` })),
        { highlight: hours.findIndex(item => item.now), height: 120, ariaLabel: `Tokens by hour today, ${formatTokens(total)} in all` }))]
  }
}

export const BOARD_FACTORY: Record<BoardWidgetId, () => HomeWidgetView> = {
  welcome: () => new WelcomeWidget(),
  limits: () => new LimitsWidget(),
  day: () => new DayWidget(),
  pr: () => new PullRequestWidget(),
  upnext: () => new UpNextWidget(),
  pip: () => new PipWidget(),
  tokens: () => new TokensWidget()
}

