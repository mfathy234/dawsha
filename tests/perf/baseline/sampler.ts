import { performance } from 'node:perf_hooks'

/**
 * Represents a successful sample at a specific time.
 */
export interface Sample<T> {
  atMs: number
  value: T
}

/**
 * Represents an error encountered during sampling.
 */
export interface SampleError {
  atMs: number
  message: string
}

/**
 * Configuration for the sampling process.
 */
export interface SampleOptions {
  intervalMs: number
  durationMs: number
  now?: () => number
  sleep?: (ms: number) => Promise<void>
}

/**
 * Samples a provided reader function at fixed intervals until the duration is reached.
 * The schedule remains fixed regardless of how long individual reads take.
 */
export async function sampleEvery<T>(
  read: () => Promise<T>,
  options: SampleOptions
): Promise<{ samples: Sample<T>[]; errors: SampleError[] }> {
  const {
    intervalMs,
    durationMs,
    now = () => performance.now(),
    sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms)),
  } = options

  if (!Number.isFinite(intervalMs) || intervalMs <= 0) {
    throw new RangeError('intervalMs must be a positive finite number')
  }

  if (!Number.isFinite(durationMs) || durationMs < 0) {
    throw new RangeError('durationMs must be a non-negative finite number')
  }

  const samples: Sample<T>[] = []
  const errors: SampleError[] = []
  const start = now()

  for (let k = 0; k * intervalMs <= durationMs; k++) {
    const target = start + k * intervalMs
    const current = now()

    if (current < target) {
      await sleep(target - current)
    }

    try {
      const value = await read()
      samples.push({ atMs: k * intervalMs, value })
    } catch (err) {
      errors.push({
        atMs: k * intervalMs,
        message: err instanceof Error ? err.message : String(err),
      })
    }
  }

  return { samples, errors }
}
