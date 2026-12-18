/** The numbers behind the Board's widgets on Home. Pure, so they are tested without a window. */
import { formatSpan } from './homeStats'
import type { SessionState } from './sessionState'
import type { AgentKind, RateLimitWindow } from './types'

const HOUR = 3_600_000
/** Percent of the track a bar needs to hold its chip. */
const MIN_BAR = 14

export type DayBarState = 'done' | 'working' | 'needs' | 'idle'

export interface DaySession {
  id: string
  agent: AgentKind
  title: string
  state: DayBarState
  start: number
  end: number
  /** Extra fact for the chip, such as "2 PRs". */
  fact?: string
  /** The open pane, when the session is live. */
  paneId?: string
}

export interface DayPlan { id: string; title: string; at: number }

/** Hours the axis covers, whole hours of the local day. */
export interface DayAxis { from: number; to: number }

export const DAY_STATE_LABEL: Readonly<Record<DayBarState, string>> = { done: 'done', working: 'working', needs: 'needs you', idle: 'idle' }

export const dayBarState = (state: SessionState): DayBarState => state === 'needs' ? 'needs' : state === 'working' ? 'working' : state === 'idle' ? 'idle' : 'done'

const hourOf = (at: number): number => { const date = new Date(at); return date.getHours() + date.getMinutes() / 60 }

/** 08 to 22 by default; wider when a session started earlier or runs later, and always past now. */
export function dayAxis(sessions: readonly DaySession[], now: number, dayStart: number): DayAxis {
  const starts = sessions.map(item => Math.max(0, (item.start - dayStart) / HOUR))
  const ends = sessions.map(item => Math.min(24, (item.end - dayStart) / HOUR))
  const from = Math.max(0, Math.min(8, ...starts.map(Math.floor)))
  const to = Math.min(24, Math.max(22, Math.ceil(hourOf(now)) + 1, ...ends.map(Math.ceil)))
  return { from, to: to - from < 6 ? from + 6 : to }
}

/** Position in percent along the axis, kept inside 0 to 100. */
export function axisPercent(at: number, dayStart: number, axis: DayAxis): number {
  const hours = (at - dayStart) / HOUR
  return Math.max(0, Math.min(100, ((hours - axis.from) / (axis.to - axis.from)) * 100))
}

export interface AxisLabel { percent: number; text: string; now: boolean }

const pad = (n: number): string => String(n).padStart(2, '0')

/** Hour chips every 2 to 4 hours, and the now chip with the exact time; hour chips that would touch it are dropped. */
export function axisLabels(axis: DayAxis, now: number, dayStart: number): AxisLabel[] {
  const span = axis.to - axis.from
  const step = span > 14 ? 4 : 2
  const labels: AxisLabel[] = []
  for (let hour = axis.from; hour <= axis.to; hour += step) labels.push({ percent: ((hour - axis.from) / span) * 100, text: pad(hour % 24), now: false })
  const clock = new Date(now)
  const nowPercent = axisPercent(now, dayStart, axis)
  const apart = labels.filter(label => Math.abs(label.percent - nowPercent) > 9)
  return [...apart, { percent: nowPercent, text: `${pad(clock.getHours())}:${pad(clock.getMinutes())}`, now: true }].sort((a, b) => a.percent - b.percent)
}

export interface LaneBar { session: DaySession; left: number; width: number }
export interface LanePlan { plan: DayPlan; left: number; edge: boolean }
export interface Lane { bars: LaneBar[]; plans: LanePlan[] }

/** Sessions that do not overlap in time share a lane, so a quiet day takes few rows. */
export function layoutLanes(sessions: readonly DaySession[], plans: readonly DayPlan[], axis: DayAxis, dayStart: number, maxLanes = 5): { lanes: Lane[]; hidden: number } {
  const sorted = [...sessions].sort((a, b) => a.start - b.start)
  const lanes: Lane[] = []
  const ends: number[] = []
  let hidden = 0
  for (const session of sorted) {
    const from = axisPercent(session.start, dayStart, axis)
    // A bar is at least as wide as its chip, and never runs past the end of the track.
    const width = Math.min(100, Math.max(axisPercent(session.end, dayStart, axis) - from, MIN_BAR))
    const left = Math.min(from, 100 - width)
    const right = left + width
    const open = ends.findIndex(end => end + 1 <= left)
    const index = open >= 0 ? open : ends.length
    if (index >= maxLanes) { hidden += 1; continue }
    lanes[index] ??= { bars: [], plans: [] }
    lanes[index].bars.push({ session, left, width })
    ends[index] = right
  }
  if (lanes.length === 0) lanes.push({ bars: [], plans: [] })
  const startOfAxis = dayStart + axis.from * HOUR
  const endOfAxis = dayStart + axis.to * HOUR
  for (const plan of [...plans].sort((a, b) => a.at - b.at)) {
    const edge = plan.at < startOfAxis || plan.at > endOfAxis
    const left = edge ? 100 : axisPercent(plan.at, dayStart, axis)
    const open = edge ? 0 : lanes.findIndex((lane, index) => lane.bars.every(bar => left + 8 <= bar.left || left >= bar.left + bar.width + 1) && (ends[index] ?? 0) <= left)
    lanes[open >= 0 ? open : 0].plans.push({ plan, left, edge })
  }
  return { lanes, hidden }
}

