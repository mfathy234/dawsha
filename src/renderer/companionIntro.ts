import { h } from './dom'

export const INTRO_STEPS: readonly string[] = [
  'Hi, I am Pip! I live down here and keep you company.',
  'I watch your sessions. I hop when one finishes and bark when one needs you.',
  'I notice when you type, too. Pet me, or drag me anywhere you like.',
  'Right-click me for options. To send me home, turn me off in Settings, then Companion.'
]

export const INTRO_PEEK_MS = 900
export const INTRO_FIRST_STEP_MS = 2700

/** What the first meeting asks of the puppy; the companion supplies the body. */
export interface IntroHost {
  reduced(): boolean
  /** Puts the puppy just past the window edge, ready to peek in. */
  peek(): void
  /** Sends it trotting to its own spot. */
  trot(): void
  /** A step is on screen: step 0 is the wave. */
  step(index: number): void
  /** The meeting is over; `finished` is true when the owner read it to the end. */
  end(finished: boolean): void
}

/** The first meeting: the puppy peeks in, trots to its spot, waves, then a short card says what it does. */
export class CompanionIntro {
  readonly el: HTMLElement
  private readonly text = h('p', { class: 'companion-card-text' })
  private readonly count = h('span', { class: 'companion-card-count' })
  private readonly next = h('button', { class: 'btn primary', type: 'button', id: 'companion-intro-next', onClick: () => this.advance() }, 'Next')
  private timers: number[] = []
  private index = -1
  private running = false
  private returnTo: HTMLElement | null = null

  constructor(private readonly host: IntroHost) {
    this.el = h('div', { class: 'companion-card', id: 'companion-intro', 'aria-label': 'Meet your companion', hidden: true },
      this.text,
      h('div', { class: 'companion-card-foot' },
        this.count,
        h('span', { class: 'companion-card-actions' }, h('button', { class: 'btn ghost', type: 'button', id: 'companion-intro-skip', onClick: () => this.stop(false) }, 'Skip'), this.next)))
  }

  get active(): boolean { return this.running }

  start(): void {
    this.stop(false, true)
    this.running = true
    this.host.peek()
    this.later(() => this.host.trot(), INTRO_PEEK_MS)
    this.later(() => this.show(0), INTRO_FIRST_STEP_MS)
  }

  stop(finished: boolean, silent = false): void {
    const was = this.running
    this.timers.forEach((timer) => window.clearTimeout(timer))
    this.timers = []
    this.running = false
    this.index = -1
    this.el.hidden = true
    this.el.removeAttribute('role')
    const back = this.returnTo
    this.returnTo = null
    if (was && back?.isConnected) back.focus()
    if (was && !silent) this.host.end(finished)
  }

  private advance(): void {
    if (this.index >= INTRO_STEPS.length - 1) this.stop(true)
    else this.show(this.index + 1)
  }

  private show(index: number): void {
    this.index = index
    this.text.textContent = INTRO_STEPS[index] ?? ''
    this.count.textContent = `${index + 1} of ${INTRO_STEPS.length}`
    this.next.textContent = index === INTRO_STEPS.length - 1 ? 'Got it' : 'Next'
    this.el.setAttribute('role', 'dialog')
    this.el.hidden = false
    if (!this.returnTo && document.activeElement instanceof HTMLElement) this.returnTo = document.activeElement
    this.next.focus()
    this.host.step(index)
  }

  private later(run: () => void, ms: number): void {
    const wait = this.host.reduced() ? Math.min(ms, 200) : ms
    this.timers.push(window.setTimeout(run, wait))
  }
}
