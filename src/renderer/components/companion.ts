import idleSvg from '../assets/companion/idle.svg?raw'
import workingSvg from '../assets/companion/working.svg?raw'
import waitingSvg from '../assets/companion/waiting.svg?raw'
import doneSvg from '../assets/companion/done.svg?raw'
import sleepingSvg from '../assets/companion/sleeping.svg?raw'
import heldSvg from '../assets/companion/held.svg?raw'
import bowSvg from '../assets/companion/acc-bow.svg?raw'
import capSvg from '../assets/companion/acc-cap.svg?raw'
import glassesSvg from '../assets/companion/acc-glasses.svg?raw'
import scarfSvg from '../assets/companion/acc-scarf.svg?raw'
import headphonesSvg from '../assets/companion/acc-headphones.svg?raw'
import partyHatSvg from '../assets/companion/acc-party-hat.svg?raw'
import {
  COMPANION_ACCESSORIES, COMPANION_PALETTES, COMPANION_PIXELS, moodFor, normalizeCompanionPoint,
  companionCursorPosition, positionCompanion, PALETTE_COLOURS,
  type CompanionAccessory, type CompanionMood, type CompanionSessionView, type CompanionSettings
} from '../../shared/companion'
import { focusPaneFromNotification, openSettings, saveSettings } from '../actions'
import { companionSounds } from '../companionSound'
import { derivePanes } from '../derive'
import { h } from '../dom'
import { openMenu } from '../http/menus'
import { store, type AppState } from '../state'
import './companion.css'

const MOODS: Readonly<Record<CompanionMood, string>> = { idle: idleSvg, working: workingSvg, waiting: waitingSvg, done: doneSvg, sleeping: sleepingSvg, held: heldSvg, focused: workingSvg }
const ACCESSORIES: Readonly<Record<Exclude<CompanionAccessory, 'none'>, string>> = { bow: bowSvg, cap: capSvg, glasses: glassesSvg, scarf: scarfSvg, headphones: headphonesSvg, 'party-hat': partyHatSvg }
const MOOD_TEXT: Readonly<Record<CompanionMood, string>> = { idle: 'Nothing running', working: 'Sessions are working', waiting: 'A session needs you', done: 'A session finished', sleeping: 'Asleep: nothing has run for a while', held: '', focused: 'Happy to see you typing' }
const DONE_MS = 4000
const TICK_MS = 30_000
export const ACCESSORY_LABELS: Readonly<Record<CompanionAccessory, string>> = { none: 'None', bow: 'Bow', cap: 'Cap', glasses: 'Glasses', scarf: 'Scarf', headphones: 'Headphones', 'party-hat': 'Party hat' }
export const PALETTE_LABELS = { mint: 'Mint', sky: 'Sky', peach: 'Peach', lilac: 'Lilac', graphite: 'Graphite' } as const

export function setCompanion(patch: Partial<CompanionSettings>): void {
  const companion = { ...store.state.settings.companion, ...patch }
  store.set((s) => ({ ...s, settings: { ...s.settings, companion } }))
  void saveSettings({ companion })
}

/** The puppy along the bottom edge. Off by default; everything it does is driven by session state. */
export class Companion {
  readonly el = h('button', { type: 'button', class: 'companion', id: 'companion', hidden: true })
  private readonly art = h('span', { class: 'companion-art', 'aria-hidden': 'true' })
  private readonly accessory = h('span', { class: 'companion-acc', 'aria-hidden': 'true' })
  private mood: CompanionMood | null = null
  private shownAccessory: CompanionAccessory | null = null
  private lastActiveAt = Date.now()
  private doneUntil = 0
  private needing = new Set<string>()
  private finished = new Set<string>()
  private waitingPane: string | null = null
  private dragging: { pointerX: number; pointerY: number; left: number; top: number; moved: boolean } | null = null
  private settings: CompanionSettings | null = null
  private timer: number | undefined
  private focusedUntil = 0
  private focusTimer: number | undefined
  private cursorPosition: { left: number; top: number } | null = null
  private pendingPointer: { x: number; y: number } | null = null
  private pointerFrame: number | null = null
  private readonly motionPreference = window.matchMedia('(prefers-reduced-motion: reduce)')

