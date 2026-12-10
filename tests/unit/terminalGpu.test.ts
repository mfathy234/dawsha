import { expect, it, vi } from 'vitest'
import { ContextLossBudget, WEBGL_MAX_RETRIES, WEBGL_RETRY_MS, WEBGL_RETRY_WINDOW_MS, WEBGL_STABLE_MS, recoverFromContextLoss, releaseRenderer, reserveRenderer, type BudgetTimers, type LostRenderer } from '../../src/renderer/terminalGpu'

const lost = (visible: boolean, calls: string[]): LostRenderer => ({
  dispose: () => calls.push('dispose'),
  release: () => calls.push('release'),
  guard: () => calls.push('guard'),
  visible: () => visible,
  reload: () => calls.push('reload'),
})

it('guards the DOM renderer that replaces a lost WebGL context, so hidden panes stop measuring', () => {
  const calls: string[] = []
  recoverFromContextLoss(lost(false, calls), () => undefined)
  expect(calls).toEqual(['dispose', 'release', 'guard'])
})

it('puts WebGL back on a pane that is still on screen after a short wait', () => {
  const calls: string[] = []
  const later: Array<[() => void, number]> = []
  recoverFromContextLoss(lost(true, calls), (run, ms) => later.push([run, ms]))
  expect(calls).not.toContain('reload')
  expect(later).toHaveLength(1)
  expect(later[0][1]).toBe(WEBGL_RETRY_MS)
  later[0][0]()
  expect(calls.at(-1)).toBe('reload')
})

it('leaves a hidden pane on the guarded DOM renderer until it is shown again', () => {
  const calls: string[] = []
  recoverFromContextLoss(lost(false, calls), (run) => run())
  expect(calls).not.toContain('reload')
})

it('evicts a hidden renderer before allocating a thirteenth context', () => {
  const release = vi.fn()
  for (let i = 0; i < 12; i++) expect(reserveRenderer(String(i), { visible: () => i !== 3, release: i === 3 ? release : vi.fn() })).toBe(true)
  expect(reserveRenderer('visible', { visible: () => true, release: vi.fn() })).toBe(true)
  expect(release).toHaveBeenCalledOnce()
  expect(reserveRenderer('extra', { visible: () => true, release: vi.fn() })).toBe(false)
  for (let i = 0; i < 12; i++) releaseRenderer(String(i))
  releaseRenderer('visible')
})

const clock = (): { timers: BudgetTimers; advance(ms: number): void } => {
  let at = 0
  let nextId = 1
  const pending = new Map<number, { due: number; run: () => void }>()
  return {
    timers: { now: () => at, set: (run, ms) => { pending.set(nextId, { due: at + ms, run }); return nextId++ }, clear: (handle) => { pending.delete(handle as number) } },
    advance: (ms) => {
      at += ms
      for (const [id, entry] of [...pending]) if (entry.due <= at) { pending.delete(id); entry.run() }
    },
  }
}

it('stops taking WebGL back after three losses in a minute and stays on the guarded DOM renderer', () => {
  const { timers, advance } = clock()
  const budget = new ContextLossBudget(timers)
  const calls: string[] = []
  const later: Array<() => void> = []
  for (let i = 0; i < WEBGL_MAX_RETRIES; i++) {
    recoverFromContextLoss(lost(true, calls), (run) => later.push(run), budget)
    advance(5000)
  }
  expect(later).toHaveLength(WEBGL_MAX_RETRIES)
  recoverFromContextLoss(lost(true, calls), (run) => later.push(run), budget)
  expect(later).toHaveLength(WEBGL_MAX_RETRIES)
  expect(budget.exhausted).toBe(true)
  expect(calls.filter((call) => call === 'guard')).toHaveLength(WEBGL_MAX_RETRIES + 1)
})

it('gives a fresh budget when the view is shown again', () => {
  const { timers } = clock()
  const budget = new ContextLossBudget(timers)
  for (let i = 0; i <= WEBGL_MAX_RETRIES; i++) budget.recordLoss()
  expect(budget.exhausted).toBe(true)
  budget.reset()
  expect(budget.exhausted).toBe(false)
  expect(budget.recordLoss()).toBe(true)
})

it('forgets old losses once WebGL has been stable for a minute', () => {
  const { timers, advance } = clock()
  const budget = new ContextLossBudget(timers)
  budget.recordLoss(); budget.recordLoss()
  budget.loaded()
  advance(WEBGL_STABLE_MS - 1)
  budget.recordLoss()
  expect(budget.exhausted).toBe(false)
  budget.loaded()
  advance(WEBGL_STABLE_MS)
  for (let i = 0; i < WEBGL_MAX_RETRIES; i++) expect(budget.recordLoss()).toBe(true)
  expect(budget.recordLoss()).toBe(false)
})

it('counts only losses inside the one-minute window', () => {
  const { timers, advance } = clock()
  const budget = new ContextLossBudget(timers)
  for (let i = 0; i < WEBGL_MAX_RETRIES; i++) { budget.recordLoss(); advance(WEBGL_RETRY_WINDOW_MS / 2) }
  expect(budget.recordLoss()).toBe(true)
})
