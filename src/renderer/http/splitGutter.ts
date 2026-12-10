import { h } from '../dom'
import { httpUi, MAX_SPLIT, MIN_SPLIT } from './httpState'

const STEP = 0.03

export function applyRatio(split: HTMLElement, ratio: number): void {
  split.dataset.ratio = String(ratio)
  split.style.setProperty('--hx-req', `${ratio}fr`)
  split.style.setProperty('--hx-res', `${1 - ratio}fr`)
}

const clamp = (value: number): number => Math.min(MAX_SPLIT, Math.max(MIN_SPLIT, value))

/** The handle between the request and the response: drag it, or use the arrow keys, and the ratio is kept. */
export function splitGutter(split: HTMLElement): HTMLElement {
  const gutter = h('div', { class: 'hx-gutter', role: 'separator', tabindex: '0', 'aria-label': 'Resize the request and response', 'aria-valuemin': String(Math.round(MIN_SPLIT * 100)), 'aria-valuemax': String(Math.round(MAX_SPLIT * 100)) })
  const set = (ratio: number): void => httpUi.set({ split: clamp(ratio) }, 'tabs')
  const sync = (): void => {
    gutter.setAttribute('aria-orientation', httpUi.state.layout === 'side' ? 'vertical' : 'horizontal')
    gutter.setAttribute('aria-valuenow', String(Math.round(httpUi.state.split * 100)))
  }
  httpUi.subscribe(sync)
  sync()
  gutter.addEventListener('pointerdown', (event) => {
    event.preventDefault()
    gutter.setPointerCapture(event.pointerId)
    gutter.classList.add('dragging')
    const move = (next: PointerEvent): void => {
      const box = split.getBoundingClientRect()
      const side = httpUi.state.layout === 'side'
      const rtl = getComputedStyle(split).direction === 'rtl'
      const along = side ? (rtl ? box.right - next.clientX : next.clientX - box.left) : next.clientY - box.top
      applyRatio(split, clamp(along / (side ? box.width : box.height)))
    }
    const done = (): void => {
      gutter.classList.remove('dragging')
      gutter.removeEventListener('pointermove', move)
      gutter.removeEventListener('pointerup', done)
      gutter.removeEventListener('pointercancel', done)
      set(Number(split.dataset.ratio) || httpUi.state.split)
    }
    gutter.addEventListener('pointermove', move)
    gutter.addEventListener('pointerup', done)
    gutter.addEventListener('pointercancel', done)
  })
  gutter.addEventListener('keydown', (event) => {
    const side = httpUi.state.layout === 'side'
    const less = side ? 'ArrowLeft' : 'ArrowUp'
    const more = side ? 'ArrowRight' : 'ArrowDown'
    if (event.key === less) { event.preventDefault(); set(httpUi.state.split - STEP) }
    else if (event.key === more) { event.preventDefault(); set(httpUi.state.split + STEP) }
    else if (event.key === 'Home') { event.preventDefault(); set(0.5) }
  })
  gutter.addEventListener('dblclick', () => set(0.5))
  return gutter
}
