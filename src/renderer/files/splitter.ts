import { h } from '../dom'

const KEY_STEP = 16
const KEY_STEP_FAST = 64

export interface SplitterOptions {
  label: string
  /** Tells the two apart in CSS. */
  name: 'explorer' | 'inspector'
  /** The current width in pixels. */
  get(): number
  /** Applies a width while dragging (cheap, no saving). */
  apply(width: number): void
  /** The drag or key press is over: keep this width. */
  commit(width: number): void
  min: number
  max: number
  fallback: number
  /** The handle sits left of the column it resizes, so dragging right shrinks it. */
  grows: 'right' | 'left'
}

/** A draggable, keyboard-reachable vertical divider between two columns. */
export function createSplitter(options: SplitterOptions): HTMLElement {
  const clamp = (width: number): number => Math.min(Math.max(Math.round(width), options.min), options.max)
  const el = h('div', { class: `files-splitter files-splitter-${options.name}`, role: 'separator', 'aria-orientation': 'vertical', 'aria-label': options.label, tabindex: '0' })
  const sync = (width: number): void => {
    el.setAttribute('aria-valuenow', String(width))
    el.setAttribute('aria-valuemin', String(options.min))
    el.setAttribute('aria-valuemax', String(options.max))
  }
  const set = (width: number, commit: boolean): void => {
    const next = clamp(width)
    options.apply(next)
    sync(next)
    if (commit) options.commit(next)
  }
  sync(clamp(options.get()))
  let startX = 0
  let startWidth = 0
  let frame = 0
  let pending = 0
  const sign = options.grows === 'right' ? 1 : -1
  el.addEventListener('pointerdown', (event) => {
    if (event.button !== 0) return
    event.preventDefault()
    startX = event.clientX
    startWidth = options.get()
    pending = startWidth
    el.setPointerCapture(event.pointerId)
    el.classList.add('dragging')
  })
  el.addEventListener('pointermove', (event) => {
    if (!el.hasPointerCapture(event.pointerId)) return
    pending = startWidth + (event.clientX - startX) * sign * (document.dir === 'rtl' ? -1 : 1)
    if (frame) return
    frame = requestAnimationFrame(() => {
      frame = 0
      set(pending, false)
    })
  })
  const end = (event: PointerEvent): void => {
    if (!el.hasPointerCapture(event.pointerId)) return
    el.releasePointerCapture(event.pointerId)
    el.classList.remove('dragging')
    if (frame) cancelAnimationFrame(frame)
    frame = 0
    set(pending, true)
  }
  el.addEventListener('pointerup', end)
  el.addEventListener('pointercancel', end)
  el.addEventListener('dblclick', () => set(options.fallback, true))
  el.addEventListener('keydown', (event) => {
    const step = event.shiftKey ? KEY_STEP_FAST : KEY_STEP
    const dir = document.dir === 'rtl' ? -1 : 1
    let delta = 0
    if (event.key === 'ArrowLeft') delta = -step * dir
    else if (event.key === 'ArrowRight') delta = step * dir
    else if (event.key === 'Home') return void (event.preventDefault(), set(options.min, true))
    else if (event.key === 'End') return void (event.preventDefault(), set(options.max, true))
    else return
    event.preventDefault()
    set(options.get() + delta * sign, true)
  })
  return el
}
