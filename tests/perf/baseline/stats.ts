/** Represents a summary of performance metrics. */
export interface Summary {
  count: number
  min: number
  max: number
  mean: number
  p50: number
  p95: number
}

/** Calculates the value at a given percentile using the nearest rank method. */
export function percentile(values: readonly number[], p: number): number {
  if (values.length === 0) {
    throw new RangeError('Input values cannot be empty')
  }
  if (isNaN(p) || p < 0 || p > 100) {
    throw new RangeError('Percentile must be between 0 and 100')
  }

  const sorted = [...values].sort((a, b) => a - b)
  const n = sorted.length
  const rank = Math.ceil((p / 100) * n)
  const index = Math.max(rank, 1) - 1

  return sorted[index]
}

/** Summarizes a set of performance values into key statistics. */
export function summarize(values: readonly number[]): Summary {
  if (values.length === 0) {
    throw new RangeError('Input values cannot be empty')
  }

  const count = values.length
  let min = Infinity
  let max = -Infinity
  let sum = 0

  for (const val of values) {
    if (val < min) min = val
    if (val > max) max = val
    sum += val
  }

  return {
    count,
    min,
    max,
    mean: sum / count,
    p50: percentile(values, 50),
    p95: percentile(values, 95),
  }
}

/** Converts bytes to MiB rounded to a specified number of decimal places. */
export function bytesToMiB(bytes: number, digits: number = 1): number {
  const factor = Math.pow(10, digits)
  return Math.round(bytes / 1048576 * factor) / factor
}
