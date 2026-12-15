import type { BrowserWindow } from 'electron'

export const HIDDEN_POLL_MS = 8000

export function nextDelay(baseMs: number, windowVisible: boolean): number {
  return windowVisible ? baseMs : Math.max(baseMs, HIDDEN_POLL_MS)
}

export function windowVisible(window: BrowserWindow | null | undefined): boolean {
  return !!window && !window.isDestroyed() && window.isVisible() && !window.isMinimized()
}

let probe: () => boolean = () => true

export function setVisibilityProbe(getWindow: () => BrowserWindow | null | undefined): void {
  probe = () => windowVisible(getWindow())
}

export interface PollLoop {
  stop(): void
}

/** Chains setTimeout so runs never overlap and slows down while the window is hidden. */
export function startPollLoop(run: () => Promise<void>, baseMs: number, visible: () => boolean = () => probe(), runFirst = true): PollLoop {
  let stopped = false
  let timer: NodeJS.Timeout | null = null
  const next = (): void => {
    if (stopped) return
    timer = setTimeout(() => void cycle(), nextDelay(baseMs, visible()))
    timer.unref?.()
  }
  const cycle = async (): Promise<void> => {
    try { await run() } catch (error) { console.warn('Watcher poll failed', error) }
    next()
  }
  if (runFirst) void cycle()
  else next()
  return { stop: () => { stopped = true; if (timer) clearTimeout(timer); timer = null } }
}
