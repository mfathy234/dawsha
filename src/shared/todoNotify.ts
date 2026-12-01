/**
 * When a to-do list needs a notification: the moment its last step is done, and once per step that has run for a
 * long time while the session's log stayed silent. Pure, so the page only supplies the clock and the settings.
 */
import { isAllDone, todoDoneTitle, todoStuckTitle, type TodoProgress } from './todoFeed'

/** A step in progress for this long with no log activity looks stuck. */
export const TODO_STALL_MS = 10 * 60_000

export interface TodoWatch {
  allDone: boolean
  /** The key of the step already reported as stuck; kept until another step runs, so one step is reported once. */
  stalledKey: string
}

export type TodoEvent = { kind: 'done'; total: number; title: string } | { kind: 'stuck'; label: string; title: string }

export interface TodoWatchInput {
  now: number
  /** False while the session waits for you or has exited: its silence is not a stall. */
  canStall: boolean
  stallMs?: number
}

export interface TodoWatchStep {
  watch: TodoWatch
  events: TodoEvent[]
}

const isStalled = (progress: TodoProgress | null, input: TodoWatchInput): boolean =>
  progress !== null && progress.running !== null && input.canStall && progress.logAt > 0 && input.now - progress.logAt >= (input.stallMs ?? TODO_STALL_MS)

/**
 * The first look at a session only sets the baseline: a list that was already done, or a step that was already quiet
 * when Dawsha started, says nothing. After that a list going from not done to done says so once, and a stalled step
 * says so once. A list that blinks out and back keeps what was known, so it never reports twice.
 */
export function stepTodoWatch(previous: TodoWatch | undefined, progress: TodoProgress | null, input: TodoWatchInput): TodoWatchStep {
  if (previous && progress === null) return { watch: previous, events: [] }
  const allDone = isAllDone(progress)
  const key = progress?.running?.key ?? ''
  const stalled = isStalled(progress, input)
  const events: TodoEvent[] = []
  if (previous && allDone && !previous.allDone && progress) events.push({ kind: 'done', total: progress.total, title: todoDoneTitle(progress.total) })
  const fresh = stalled && key !== (previous?.stalledKey ?? '')
  if (previous && fresh && progress?.running) events.push({ kind: 'stuck', label: progress.running.label, title: todoStuckTitle(progress.running.label) })
  const stalledKey = stalled ? key : key === '' ? '' : previous?.stalledKey ?? ''
  return { watch: { allDone, stalledKey }, events }
}

export interface TodoWatchPane {
  paneId: string
  progress: TodoProgress | null
  canStall: boolean
}

export interface TodoWatchesStep {
  watches: Map<string, TodoWatch>
  events: { paneId: string; event: TodoEvent }[]
}

/**
 * Steps every pane the page watches. A pane the feed has not answered yet is left alone, so its baseline is the
 * feed's first real answer and never a guess made before data arrived; panes that are gone are forgotten.
 */
export function stepTodoWatches(previous: ReadonlyMap<string, TodoWatch>, answered: ReadonlySet<string>, panes: readonly TodoWatchPane[], now: number): TodoWatchesStep {
  const watches = new Map<string, TodoWatch>()
  const events: TodoWatchesStep['events'] = []
  for (const { paneId, progress, canStall } of panes) {
    const before = previous.get(paneId)
    if (!answered.has(paneId)) {
      if (before) watches.set(paneId, before)
      continue
    }
    const step = stepTodoWatch(before, progress, { now, canStall })
    watches.set(paneId, step.watch)
    for (const event of step.events) events.push({ paneId, event })
  }
  return { watches, events }
}
