import type { RegexEvalResult } from '../../shared/devTools'
import type { RegexJob } from './regexWorker'

export const REGEX_TIME_LIMIT_MS = 500
export const REGEX_TOO_SLOW = 'Pattern too slow'

export interface RunningRegex {
  result: Promise<RegexEvalResult>
  cancel(): void
}

/** Runs the pattern in a worker the page can stop: a pattern that backtracks for too long is terminated and reported as too slow. */
export function startRegexJob(job: RegexJob, limitMs = REGEX_TIME_LIMIT_MS): RunningRegex {
  let worker: Worker
  try {
    worker = new Worker(new URL('./regexWorker.ts', import.meta.url), { type: 'module' })
  } catch {
    return { result: Promise.resolve({ ok: false, error: 'The pattern could not be tested here.' }), cancel: () => undefined }
  }
  let finish: (value: RegexEvalResult) => void = () => undefined
  const result = new Promise<RegexEvalResult>((resolve) => { finish = resolve })
  const stop = (value: RegexEvalResult): void => {
    window.clearTimeout(timer)
    worker.terminate()
    finish(value)
  }
  const timer = window.setTimeout(() => stop({ ok: false, error: REGEX_TOO_SLOW }), limitMs)
  worker.onmessage = (event: MessageEvent<RegexEvalResult>) => stop(event.data)
  worker.onerror = () => stop({ ok: false, error: 'The pattern could not be tested.' })
  worker.postMessage(job)
  return { result, cancel: () => stop({ ok: false, error: REGEX_TOO_SLOW }) }
}
