import { HEART_SVG } from './companionArt'
import { h } from './dom'

const MAX_EFFECTS = 40
const CONFETTI = ['#34d399', '#72b4ff', '#ffa54f', '#ff9fb2', '#c4b5fd']
const rand = (low: number, high: number): number => low + Math.random() * (high - low)

/** Short-lived hearts, confetti and sleepy z's that float above the puppy. They are removed when their animation is over. */
export class CompanionEffects {
  private readonly timers = new Set<number>()

  constructor(private readonly layer: HTMLElement, private readonly size: () => number, private readonly reduced: () => boolean) {}

  hearts(count: number): void {
    for (let i = 0; i < count; i++) this.later(() => this.spawn(`<div class="companion-heart" style="--dx:${rand(-24, 24).toFixed(0)}px">${HEART_SVG}</div>`, rand(-0.3, 0.3) * this.size(), 0.2 * this.size(), 1400), this.reduced() ? 0 : i * 110)
  }

  confetti(): void {
    if (this.reduced()) return
    for (let i = 0; i < 28; i++) {
      const style = `background:${CONFETTI[i % CONFETTI.length]};--dx:${rand(-130, 130).toFixed(0)}px;--dy:${rand(-150, 50).toFixed(0)}px;--rot:${rand(-360, 360).toFixed(0)}deg`
      this.spawn(`<i class="companion-confetti" style="${style}"></i>`, 0, 0.3 * this.size(), 1400)
    }
  }

  zzz(): void {
    if (this.reduced()) return
    this.spawn('<span class="companion-zzz">z</span>', 0.25 * this.size(), 0.45 * this.size(), 2400)
  }

  clear(): void {
    for (const timer of this.timers) window.clearTimeout(timer)
    this.timers.clear()
    this.layer.replaceChildren()
  }

  private spawn(markup: string, dx: number, top: number, life: number): void {
    if (this.layer.childElementCount >= MAX_EFFECTS) return
    const node = h('span', { class: 'companion-fx-item', 'aria-hidden': 'true' })
    node.innerHTML = markup
    node.style.left = `${this.size() / 2 + dx}px`
    node.style.top = `${top}px`
    this.layer.append(node)
    this.later(() => node.remove(), this.reduced() ? 650 : life)
  }

  private later(run: () => void, ms: number): void {
    const timer = window.setTimeout(() => { this.timers.delete(timer); run() }, ms)
    this.timers.add(timer)
  }
}