  constructor() {
    this.el.append(this.art, this.accessory)
    this.el.addEventListener('click', () => this.onClick())
    this.el.addEventListener('contextmenu', (event) => { event.preventDefault(); this.menu() })
    this.el.addEventListener('pointerdown', (event) => this.startDrag(event))
    window.addEventListener('resize', () => this.place())
    document.addEventListener('keydown', (event) => this.onTyping(event), true)
    document.addEventListener('pointermove', (event) => this.followPointer(event), { passive: true })
    this.motionPreference.addEventListener('change', (event) => {
      this.el.classList.toggle('following', !event.matches && this.settings?.followCursor === true)
      if (event.matches && this.pointerFrame !== null) {
        window.cancelAnimationFrame(this.pointerFrame)
        this.pointerFrame = null
        this.pendingPointer = null
      }
    })
  }

  update(state: AppState): void {
    const settings = state.settings.companion
    this.settings = settings
    this.el.hidden = !settings.enabled
    this.el.classList.toggle('following', settings.followCursor && !this.motionPreference.matches)
    if (!settings.enabled) { window.clearInterval(this.timer); this.timer = undefined; return }
    this.timer ??= window.setInterval(() => this.update(store.state), TICK_MS)
    const [body, shade, accent, ink, cheek] = PALETTE_COLOURS[settings.palette]
    const size = COMPANION_PIXELS[settings.size]
    this.el.style.cssText = `--pet-body:${body};--pet-shade:${shade};--pet-accent:${accent};--pet-ink:${ink};--pet-cheek:${cheek};--pet-size:${size}px`
    this.place()
    this.react(state, settings)
  }

  private react(state: AppState, settings: CompanionSettings): void {
    const now = Date.now()
    const sessions: CompanionSessionView[] = derivePanes(state).filter((view) => view.agent !== 'shell').map((view) => ({ id: view.pane.id, busy: view.status === 'busy', needsYou: view.attention === 'needs' }))
    if (sessions.some((s) => s.busy || s.needsYou)) this.lastActiveAt = now
    const needing = new Set(sessions.filter((s) => s.needsYou).map((s) => s.id))
    const finished = new Set(derivePanes(state).filter((view) => view.attention === 'done').map((view) => view.pane.id))
    const newlyNeeding = [...needing].some((id) => !this.needing.has(id))
    const newlyDone = [...finished].some((id) => !this.finished.has(id))
    this.needing = needing
    this.finished = finished
    this.waitingPane = [...needing][0] ?? null
    if (!settings.reacts) return this.show(now < this.focusedUntil ? 'focused' : 'idle', settings.accessory)
    if (newlyDone) { this.doneUntil = now + DONE_MS; window.setTimeout(() => this.update(store.state), DONE_MS + 50) }
    if (settings.sound && newlyNeeding) companionSounds.needs()
    else if (settings.sound && newlyDone) companionSounds.done()
    const lasting = moodFor(sessions, this.lastActiveAt, now)
    const mood = this.dragging?.moved ? 'held' : lasting !== 'waiting' && now < this.doneUntil ? 'done' : lasting === 'waiting' ? lasting : now < this.focusedUntil ? 'focused' : lasting
    this.show(mood, settings.accessory)
  }

  private show(mood: CompanionMood, accessory: CompanionAccessory): void {
    if (mood !== this.mood) {
      this.mood = mood
      this.art.innerHTML = MOODS[mood]
      this.el.dataset.mood = mood
      this.el.classList.remove('hop')
      if (mood === 'waiting' || mood === 'done') { void this.el.offsetWidth; this.el.classList.add('hop') }
    }
    const worn = mood === 'sleeping' ? 'none' : accessory
    if (worn !== this.shownAccessory) {
      this.shownAccessory = worn
      this.accessory.innerHTML = worn === 'none' ? '' : ACCESSORIES[worn]
    }
    const label = mood === 'waiting' ? 'Dawsha companion: a session needs you. Click to open it.' : `Dawsha companion: ${MOOD_TEXT[mood].toLowerCase()}. Right-click for options.`
    this.el.setAttribute('aria-label', label)
    this.el.title = mood === 'waiting' ? 'A session needs you. Click to open it.' : MOOD_TEXT[mood]
  }

