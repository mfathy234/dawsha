import { WORKER_THRESHOLD, runJsonJob, type JsonJob, type JsonJobResult } from '../../shared/jsonTools'

export interface RunningJob {
  result: Promise<JsonJobResult | null>
  /** Stops the work and resolves the result with null. */
  cancel(): void
}

const size = (job: JsonJob): number => (job.op === 'diff' ? job.before.length + job.after.length : job.text.length)

/** Runs a job in the page for small format and minify work, and in a worker for diffs and anything over 256 KB. The text never leaves the window. */
export function startJsonJob(job: JsonJob): RunningJob {
  if (job.op !== 'diff' && size(job) <= WORKER_THRESHOLD) return { result: Promise.resolve(runJsonJob(job)), cancel: () => undefined }
  const worker = new Worker(new URL('./jsonWorker.ts', import.meta.url), { type: 'module' })
  let finish: (value: JsonJobResult | null) => void = () => undefined
  const result = new Promise<JsonJobResult | null>((resolve) => { finish = resolve })
  worker.onmessage = (event: MessageEvent<JsonJobResult>) => {
    worker.terminate()
    finish(event.data)
  }
  worker.onerror = () => {
    worker.terminate()
    finish({ ok: false, side: 'text', message: 'The document could not be processed.', line: 1, column: 1 })
  }
  worker.postMessage(job)
  return { result, cancel: () => { worker.terminate(); finish(null) } }
}
