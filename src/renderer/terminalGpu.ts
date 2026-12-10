interface Renderer { visible(): boolean; release(): void }
const renderers = new Map<string, Renderer>()
const MAX_RENDERERS = 12

/** Leave room for the browser and other canvases; hidden contexts yield first. */
export function reserveRenderer(id: string, renderer: Renderer): boolean {
  if (renderers.has(id)) return true
  if (renderers.size >= MAX_RENDERERS) {
    const hidden = [...renderers].find(([, entry]) => !entry.visible())
    if (!hidden) return false
    renderers.delete(hidden[0])
    hidden[1].release()
  }
  renderers.set(id, renderer)
  return true
}

export const releaseRenderer = (id: string): void => { renderers.delete(id) }

/** How long to wait before giving a pane still on screen its WebGL renderer back after the GPU dropped it. */
export const WEBGL_RETRY_MS = 2000

export interface LostRenderer {
  dispose(): void
  release(): void
  /** Guards the DOM renderer xterm puts in place, so a hidden pane stops measuring every glyph on each redraw. */
  guard(): void
  visible(): boolean
  reload(): void
}

type Schedule = (run: () => void, ms: number) => unknown

export const WEBGL_MAX_RETRIES = 3
export const WEBGL_RETRY_WINDOW_MS = 60_000
export const WEBGL_STABLE_MS = 60_000

export interface BudgetTimers {
  now(): number
  set(run: () => void, ms: number): unknown
  clear(handle: unknown): void
}

const realTimers: BudgetTimers = { now: () => Date.now(), set: (run, ms) => setTimeout(run, ms), clear: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>) }

/** Caps how often one view takes WebGL back after the GPU drops it: three tries in a minute, then the DOM renderer until the view is shown again. */
export class ContextLossBudget {
  private losses: number[] = []
  private stable: unknown = null
  private spent = false
  constructor(private readonly timers: BudgetTimers = realTimers) {}

  get exhausted(): boolean { return this.spent }

  /** Records a loss and says whether the view may try WebGL again. */
  recordLoss(): boolean {
    this.cancelStable()
    const now = this.timers.now()
    this.losses = [...this.losses.filter((at) => now - at < WEBGL_RETRY_WINDOW_MS), now]
    this.spent = this.losses.length > WEBGL_MAX_RETRIES
    return !this.spent
  }

  /** WebGL is running again; after it stays up for a minute the earlier losses are forgotten. */
  loaded(): void {
    this.cancelStable()
    this.stable = this.timers.set(() => { this.stable = null; this.losses = [] }, WEBGL_STABLE_MS)
  }

  /** The view went from hidden to shown: give WebGL a fresh budget. */
  reset(): void {
    this.cancelStable()
    this.losses = []
    this.spent = false
  }

  dispose(): void { this.cancelStable() }

  private cancelStable(): void {
    if (this.stable !== null) this.timers.clear(this.stable)
    this.stable = null
  }
}

/**
 * Handles a lost WebGL context (sleep and wake, a GPU driver reset). xterm falls back to its DOM renderer; without
 * the measure guard every hidden pane that keeps streaming forces thousands of layout passes, which pegged the
 * window at a full core for minutes. A pane still on screen gets WebGL back after a short wait; a hidden one gets
 * it when it is shown again.
 */
export function recoverFromContextLoss(renderer: LostRenderer, schedule: Schedule = (run, ms) => setTimeout(run, ms), budget?: ContextLossBudget): void {
  renderer.dispose()
  renderer.release()
  renderer.guard()
  if (budget && !budget.recordLoss()) return
  schedule(() => { if (renderer.visible()) renderer.reload() }, WEBGL_RETRY_MS)
}
