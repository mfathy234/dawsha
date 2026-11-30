import type { Terminal } from '@xterm/xterm'

/** The part of xterm's DOM renderer this guard reaches into; xterm 6 offers no public hook for it. */
interface WidthCache {
  _measure(text: string, variant: number): number
}

const GUARDED = Symbol('dawsha.measureGuard')

type GuardedCache = WidthCache & { [GUARDED]?: true }

function widthCacheOf(term: Terminal): GuardedCache | null {
  const core = (term as unknown as { _core?: { _renderService?: { _renderer?: { value?: { _widthCache?: unknown } } } } })._core
  const cache = core?._renderService?._renderer?.value?._widthCache
  if (!cache || typeof (cache as WidthCache)._measure !== 'function') return null
  return cache as GuardedCache
}

/**
 * Stops xterm's DOM renderer measuring glyphs while the terminal is hidden.
 *
 * A hidden terminal sits under `display: none`, so each measurement reads a width of 0. xterm never caches a 0, so
 * a redraw there (the resize it queues when the WebGL renderer is dropped) measures every cell again: tens of
 * thousands of forced style and layout passes, which froze the window for 5 to 18 seconds. While hidden, the guard
 * answers 0 without touching the page; 0 is still not cached, so the real widths are measured once it shows.
 *
 * Call it again whenever xterm may have created a new DOM renderer. Returns whether a DOM renderer was guarded.
 */
export function guardHiddenMeasure(term: Terminal, isVisible: () => boolean): boolean {
  const cache = widthCacheOf(term)
  if (!cache) return false
  if (cache[GUARDED]) return true
  const measure = cache._measure.bind(cache)
  cache._measure = (text: string, variant: number): number => (isVisible() ? measure(text, variant) : 0)
  cache[GUARDED] = true
  return true
}
