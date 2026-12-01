/**
 * What moved in the In this chat tab since the last draw, so the tab can show the agent at work: rows that are
 * new slide in, rows whose numbers changed (a file read or edited again, a connector called again) glow, and
 * both carry a live dot for a few seconds. Pure: the caller passes the time and decides how to show it.
 */

/** How long a touched row keeps its live dot. */
export const LIVE_MS = 6000

export interface ActivityItem {
  /** Unique across the tab. */
  key: string
  /** Changes whenever the row's data does. */
  sig: string
}

export interface Activity {
  enter: ReadonlySet<string>
  pulse: ReadonlySet<string>
  /** Rows still live, with the milliseconds their dot has left. */
  live: ReadonlyMap<string, number>
}

const NONE: Activity = { enter: new Set(), pulse: new Set(), live: new Map() }

export class ActivityTracker {
  /** Every row seen for this session and its last signature; null before the first draw. */
  private sigs: Map<string, string> | null = null
  private readonly liveUntil = new Map<string, number>()

  /** Compares the rows on screen with the ones seen before. The first draw only records them: nothing animates. */
  observe(items: readonly ActivityItem[], now: number): Activity {
    if (this.sigs === null) {
      this.sigs = new Map(items.map((item) => [item.key, item.sig]))
      return NONE
    }
    const enter = new Set<string>()
    const pulse = new Set<string>()
    for (const item of items) {
      const before = this.sigs.get(item.key)
      if (before === undefined) enter.add(item.key)
      else if (before !== item.sig) pulse.add(item.key)
      else continue
      this.sigs.set(item.key, item.sig)
      this.liveUntil.set(item.key, now + LIVE_MS)
    }
    const live = new Map<string, number>()
    for (const [key, until] of this.liveUntil) {
      if (until <= now) this.liveUntil.delete(key)
      else live.set(key, until - now)
    }
    return { enter, pulse, live }
  }

  /** A different session: everything on screen next is its first draw. */
  reset(): void {
    this.sigs = null
    this.liveUntil.clear()
  }
}
