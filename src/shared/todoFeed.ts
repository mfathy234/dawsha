/**
 * The to-do progress of every open Claude and Codex session, read in the main process from each session's log and
 * pushed to the page, so tabs, sidebar rows, Board cards and notifications all show the same numbers.
 */
import type { TodoEntry } from './chatCards'
import type { InventoryPlan } from './chatInventory'
import { currentStepText, planCountText } from './miniDetail'

export const TODO_FEED_IPC = { watch: 'todo:watch', changes: 'todo:changes' } as const

/** How often the main process looks at the watched logs. */
export const TODO_POLL_MS = 4000
/** Sessions watched at once; the inventory cache holds more than this, so the feed never pushes the Side panel's logs out. */
export const TODO_FEED_MAX = 32

export interface TodoFeedRequest {
  paneId: string
  agent: 'claude' | 'codex'
  sessionId: string
  folder: string
}

/** The step in progress: a key that stays the same while it runs, and the words to show for it. */
export interface RunningStep {
  key: string
  label: string
}

export interface TodoProgress {
  done: number
  total: number
  /** The step to name now: the one in progress in its present tense, else the first not yet done. Empty when all are done. */
  current: string
  running: RunningStep | null
  /** When the session's log last changed, in ms since the epoch; 0 when unknown. */
  logAt: number
  /** Every step in order, for the Plan tab when the session's chat isn't open. */
  steps: readonly TodoEntry[]
}

export interface TodoChange {
  paneId: string
  /** Null when the session has no list any more (or is no longer watched). */
  progress: TodoProgress | null
}

export interface TodoFeedApi {
  watch(requests: TodoFeedRequest[]): void
  onChanges(listener: (changes: TodoChange[]) => void): () => void
}

/** What a tab, row or card shows for one session's list. */
export interface TodoDisplay {
  done: number
  total: number
  /** 0 to 100. */
  percent: number
  current: string
  complete: boolean
}

export function todoProgress(plan: InventoryPlan, logAt: number): TodoProgress | null {
  const total = plan.steps.length
  if (total === 0) return null
  const done = plan.steps.filter((step) => step.status === 'completed').length
  const index = plan.steps.findIndex((step) => step.status === 'in_progress')
  const step = plan.steps[index]
  const running = step ? { key: `${index}:${step.text}`, label: step.active || step.text } : null
  const steps = plan.steps.map((entry): TodoEntry => ({ text: entry.text || entry.active || '', status: entry.status }))
  return { done, total, current: currentStepText(plan.steps), running, logAt, steps }
}

export const isAllDone = (progress: TodoProgress | null): boolean => progress !== null && progress.total > 0 && progress.done === progress.total

export function todoDisplay(progress: TodoProgress): TodoDisplay {
  return { done: progress.done, total: progress.total, percent: Math.round((progress.done / progress.total) * 100), current: progress.current, complete: isAllDone(progress) }
}

/** The chip's text: "3/7". */
export const todoChipText = (todo: Pick<TodoDisplay, 'done' | 'total'>): string => `${todo.done}/${todo.total}`

/** The chip's tooltip: "Running tests · 3 of 7 done", or "All 7 steps done". */
export function todoTooltip(todo: TodoDisplay): string {
  if (todo.complete) return todoDoneTitle(todo.total)
  return `${todo.current ? `${todo.current} · ` : ''}${planCountText(todo.done, todo.total)} done`
}

export const todoStepsWord = (total: number): string => `${total} step${total === 1 ? '' : 's'}`

export const todoDoneTitle = (total: number): string => `All ${todoStepsWord(total)} done`

export const todoStuckTitle = (label: string): string => `${label} looks stuck`

const sameSteps = (a: readonly TodoEntry[], b: readonly TodoEntry[]): boolean =>
  a.length === b.length && a.every((entry, index) => entry.text === b[index].text && entry.status === b[index].status)

const sameRunning = (a: RunningStep | null, b: RunningStep | null): boolean => a === b || (a !== null && b !== null && a.key === b.key && a.label === b.label)

export const sameProgress = (a: TodoProgress | null, b: TodoProgress | null): boolean =>
  a === b || (a !== null && b !== null && a.done === b.done && a.total === b.total && a.current === b.current && a.logAt === b.logAt && sameRunning(a.running, b.running) && sameSteps(a.steps, b.steps))

/**
 * The list the Plan tab shows: the open chat's, else the feed's. The chat only knows TodoWrite, while the feed also
 * follows TaskCreate and TaskUpdate, so a session using tasks still shows its plan.
 */
export const planTodos = (chat: readonly TodoEntry[], feed: TodoProgress | null): readonly TodoEntry[] => (chat.length > 0 ? chat : (feed?.steps ?? []))

/** What changed between two reads, by pane. A pane that is gone, or has no list now, is reported with a null progress. */
export function diffTodoFeed(previous: ReadonlyMap<string, TodoProgress | null>, next: ReadonlyMap<string, TodoProgress | null>): TodoChange[] {
  const changes: TodoChange[] = []
  for (const [paneId, progress] of next) {
    if (!previous.has(paneId) || !sameProgress(previous.get(paneId) ?? null, progress)) changes.push({ paneId, progress })
  }
  for (const [paneId, progress] of previous) {
    if (!next.has(paneId) && progress !== null) changes.push({ paneId, progress: null })
  }
  return changes
}

/** Applies pushed changes to what the page holds, without touching the old map. */
export function applyTodoChanges(held: ReadonlyMap<string, TodoProgress>, changes: readonly TodoChange[]): ReadonlyMap<string, TodoProgress> {
  const next = new Map(held)
  for (const { paneId, progress } of changes) {
    if (progress) next.set(paneId, progress)
    else next.delete(paneId)
  }
  return next
}