  private place(): void {
    if (!this.settings) return
    const size = COMPANION_PIXELS[this.settings.size]
    const viewport = { width: window.innerWidth, height: window.innerHeight }
    if (this.settings.followCursor && this.cursorPosition) {
      const normalized = normalizeCompanionPoint(this.cursorPosition, viewport, size)
      this.cursorPosition = positionCompanion(normalized, viewport, size)
      this.el.style.left = `${this.cursorPosition.left}px`
      this.el.style.top = `${this.cursorPosition.top}px`
      return
    }
    if (!this.settings.followCursor) this.cursorPosition = null
    const point = positionCompanion(this.settings, viewport, size)
    this.el.style.left = `${point.left}px`
    this.el.style.top = `${point.top}px`
    const normalized = normalizeCompanionPoint(point, { width: window.innerWidth, height: window.innerHeight }, size)
    if (normalized.x !== this.settings.x || normalized.y !== this.settings.y) setCompanion(normalized)
  }

  private onClick(): void {
    if (this.dragging?.moved) return
    if (this.waitingPane) return focusPaneFromNotification(this.waitingPane)
    this.el.classList.remove('hop')
    void this.el.offsetWidth
    this.el.classList.add('hop')
    if (this.mood === 'sleeping') { this.lastActiveAt = Date.now(); this.update(store.state) }
  }

  private startDrag(event: PointerEvent): void {
    if (event.button !== 0) return
    if (this.pointerFrame !== null) window.cancelAnimationFrame(this.pointerFrame)
    this.pointerFrame = null
    this.pendingPointer = null
    const rect = this.el.getBoundingClientRect()
    if (this.settings?.followCursor) {
      this.el.classList.remove('following')
      this.el.style.left = `${rect.left}px`
      this.el.style.top = `${rect.top}px`
    }
    this.cursorPosition = { left: rect.left, top: rect.top }
    this.dragging = { pointerX: event.clientX, pointerY: event.clientY, left: rect.left, top: rect.top, moved: false }
    this.el.setPointerCapture(event.pointerId)
    const move = (e: PointerEvent): void => {
      if (!this.dragging || !this.settings) return
      if (!this.dragging.moved && Math.hypot(e.clientX - this.dragging.pointerX, e.clientY - this.dragging.pointerY) < 4) return
      if (!this.dragging.moved) { this.dragging.moved = true; this.show('held', this.settings.accessory) }
      const size = COMPANION_PIXELS[this.settings.size]
      const left = Math.min(Math.max(8, window.innerWidth - size - 8), Math.max(8, this.dragging.left + e.clientX - this.dragging.pointerX))
      const top = Math.min(Math.max(8, window.innerHeight - size - 8), Math.max(8, this.dragging.top + e.clientY - this.dragging.pointerY))
      this.el.style.left = `${left}px`
      this.el.style.top = `${top}px`
      this.cursorPosition = { left, top }
    }
    const up = (e: PointerEvent): void => {
      this.el.removeEventListener('pointermove', move)
      this.el.removeEventListener('pointerup', up)
      this.el.removeEventListener('pointercancel', up)
      const moved = this.dragging?.moved === true
      if (moved && this.settings) {
        const size = COMPANION_PIXELS[this.settings.size]
        const rect = this.el.getBoundingClientRect()
        setCompanion(normalizeCompanionPoint({ left: rect.left, top: rect.top }, { width: window.innerWidth, height: window.innerHeight }, size))
      }
      // The click that ends a drag is not a click on the puppy.
      window.setTimeout(() => { this.dragging = null; this.update(store.state) }, 0)
    }
    this.el.addEventListener('pointermove', move)
    this.el.addEventListener('pointerup', up)
    this.el.addEventListener('pointercancel', up)
  }

