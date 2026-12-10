import { readFile } from 'node:fs/promises'
import { randomUUID } from 'node:crypto'
import { setTimeout as delay } from 'node:timers/promises'
import type { Caller, Collection, RunConfig, RunProgress, SendRequest, SendResult } from '../../shared/http/types'
import { parseData } from '../../shared/http/data'

export class HttpRunner {
  private runs = new Map<string, AbortController>()
  onDone?: () => void
  constructor(
    private readonly collection: (project: string | null, id: string) => Promise<Collection>,
    private readonly send: (input: SendRequest) => Promise<SendResult>,
    private readonly progress: (event: RunProgress) => void,
    private readonly cancel?: (project: string | null, id: string) => Promise<void>,
    private readonly snapshot?: (project: string | null) => Promise<() => Promise<void>>
  ) {}

  start(config: RunConfig, caller: Caller = { kind: 'user' }): string {
    if (!Number.isInteger(config.iterations) || config.iterations < 1 || config.iterations > 100000) throw new Error('Iterations must be between 1 and 100000')
    if (!Number.isFinite(config.delayMs) || config.delayMs < 0 || config.delayMs > 3600000) throw new Error('Invalid runner delay')
    const id = randomUUID(); const controller = new AbortController(); this.runs.set(id, controller)
    void this.execute(id, config, caller, controller).finally(() => { this.runs.delete(id); this.onDone?.() })
    return id
  }

  private async execute(runId: string, config: RunConfig, caller: Caller, controller: AbortController): Promise<void> {
    const state: RunProgress = { runId, done: false, total: config.iterations * config.requestIds.length, steps: [] }
    let restore: (() => Promise<void>) | undefined
    try {
      if (!config.keepVariables) restore = await this.snapshot?.(config.projectDir)
      const collection = await this.collection(config.projectDir, config.collectionId)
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
          const result = await this.send({ projectDir: config.projectDir, request, collectionId: config.collectionId, environmentId: config.environmentId, variables: rows[iteration % (rows.length || 1)] ?? {}, caller })
          controller.signal.removeEventListener('abort', cancel)
          state.steps.push({ iteration: iteration + 1, requestId, name: request.name, method: request.method, status: result.ok ? result.response.status : null, totalMs: result.ok ? result.response.timing.totalMs : null, tests: result.ok ? result.response.tests : [], ...(!result.ok ? { error: result.message } : {}) })
          this.progress(structuredClone(state))
          const failed = !result.ok || result.response.status >= 400 || result.response.tests.some(t => !t.passed)
          if (failed && config.stopOnFailure) return
          if (config.delayMs) await delay(config.delayMs, undefined, { signal: controller.signal })
        }
      }
    } catch (error) {
      if (!controller.signal.aborted) state.steps.push({ iteration: 0, requestId: '', name: 'Runner', method: '', status: null, totalMs: null, tests: [], error: (error as Error).message })
    } finally {
      try { await restore?.() } catch (error) { state.steps.push({ iteration: 0, requestId: '', name: 'Restore variables', method: '', status: null, totalMs: null, tests: [], error: (error as Error).message }) }
      state.done = true; this.progress(structuredClone(state))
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
