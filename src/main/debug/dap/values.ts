import { DEBUG_LIMITS } from '../../../shared/debug'

/** A value cut to the 4 KB the UI may receive; the cut never splits a character. */
export function capValue(value: string): { value: string; truncated?: true } {
  if (Buffer.byteLength(value, 'utf8') <= DEBUG_LIMITS.valueBytes) return { value }
  const cut = Buffer.from(value, 'utf8').subarray(0, DEBUG_LIMITS.valueBytes).toString('utf8').replace(/�+$/, '')
  return { value: cut, truncated: true }
}