  private onTyping(event: KeyboardEvent): void {
    if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey || this.el.contains(event.target as Node)) return
    const target = event.target
    if (!(target instanceof HTMLElement) || !target.closest('input, textarea, [contenteditable="true"], .xterm, .monaco-editor')) return
    if (event.key.length !== 1 && !['Backspace', 'Enter', ' '].includes(event.key)) return
    this.focusedUntil = Date.now() + 1800
    window.clearTimeout(this.focusTimer)
    this.focusTimer = window.setTimeout(() => this.update(store.state), 1850)
    this.update(store.state)
  }

  private followPointer(event: PointerEvent): void {
    if (!this.settings || this.el.hidden || this.dragging) return
    const target = event.target
    if (target instanceof Element && target.closest('.hx-menu, .popover, [role="dialog"]')) return
    const rect = this.el.getBoundingClientRect()
    const dx = Math.max(-1, Math.min(1, (event.clientX - (rect.left + rect.width / 2)) / Math.max(rect.width, 1)))
    const dy = Math.max(-1, Math.min(1, (event.clientY - (rect.top + rect.height / 2)) / Math.max(rect.height, 1)))
    this.el.style.setProperty('--pet-look-x', `${dx * 2}px`)
    this.el.style.setProperty('--pet-look-y', `${dy * 1.5}px`)
    if (this.el.matches(':hover')) this.el.classList.add('curious')
    else this.el.classList.remove('curious')
    if (!this.settings.followCursor || this.motionPreference.matches) return
    this.pendingPointer = { x: event.clientX, y: event.clientY }
    if (this.pointerFrame !== null) return
    this.pointerFrame = window.requestAnimationFrame(() => {
      this.pointerFrame = null
      const cursor = this.pendingPointer
      this.pendingPointer = null
      if (!cursor || !this.settings?.followCursor || this.motionPreference.matches || this.dragging) return
      this.cursorPosition = companionCursorPosition(cursor, { width: window.innerWidth, height: window.innerHeight }, COMPANION_PIXELS[this.settings.size])
      this.el.style.left = `${this.cursorPosition.left}px`
      this.el.style.top = `${this.cursorPosition.top}px`
    })
  }

  private menu(): void {
    const settings = this.settings
    if (!settings) return
    openMenu(this.el, [
      { title: 'Colour' },
      ...COMPANION_PALETTES.map((palette) => ({ id: `companion-palette-${palette}`, label: PALETTE_LABELS[palette], tick: settings.palette === palette, onSelect: () => setCompanion({ palette }) })),
      { separator: true },
      { title: 'Wearing' },
      ...COMPANION_ACCESSORIES.map((accessory) => ({ id: `companion-acc-${accessory}`, label: ACCESSORY_LABELS[accessory], tick: settings.accessory === accessory, onSelect: () => setCompanion({ accessory }) })),
      { separator: true },
      { id: 'companion-sound', label: 'Sound', tick: settings.sound, onSelect: () => setCompanion({ sound: !settings.sound }) },
      { id: 'companion-follow-cursor', label: 'Follow cursor', tick: settings.followCursor, onSelect: () => {
        if (settings.followCursor) {
          const size = COMPANION_PIXELS[settings.size]
          const rect = this.el.getBoundingClientRect()
          const position = normalizeCompanionPoint({ left: rect.left, top: rect.top }, { width: window.innerWidth, height: window.innerHeight }, size)
          this.cursorPosition = null
          setCompanion({ followCursor: false, ...position })
        } else setCompanion({ followCursor: true })
      } },
      { id: 'companion-settings', label: 'Companion settings…', onSelect: () => openSettings('appearance') },
      { id: 'companion-off', label: 'Turn off the companion', onSelect: () => setCompanion({ enabled: false }) }
    ], 200)
  }
}
