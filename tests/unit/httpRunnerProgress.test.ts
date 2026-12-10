import { describe, expect, it } from 'vitest'
import { HttpRunner } from '../../src/main/http/runner'
import { validateHttpCall } from '../../src/main/http/validation'
import { mergeProgress, progressTotals } from '../../src/renderer/http/runProgress'
import { RUN_MAX_ITERATIONS, RUN_MAX_STORED_STEPS, type Collection, type HttpRequest, type RunConfig, type RunProgress, type RunStep, type SendResult } from '../../src/shared/http/types'

const request: HttpRequest = { id: 'r', name: 'One', kind: 'http', method: 'GET', url: 'http://example.test/', params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [] }
const collection: Collection = { id: 'c', name: 'Demo', dir: '', auth: { type: 'none' }, scripts: request.scripts, variables: [], order: ['r'], folders: {}, requests: { r: request } }
const config = (iterations: number): RunConfig => ({ projectDir: null, collectionId: 'c', folderId: null, requestIds: ['r'], environmentId: null, iterations, delayMs: 0, dataFile: null, stopOnFailure: false, keepVariables: false })
const failing = async (): Promise<SendResult> => ({ ok: false, code: 'other', message: 'nope', logs: [] })

describe('runner progress', () => {
  it('stores at most the step cap, counts every step, and sends far fewer events than steps', async () => {
    const events: RunProgress[] = []
    const runner = new HttpRunner(async () => collection, failing, (event) => events.push(structuredClone(event)))
    const done = new Promise<void>((resolve) => { runner.onDone = resolve })
    runner.start(config(RUN_MAX_STORED_STEPS + 200))
    await done
    const last = events.at(-1)!
    expect(last).toMatchObject({ done: true, completed: RUN_MAX_STORED_STEPS + 200, failed: RUN_MAX_STORED_STEPS + 200 })
    expect(last.steps).toHaveLength(RUN_MAX_STORED_STEPS)
    expect(last.delta).toBeUndefined()
    const deltas = events.filter((event) => event.delta)
    expect(deltas.length).toBeLessThan(RUN_MAX_STORED_STEPS / 5)
    expect(deltas.reduce((sum, event) => sum + event.steps.length, 0)).toBeLessThanOrEqual(RUN_MAX_STORED_STEPS)
  })

  it('rejects an iteration count above the bound', () => {
    const runner = new HttpRunner(async () => collection, failing, () => undefined)
    expect(() => runner.start(config(RUN_MAX_ITERATIONS + 1))).toThrow('Iterations')
  })

  it('validates the iteration and delay bounds on startRun', () => {
    const run = { ...config(1), saveResponses: true }
    expect(() => validateHttpCall('startRun', [run])).not.toThrow()
    expect(() => validateHttpCall('startRun', [{ ...run, iterations: RUN_MAX_ITERATIONS + 1 }])).toThrow('Invalid')
    expect(() => validateHttpCall('startRun', [{ ...run, iterations: 0 }])).toThrow('Invalid')
    expect(() => validateHttpCall('startRun', [{ ...run, delayMs: -1 }])).toThrow('Invalid')
    expect(() => validateHttpCall('startRun', [{ ...run, delayMs: 3600001 }])).toThrow('Invalid')
  })
})

describe('merging run progress in the window', () => {
  const step = (n: number): RunStep => ({ iteration: n, requestId: 'r', name: 'One', method: 'GET', status: 200, totalMs: 1, tests: [{ name: 't', passed: n % 2 === 0 }] })
  const base: RunProgress = { runId: 'x', done: false, total: 3, steps: [] }

  it('appends delta steps, takes the counters from the event, and replaces on a full event', () => {
    const first = mergeProgress({ ...base, runId: '' }, { ...base, steps: [step(1)], completed: 1, passed: 0, failed: 1, delta: true })
    const second = mergeProgress(first, { ...base, steps: [step(2)], completed: 2, passed: 1, failed: 1, delta: true })
    expect(second.steps.map((entry) => entry.iteration)).toEqual([1, 2])
    expect(second.delta).toBe(false)
    expect(progressTotals(second)).toEqual({ completed: 2, passed: 1, failed: 1 })
    const final = { ...base, done: true, steps: [step(1), step(2), step(3)], completed: 3, passed: 1, failed: 2 }
    expect(mergeProgress(second, final)).toBe(final)
  })

  it('keeps no more than the stored cap and falls back to counting steps for old records', () => {
    const many = Array.from({ length: RUN_MAX_STORED_STEPS + 5 }, (_, n) => step(n))
    expect(mergeProgress({ ...base, steps: many.slice(0, RUN_MAX_STORED_STEPS) }, { ...base, steps: many.slice(RUN_MAX_STORED_STEPS), delta: true }).steps).toHaveLength(RUN_MAX_STORED_STEPS)
    expect(progressTotals({ ...base, steps: [step(1), step(2)] })).toEqual({ completed: 2, passed: 1, failed: 1 })
  })
})
