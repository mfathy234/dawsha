import { describe, expect, it } from 'vitest'
import { todoProgress, type TodoProgress } from '../../src/shared/todoFeed'
import { TODO_STALL_MS, stepTodoWatch, type TodoWatch } from '../../src/shared/todoNotify'
import type { PlanStep } from '../../src/shared/chatInventory'

const MIN = 60_000
const steps = (...status: PlanStep['status'][]): PlanStep[] => status.map((value, index) => ({ text: `Step ${index + 1}`, status: value }))
const progress = (list: PlanStep[], logAt = 0): TodoProgress => todoProgress({ title: '', steps: list, updatedAt: 0 }, logAt) as TodoProgress
const input = (now: number, canStall = true) => ({ now, canStall })
const baseline = (watch: TodoWatch | undefined, value: TodoProgress | null, now = 0) => stepTodoWatch(watch, value, input(now))

describe('stepTodoWatch done detection', () => {
  it('says nothing the first time it sees a session, even a finished list', () => {
    const first = baseline(undefined, progress(steps('completed', 'completed')))
    expect(first.events).toEqual([])
    expect(first.watch.allDone).toBe(true)
  })

  it('notifies once when the last step completes', () => {
    const before = baseline(undefined, progress(steps('completed', 'in_progress')))
    const after = stepTodoWatch(before.watch, progress(steps('completed', 'completed')), input(1000))
    expect(after.events).toEqual([{ kind: 'done', total: 2, title: 'All 2 steps done' }])
    expect(stepTodoWatch(after.watch, progress(steps('completed', 'completed')), input(2000)).events).toEqual([])
  })

  it('notifies when a list appears already done after the session had none', () => {
    const none = baseline(undefined, null)
    expect(stepTodoWatch(none.watch, progress(steps('completed')), input(1)).events).toEqual([{ kind: 'done', total: 1, title: 'All 1 step done' }])
  })

  it('notifies again for a new list after the first one finished', () => {
    let watch = baseline(undefined, progress(steps('in_progress'))).watch
    watch = stepTodoWatch(watch, progress(steps('completed')), input(1)).watch
    watch = stepTodoWatch(watch, progress(steps('completed', 'pending')), input(2)).watch
    expect(watch.allDone).toBe(false)
    expect(stepTodoWatch(watch, progress(steps('completed', 'completed')), input(3)).events).toHaveLength(1)
  })

  it('does not call an empty list done', () => {
    const before = baseline(undefined, progress(steps('pending')))
    expect(stepTodoWatch(before.watch, null, input(1)).events).toEqual([])
  })
})

describe('stepTodoWatch stall detection', () => {
  const running = (logAt: number): TodoProgress => progress(steps('completed', 'in_progress', 'pending'), logAt)

  it('stays quiet until the step has run the stall time with no log activity', () => {
    const watch = baseline(undefined, running(0)).watch
    const early = stepTodoWatch(watch, running(1000), input(1000 + TODO_STALL_MS - 1))
    expect(early.events).toEqual([])
    const late = stepTodoWatch(early.watch, running(1000), input(1000 + TODO_STALL_MS))
    expect(late.events).toEqual([{ kind: 'stuck', label: 'Step 2', title: 'Step 2 looks stuck' }])
  })

  it('names the step in its present tense when it has one', () => {
    const list: PlanStep[] = [{ text: 'Run tests', active: 'Running tests', status: 'in_progress' }]
    const watch = baseline(undefined, progress(list, 1000)).watch
    expect(stepTodoWatch(watch, progress(list, 1000), input(1000 + 11 * MIN)).events[0]).toMatchObject({ title: 'Running tests looks stuck' })
  })

  it('reports a step once, even while it stays quiet or wakes and stalls again', () => {
    let step = stepTodoWatch(baseline(undefined, running(1000)).watch, running(1000), input(1000 + 11 * MIN))
    expect(step.events).toHaveLength(1)
    step = stepTodoWatch(step.watch, running(1000), input(1000 + 30 * MIN))
    expect(step.events).toEqual([])
    step = stepTodoWatch(step.watch, running(1000 + 31 * MIN), input(1000 + 32 * MIN))
    step = stepTodoWatch(step.watch, running(1000 + 31 * MIN), input(1000 + 60 * MIN))
    expect(step.events).toEqual([])
  })

  it('reports the next step when it stalls too', () => {
    const second = progress([{ text: 'Step 1', status: 'completed' }, { text: 'Step 2', status: 'completed' }, { text: 'Step 3', status: 'in_progress' }], 5000)
    let step = stepTodoWatch(baseline(undefined, running(1000)).watch, running(1000), input(1000 + 11 * MIN))
    step = stepTodoWatch(step.watch, second, input(5000 + 11 * MIN))
    expect(step.events).toEqual([{ kind: 'stuck', label: 'Step 3', title: 'Step 3 looks stuck' }])
  })

  it('treats a step that was already quiet when Dawsha first saw it as known', () => {
    const first = stepTodoWatch(undefined, running(1000), input(1000 + 30 * MIN))
    expect(first.events).toEqual([])
    expect(stepTodoWatch(first.watch, running(1000), input(1000 + 31 * MIN)).events).toEqual([])
  })

  it('does not call a session stuck while it waits for you or has exited', () => {
    const watch = baseline(undefined, running(1000)).watch
    expect(stepTodoWatch(watch, running(1000), input(1000 + 30 * MIN, false)).events).toEqual([])
  })

  it('does not report when the log time is unknown or no step is running', () => {
    const watch = baseline(undefined, running(0)).watch
    expect(stepTodoWatch(watch, running(0), input(60 * MIN)).events).toEqual([])
    const idle = progress(steps('completed', 'pending'), 1000)
    expect(stepTodoWatch(baseline(undefined, idle).watch, idle, input(60 * MIN)).events).toEqual([])
  })

  it('honours a custom stall time', () => {
    const watch = baseline(undefined, running(1000)).watch
    expect(stepTodoWatch(watch, running(1000), { now: 1000 + MIN, canStall: true, stallMs: MIN }).events).toHaveLength(1)
  })

  it('forgets the reported step once nothing is running, so a later list can report again', () => {
    let step = stepTodoWatch(baseline(undefined, running(1000)).watch, running(1000), input(1000 + 11 * MIN))
    step = stepTodoWatch(step.watch, progress(steps('completed', 'completed', 'completed'), 2000), input(2000))
    expect(step.watch.stalledKey).toBe('')
    expect(stepTodoWatch(step.watch, running(9000), input(9000 + 11 * MIN)).events).toHaveLength(1)
  })
})
