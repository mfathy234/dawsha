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

/**
 * Handles a lost WebGL context (sleep and wake, a GPU driver reset). xterm falls back to its DOM renderer; without
 * the measure guard every hidden pane that keeps streaming forces thousands of layout passes, which pegged the
 * window at a full core for minutes. A pane still on screen gets WebGL back after a short wait; a hidden one gets
 * it when it is shown again.
 */
export function recoverFromContextLoss(renderer: LostRenderer, schedule: Schedule = (run, ms) => setTimeout(run, ms)): void {
  renderer.dispose()
  renderer.release()
  renderer.guard()
  schedule(() => { if (renderer.visible()) renderer.reload() }, WEBGL_RETRY_MS)
}
