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

export const MAX_AGENT_PANES = 8
export const MAX_AGENT_DEPTH = 2

export interface OpenLimit {
  code: 'agent_limit' | 'agent_depth'
  message: string
}

/** Whether another agent-opened pane may be opened beside `callerId`: at most 8 live ones at once, and a chain of openers at most 2 deep. */
export function openLimit(panes: readonly { id: string; openedByPaneId: string | null }[], callerId: string): OpenLimit | null {
  const byId = new Map(panes.map((pane) => [pane.id, pane]))
  let depth = 0
  for (let at = byId.get(callerId); at?.openedByPaneId != null && depth <= MAX_AGENT_DEPTH; at = byId.get(at.openedByPaneId)) depth += 1
  if (depth + 1 > MAX_AGENT_DEPTH) return { code: 'agent_depth', message: `Agents can open panes at most ${MAX_AGENT_DEPTH} levels deep. Ask the person to open this one.` }
  if (panes.filter((pane) => pane.openedByPaneId !== null).length >= MAX_AGENT_PANES) return { code: 'agent_limit', message: `${MAX_AGENT_PANES} panes opened by agents are already open. Close one first, or ask the person.` }
  return null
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