export interface DayFooter { sessions: number; activeMs: number; waiting: number }

export function dayFooter(sessions: readonly DaySession[], now: number): DayFooter {
  const ms = sessions.reduce((sum, item) => sum + Math.max(0, Math.min(item.end, now) - item.start), 0)
  return { sessions: sessions.length, activeMs: ms, waiting: sessions.filter(item => item.state === 'needs').length }
}

export const footerText = (footer: DayFooter): string[] => [
  `${footer.sessions} session${footer.sessions === 1 ? '' : 's'}`,
  `${formatSpan(footer.activeMs)} active`,
  `${footer.waiting} waiting`
]

export interface LimitFigure { label: string; percent: number; resetsAt: number | null }

/** The window a card leads with: the one closest to its cap that has not reset yet; the first when none are open. */
export function leadWindow(windows: readonly RateLimitWindow[], now: number): RateLimitWindow | null {
  const open = windows.filter(window => window.resetsAt === null || window.resetsAt > now)
  const pool = open.length > 0 ? open : windows
  return pool.reduce<RateLimitWindow | null>((best, window) => best === null || window.percent > best.percent ? window : best, null)
}

/** "22:40" today, "Mon" within a week, "in 6 days" further out. */
export function resetText(at: number | null, now: number): string {
  if (at === null) return ''
  if (at <= now) return 'reset'
  const date = new Date(at)
  const sameDay = new Date(now).toDateString() === date.toDateString()
  if (sameDay) return `${pad(date.getHours())}:${pad(date.getMinutes())}`
  const days = Math.round((at - now) / (24 * HOUR))
  return days <= 6 ? date.toLocaleDateString([], { weekday: 'short' }) : `in ${days} days`
}

export interface HourBar { hour: number; tokens: number; now: boolean }

/** Tokens per hour for today, from the first hour with any until the current one (at least a 6-hour span). */
export function tokenHours(perHour: readonly number[], nowHour: number): HourBar[] {
  const first = perHour.findIndex(tokens => tokens > 0)
  const from = Math.max(0, Math.min(first < 0 ? nowHour : first, nowHour - 5))
  const to = Math.min(23, Math.max(nowHour + 1, from + 5))
  return Array.from({ length: to - from + 1 }, (_, index) => ({ hour: from + index, tokens: perHour[from + index] ?? 0, now: from + index === nowHour }))
}

export type PrStepState = 'ok' | 'active' | 'todo' | 'fail'
export interface PrSteps { checks: PrStepState; review: PrStepState; merge: PrStepState }

export function prSteps(input: { state: 'OPEN' | 'CLOSED' | 'MERGED'; failedCount: number; pending: number; reviewDecision: string }): PrSteps {
  if (input.state === 'MERGED') return { checks: 'ok', review: 'ok', merge: 'ok' }
  const checks: PrStepState = input.failedCount > 0 ? 'fail' : input.pending > 0 ? 'active' : 'ok'
  const approved = input.reviewDecision === 'APPROVED'
  const review: PrStepState = checks !== 'ok' ? 'todo' : approved ? 'ok' : 'active'
  const merge: PrStepState = checks === 'ok' && (approved || input.reviewDecision === '') ? 'active' : 'todo'
  return { checks, review, merge }
}

export type PipLine = { text: string; paneId: string | null }

/** What Pip's speech bubble says about the sessions, and which session it links to. */
export function pipLine(input: { needs: { title: string; paneId: string }[]; working: { title: string; paneId: string }[]; done: { title: string; paneId: string }[]; total: number }): PipLine {
  const { needs, working, done } = input
  if (needs.length > 0) return { text: needs.length === 1 ? `${needs[0].title} needs you.` : `${needs[0].title} and ${needs.length - 1} more need you.`, paneId: needs[0].paneId }
  if (working.length > 0) return { text: working.length === 1 ? `${working[0].title} is moving along.` : `${working.length} agents are on it. I am watching.`, paneId: working[0].paneId }
  if (done.length > 0) return { text: done.length === 1 ? `${done[0].title} finished.` : `${done.length} sessions finished.`, paneId: done[0].paneId }
  return { text: input.total === 0 ? 'Nothing running. Nap time.' : 'All quiet. Start something?', paneId: null }
}
