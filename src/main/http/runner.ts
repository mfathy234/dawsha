import { readFile } from 'node:fs/promises'
import { randomUUID } from 'node:crypto'
import { setTimeout as delay } from 'node:timers/promises'
import { RUN_MAX_ITERATIONS, RUN_MAX_STORED_STEPS, type Caller, type Collection, type RunConfig, type RunProgress, type RunRecord, type RunStep, type SendRequest, type SendResult, type Workspace } from '../../shared/http/types'
import { tallyStep } from '../../shared/http/runTally'
import { parseData } from '../../shared/http/data'

const PROGRESS_INTERVAL_MS = 100

export interface RunContext { keepVariables: boolean; saveResponses?: boolean; workspace?: Workspace; runId?: string }

export class HttpRunner {
  private runs = new Map<string, AbortController>()
  onDone?: () => void
  onFinished?: (config: RunConfig, record: RunRecord) => void | Promise<void>
  constructor(
    private readonly collection: (project: string | null, id: string) => Promise<Collection>,
    private readonly send: (input: SendRequest, context: RunContext) => Promise<SendResult>,
    private readonly progress: (event: RunProgress) => void,
    private readonly cancel?: (project: string | null, id: string) => Promise<void>
  ) {}

  start(config: RunConfig, caller: Caller = { kind: 'user' }): string {
    if (!Number.isInteger(config.iterations) || config.iterations < 1 || config.iterations > RUN_MAX_ITERATIONS) throw new Error(`Iterations must be between 1 and ${RUN_MAX_ITERATIONS}`)
    if (!Number.isFinite(config.delayMs) || config.delayMs < 0 || config.delayMs > 3600000) throw new Error('Invalid runner delay')
    const id = randomUUID(); const controller = new AbortController(); this.runs.set(id, controller)
    void this.execute(id, config, caller, controller).finally(() => { this.runs.delete(id); this.onDone?.() })
    return id
  }

  private async execute(runId: string, config: RunConfig, caller: Caller, controller: AbortController): Promise<void> {
    const state: RunProgress = { runId, done: false, total: config.iterations * config.requestIds.length, steps: [], completed: 0, passed: 0, failed: 0 }
    let pending: RunStep[] = []
    let lastEmit = 0
    let timer: ReturnType<typeof setTimeout> | undefined
    const flush = (): void => {
      clearTimeout(timer); timer = undefined
      if (pending.length === 0) return
      const steps = pending; pending = []; lastEmit = Date.now()
      this.progress({ runId, done: false, total: state.total, steps, completed: state.completed, passed: state.passed, failed: state.failed, delta: true })
    }
    const record = (step: RunStep): void => {
      const tally = tallyStep(step)
      state.completed = (state.completed ?? 0) + 1; state.passed = (state.passed ?? 0) + tally.passed; state.failed = (state.failed ?? 0) + tally.failed
      if (state.steps.length < RUN_MAX_STORED_STEPS) { state.steps.push(step); pending.push(step) }
      if (Date.now() - lastEmit >= PROGRESS_INTERVAL_MS) flush()
      else timer ??= setTimeout(flush, PROGRESS_INTERVAL_MS)
    }
    const context: RunContext = { keepVariables: config.keepVariables, saveResponses: config.saveResponses !== false, runId }
    const startedAt = Date.now()
    let collection: Collection | null = null
    try {
      collection = await this.collection(config.projectDir, config.collectionId)
      const rows = config.dataFile ? parseData(await readFile(config.dataFile, 'utf8'), config.dataFile.toLowerCase().endsWith('.json') ? 'json' : 'csv') : []
      const ids = config.requestIds.length ? config.requestIds : orderedRequests(collection, config.folderId)
      const allowed = new Set(orderedRequests(collection, config.folderId))
      if (ids.some(id => !allowed.has(id))) throw new Error('Runner request is outside the selected folder')
      state.total = config.iterations * ids.length
      this.progress(structuredClone(state))
      for (let iteration = 0; iteration < config.iterations && !controller.signal.aborted; iteration++) {
        for (const requestId of ids) {
          if (controller.signal.aborted) break
          const request = collection.requests[requestId]
          const cancel = (): void => { void this.cancel?.(config.projectDir, requestId) }
          controller.signal.addEventListener('abort', cancel, { once: true })
          const result = await this.send({ projectDir: config.projectDir, request, collectionId: config.collectionId, environmentId: config.environmentId, variables: rows[iteration % (rows.length || 1)] ?? {}, caller }, context)
          controller.signal.removeEventListener('abort', cancel)
          record({ iteration: iteration + 1, requestId, name: request.name, method: request.method, status: result.ok ? result.response.status : null, totalMs: result.ok ? result.response.timing.totalMs : null, tests: result.ok ? result.response.tests : [], ...(!result.ok ? { error: result.message } : {}) })
          const failed = !result.ok || result.response.status >= 400 || result.response.tests.some(t => !t.passed)
          if (failed && config.stopOnFailure) return
          if (config.delayMs) await delay(config.delayMs, undefined, { signal: controller.signal })
        }
      }
    } catch (error) {
      if (!controller.signal.aborted) record({ iteration: 0, requestId: '', name: 'Runner', method: '', status: null, totalMs: null, tests: [], error: (error as Error).message })
    } finally {
      clearTimeout(timer); pending = []
      state.done = true
      if (collection) await Promise.resolve(this.onFinished?.(config, { runId, at: startedAt, collectionId: collection.id, collectionName: collection.name, folderName: config.folderId ? collection.folders[config.folderId]?.name ?? null : null, environmentName: null, caller, iterations: config.iterations, progress: structuredClone(state) })).catch(() => undefined)
      this.progress(structuredClone(state))
    }
  }

  stop(id: string): void { this.runs.get(id)?.abort() }
  close(): void { for (const controller of this.runs.values()) controller.abort() }
}

export function orderedRequests(collection: Collection, folderId: string | null): string[] {
  const result: string[] = []; const seen = new Set<string>()
  const walk = (ids: string[]): void => {
    for (const id of ids) {
      if (seen.has(id)) throw new Error('Collection contains a cycle')
      seen.add(id)
      if (collection.requests[id]) result.push(id)
      else if (collection.folders[id]) walk(collection.folders[id].order)
    }
  }
  if (folderId && !collection.folders[folderId]) throw new Error('Folder not found')
  walk(folderId ? collection.folders[folderId].order : collection.order)
  return result
}
