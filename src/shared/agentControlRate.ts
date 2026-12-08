export interface RateLimit {
  max: number
  windowMs: number
}

export type RateBucket = 'start' | 'prompt' | 'other'

export const RATE_LIMITS: Record<RateBucket, RateLimit> = {
  start: { max: 5, windowMs: 60_000 },
  prompt: { max: 30, windowMs: 60_000 },
  other: { max: 240, windowMs: 60_000 }
}

export type RateDecision = { ok: true } | { ok: false; retryAfterMs: number }

/** A sliding window per caller pane and kind of action. Refused calls are not counted, so waiting out the window always works. */
export class RateLimiter {
  private readonly hits = new Map<string, number[]>()

  constructor(private readonly limits: Record<RateBucket, RateLimit> = RATE_LIMITS) {}

  take(caller: string, bucket: RateBucket, now: number): RateDecision {
    const { max, windowMs } = this.limits[bucket]
    const key = `${caller}\u0000${bucket}`
    const recent = (this.hits.get(key) ?? []).filter((at) => now - at < windowMs)
    if (recent.length >= max) {
      this.hits.set(key, recent)
      return { ok: false, retryAfterMs: windowMs - (now - recent[0]) }
    }
    this.hits.set(key, [...recent, now])
    return { ok: true }
  }

  forget(caller: string): void {
    for (const key of [...this.hits.keys()]) if (key.startsWith(`${caller}\u0000`)) this.hits.delete(key)
  }
}
