import {
  COMPANION_PIXELS, moodFor, normalizeCompanionPoint, positionCompanion,
  type CompanionAccessory, type CompanionMood, type CompanionSessionView, type CompanionSettings
} from '../../shared/companion'
import { parsePermissionDetail } from '../../shared/permissionPrompt'
import {
  askText, buildRecap, FOCUS_MS, focusActive, focusLabel, focusLeft, focusProgress, inQuietHours, minuteOfDay, nudgeDue, nudgeText, pipMenu, RECAP_AWAY_MIN_MS, walkSpot,
  type PipEvent, type PipMenuId, type StillWaiting
} from '../../shared/pip'
import {
  bodyMoving, clamp, easeLook, headTilt, hop, lookSettled, lookVector, newBody, settle, squashScale, squish, stepBody,
  type Body, type MotionPoint
} from '../../shared/companionMotion'
import { answerPermission, focusNextAttention, focusPaneFromNotification, openQuickPick, permissionTail, saveSettings } from '../actions'
import { api } from '../api'
import { openCustomizePip, paletteVars } from '../companionCustomize'
import { CompanionNote } from '../companionNote'
import { artFor, artKey, renderAccessory, renderPuppy, type ArtState } from '../companionArt'
import { CompanionEffects } from '../companionFx'
import { CompanionIntro, type IntroHost } from '../companionIntro'
import { companionSounds } from '../companionSound'
import { derivePanes } from '../derive'
import { releaseHeld } from '../pipFocus'
import { syncMissionWatch } from '../pipMissions'
import { bumpPip, logPipEvent, onPipEvent, pipEvents, pipSnapshot, publishPipMood } from '../pipState'
import { installedAgent, switchRelay } from '../relayActions'
import { h } from '../dom'
import { openMenu, type MenuEntry } from '../http/menus'
import { store, type AppState } from '../state'
import './companion.css'

const MOOD_TEXT: Readonly<Record<CompanionMood, string>> = { idle: 'Nothing running', working: 'Sessions are working', waiting: 'A session needs you', done: 'A session finished', sleeping: 'Asleep: nothing has run for a while', held: '', focused: 'Happy to see you typing' }
const DONE_MS = 4000
const TICK_MS = 30_000
const NAP_AFTER_MS = 45_000
const YAWN_MS = 1800
const TYPING_MS = 1800
const INTRO_DELAY_MS = 1200
const NUZZLE_AFTER_MS = 800
const ASK_PRIORITY = 3
const RECAP_PRIORITY = 2
const NUDGE_PRIORITY = 1
const RECAP_TTL_MS = 45_000
const NUDGE_AGENT = 'codex'
const DAY_MS = 24 * 60 * 60_000
const DRAG_START_PX = 5
const OVERLAYS = '.overlay, .whats-new-overlay, .tour-card, .onboarding, [role="dialog"]:not(#companion-intro), [role="alertdialog"]'
export const ACCESSORY_LABELS: Readonly<Record<CompanionAccessory, string>> = { none: 'None', bow: 'Bow', cap: 'Cap', glasses: 'Glasses', scarf: 'Scarf', headphones: 'Headphones', 'party-hat': 'Party hat' }
export const PALETTE_LABELS = { mint: 'Mint', sky: 'Sky', peach: 'Peach', lilac: 'Lilac', graphite: 'Graphite' } as const

export function setCompanion(patch: Partial<CompanionSettings>): void {
  const companion = { ...store.state.settings.companion, ...patch }
  store.set((s) => ({ ...s, settings: { ...s.settings, companion } }))
  void saveSettings({ companion })
}

/** Turns the companion on if needed and plays the first meeting again. */
export function replayCompanionIntro(): void {
  setCompanion({ enabled: true, introSeen: false })
}

let active: Companion | null = null

/** On Home, Pip walks to its card: where its feet should stand (window pixels), or null to go back to its own spot. */
export function setCompanionNest(rect: { left: number; top: number; width: number; height: number } | null): void {
  active?.setNest(rect)
}

interface Drag { sx: number; sy: number; gx: number; gy: number; moved: boolean; lastAt: number; vx: number; vy: number }

/**
 * Pip, the chibi pup. It sits where the owner put it and never walks after the cursor; its eyes and head follow the cursor instead.
 * One animation frame loop runs only while something moves, and every frame writes styles without reading layout.
 */
export class Companion {
  private readonly layer = h('div', { class: 'companion-layer', id: 'companion-layer', hidden: true })
  readonly el = this.layer
  private readonly button = h('button', { type: 'button', class: 'companion', id: 'companion' })
  private readonly squash = h('span', { class: 'companion-sq' })
  private readonly lean = h('span', { class: 'companion-lean' })
  private readonly art = h('span', { class: 'companion-art', 'aria-hidden': 'true' })
  private readonly accessory = h('span', { class: 'companion-acc', 'aria-hidden': 'true' })
  private readonly shadow = h('span', { class: 'companion-shadow', 'aria-hidden': 'true' })
  private readonly bubble = h('button', { type: 'button', class: 'companion-bubble', id: 'companion-bubble', tabindex: -1 })
  private readonly fxLayer = h('span', { class: 'companion-fx', 'aria-hidden': 'true' })
  private readonly note = new CompanionNote()
  private readonly timer = h('div', { class: 'companion-timer', id: 'companion-timer', hidden: true, role: 'timer' })
  private readonly timerLabel = h('span', { class: 'companion-timer-label' })
  private readonly timerBar = h('i')
  private readonly effects = new CompanionEffects(this.fxLayer, () => this.size, () => this.reduce)
  private readonly intro = new CompanionIntro(this.introHost())
  private readonly motion = window.matchMedia('(prefers-reduced-motion: reduce)')
  private settings: CompanionSettings | null = null
  private size = COMPANION_PIXELS.medium
  private viewport = { width: window.innerWidth, height: window.innerHeight }
  private body: Body = newBody(0, 0)
  private home: MotionPoint = { x: 0, y: 0 }
  private introSpot: MotionPoint | null = null
  private placed = false
  private cursor: MotionPoint | null = null
  private look: MotionPoint = { x: 0, y: 0 }
  private tilt = 0
  private reduce = this.motion.matches
  private frame: number | null = null
  private lastFrame = 0
  private mood: CompanionMood | null = null
  private shownArt = ''
  private shownAccessory: CompanionAccessory | null = null
  private lastActiveAt = Date.now()
  private lastInput = Date.now()
  private nap: 'awake' | 'yawn' | 'asleep' = 'awake'
  private napTimer: number | undefined
  private zzzTimer: number | undefined
  private doneUntil = 0
  private focusedUntil = 0
  private happyUntil = 0
  private confusedUntil = 0
  private barkUntil = 0
  private introWave: boolean | null = null
  private needing = new Set<string>()
  private finished = new Set<string>()
  private waitingPane: string | null = null
  private waitingTitle = ''
  private backspaces: number[] = []
  private drag: Drag | null = null
  private suppressClick = false
  private hovering = false
  private nuzzleTimer: number | undefined
  private nuzzleHearts: number | undefined
  private nuzzleAt: MotionPoint | null = null
  private tickTimer: number | undefined
  private introRetry: number | undefined
  private bubbleTimer: number | undefined
  private timedBubble = false
  private focusTimer: number | undefined
  private readonly pulses = new Map<string, number>()
<<<<<<< HEAD
  private nest: MotionPoint | null = null
=======
  private walkAt: MotionPoint | null = null
  private napping = false
  private quiet = false
  private focusTick: number | undefined
  private awaySince: number | null = null
  private readonly needSince = new Map<string, { since: number; name: string }>()
  private readonly nudged = new Set<string>()
  private askedFor: string | null = null
  private askDetail: { text: string; canAllow: boolean } | null = null
  private walkCheckedAt = 0
  private askDismissed: string | null = null
>>>>>>> feat/1165-companion

  constructor() {
    this.timer.append(this.timerLabel, h('span', { class: 'companion-timer-bar stripe-bar' }, this.timerBar))
    this.squash.append(this.lean)
    this.lean.append(this.art, this.accessory)
    this.button.append(this.squash)
    this.layer.append(this.shadow, this.button, this.timer, this.note.el, this.bubble, this.fxLayer, this.intro.el)
    this.listen()
    active = this
  }

  setNest(rect: { left: number; top: number; width: number; height: number } | null): void {
    const next = rect ? { x: Math.round(rect.left + rect.width / 2), y: Math.round(rect.top + rect.height) } : null
    if (next?.x === this.nest?.x && next?.y === this.nest?.y) return
    this.nest = next
    this.wake()
  }

  private listen(): void {
    this.button.addEventListener('click', () => this.onClick())
    this.button.addEventListener('dblclick', () => this.onDoubleClick())
    this.button.addEventListener('contextmenu', (event) => { event.preventDefault(); this.menu() })
    this.button.addEventListener('pointerdown', (event) => this.startDrag(event))
    this.button.addEventListener('pointermove', (event) => this.dragMove(event))
    this.button.addEventListener('pointerup', (event) => this.endDrag(event))
    this.button.addEventListener('pointercancel', (event) => this.endDrag(event))
    this.button.addEventListener('pointerenter', () => this.hover(true))
    this.button.addEventListener('pointerleave', () => this.hover(false))
    this.bubble.addEventListener('click', () => { if (this.waitingPane) focusPaneFromNotification(this.waitingPane) })
    window.addEventListener('resize', () => { this.viewport = { width: window.innerWidth, height: window.innerHeight }; this.place(true); this.walkCheckedAt = 0; this.update(store.state) })
    document.addEventListener('keydown', (event) => this.onKey(event), true)
    document.addEventListener('pointermove', (event) => this.onPointer(event), { passive: true })
    document.addEventListener('pointerdown', () => this.onInput(), { passive: true, capture: true })
    document.documentElement.addEventListener('mouseleave', () => { this.cursor = null; this.wake() })
    document.addEventListener('visibilitychange', () => { if (document.hidden) this.stopFrames(); else this.wake() })
    this.motion.addEventListener('change', (event) => { this.reduce = event.matches; this.layer.classList.toggle('reduced', this.reduce); this.wake() })
    this.layer.classList.toggle('reduced', this.reduce)
    new MutationObserver(() => this.update(store.state)).observe(document.documentElement, { attributes: true, attributeFilter: ['data-accent'] })
    onPipEvent((event) => this.onPipEvent(event))
    api.onAway((change) => this.onAway(change))
  }

  update(state: AppState): void {
    const settings = state.settings.companion
    this.settings = settings
    this.layer.hidden = !settings.enabled
    if (!settings.enabled) return this.sleepSystems()
    this.tickTimer ??= window.setInterval(() => this.update(store.state), TICK_MS)
    this.size = COMPANION_PIXELS[settings.size]
    const vars: Record<string, string> = { ...paletteVars(settings, document.documentElement.dataset.accent), '--pet-size': `${this.size}px` }
    for (const [name, value] of Object.entries(vars)) this.layer.style.setProperty(name, value)
    this.quiet = inQuietHours(settings, minuteOfDay(new Date()))
    syncMissionWatch()
    this.syncFocus(settings)
    this.place(false)
    this.armNap()
    this.react(state, settings)
    this.maybeIntro(settings)
  }

  private sleepSystems(): void {
    window.clearInterval(this.focusTick)
    this.focusTick = undefined
    releaseHeld()
    this.note.hide()
    publishPipMood(null)
    window.clearInterval(this.tickTimer)
    this.tickTimer = undefined
    window.clearTimeout(this.napTimer)
    window.clearTimeout(this.introRetry)
    this.introRetry = undefined
    window.clearTimeout(this.nuzzleTimer)
    this.nuzzleTimer = undefined
    this.stopNuzzle()
    window.clearTimeout(this.focusTimer)
    this.focusTimer = undefined
    window.clearTimeout(this.bubbleTimer)
    this.bubbleTimer = undefined
    this.timedBubble = false
    this.stopZzz()
    this.intro.stop(false, true)
    this.effects.clear()
    this.stopFrames()
  }

  private react(state: AppState, settings: CompanionSettings): void {
    const now = Date.now()
    const views = derivePanes(state)
    const sessions: CompanionSessionView[] = views.filter((view) => view.agent !== 'shell').map((view) => ({ id: view.pane.id, busy: view.status === 'busy', needsYou: view.attention === 'needs' }))
    if (sessions.some((s) => s.busy || s.needsYou)) this.lastActiveAt = now
    const needing = new Set(sessions.filter((s) => s.needsYou).map((s) => s.id))
    const finished = new Set(views.filter((view) => view.attention === 'done').map((view) => view.pane.id))
    const newlyNeeding = [...needing].some((id) => !this.needing.has(id))
    const doneNow = [...finished].filter((id) => !this.finished.has(id))
    const newlyDone = doneNow.length > 0
    this.trackWaits(views, needing, now)
    for (const id of doneNow) {
      const view = views.find((candidate) => candidate.pane.id === id)
      if (view) logPipEvent({ type: 'finished', at: now, paneId: id, name: view.title, files: view.info.changes?.files ?? null })
    }
    this.needing = needing
    this.finished = finished
    this.waitingPane = [...needing][0] ?? null
    this.waitingTitle = views.find((view) => view.pane.id === this.waitingPane)?.title ?? ''
    if ((newlyNeeding || newlyDone) && this.napping) this.napping = false
    this.syncAsk(settings)
    if (!settings.reacts) return this.show(now < this.focusedUntil ? 'focused' : 'idle', settings.accessory)
    if (newlyDone && !this.quiet) this.celebrate(now)
    if (newlyNeeding) this.callOut()
    if (settings.sound && !this.quiet && newlyNeeding) companionSounds.needs()
    else if (settings.sound && !this.quiet && newlyDone) companionSounds.done()
    if (settings.nudges && !this.quiet) this.maybeNudge(views)
    this.show(this.moodNow(moodFor(sessions, this.lastActiveAt, now), now), settings.accessory)
  }

  private trackWaits(views: readonly { pane: { id: string }; title: string }[], needing: ReadonlySet<string>, now: number): void {
    for (const id of needing) if (!this.needSince.has(id)) this.needSince.set(id, { since: now, name: views.find((view) => view.pane.id === id)?.title ?? '' })
    for (const [id, entry] of [...this.needSince]) {
      if (needing.has(id)) continue
      this.needSince.delete(id)
      logPipEvent({ type: 'waited', at: now, paneId: id, name: entry.name, ms: now - entry.since })
    }
  }

  private moodNow(lasting: CompanionMood, now: number): CompanionMood {
    if (this.drag?.moved) return 'held'
    if (lasting !== 'idle' && this.nap !== 'awake') { this.nap = 'awake'; this.stopZzz() }
    if (lasting !== 'waiting' && now < this.doneUntil && !this.quiet) return 'done'
    if (lasting === 'waiting') return lasting
    if (this.napping || this.quiet) return 'sleeping'
    if (now < this.focusedUntil || (lasting === 'idle' && focusActive(this.settings?.focusUntil ?? 0, now))) return 'focused'
    return lasting === 'idle' && this.nap === 'asleep' ? 'sleeping' : lasting
  }

  private celebrate(now: number): void {
    this.doneUntil = now + DONE_MS
    window.setTimeout(() => this.update(store.state), DONE_MS + 50)
    this.effects.confetti()
    this.effects.hearts(3)
    this.say('All green', 1800)
    bumpPip('cheers')
    ;[0, 450, 900].forEach((delay) => window.setTimeout(() => this.jump(520, 0.2), this.reduce ? 0 : delay))
  }

  private callOut(): void {
    this.barkUntil = Date.now() + 1400
    this.jump(220)
    this.pulse('bark', 1400)
    window.setTimeout(() => this.refresh(), 1450)
  }

  private show(mood: CompanionMood, accessory: CompanionAccessory): void {
    this.mood = mood
    this.button.dataset.mood = mood
    const worn = accessory
    if (worn !== this.shownAccessory) {
      this.shownAccessory = worn
      this.accessory.innerHTML = renderAccessory(worn)
    }
    this.accessory.classList.toggle('asleep', mood === 'sleeping')
    if (mood === 'sleeping') this.startZzz()
    else if (this.nap !== 'asleep') this.stopZzz()
    publishPipMood(mood)
    this.syncBubble(mood)
    const label = mood === 'waiting' ? 'Dawsha companion: a session needs you. Click to open it.' : `Dawsha companion: ${MOOD_TEXT[mood].toLowerCase()}. Right-click for options.`
    this.button.setAttribute('aria-label', label)
    this.button.title = mood === 'waiting' ? 'A session needs you. Click to open it.' : MOOD_TEXT[mood]
    this.refresh()
  }

  private syncBubble(mood: CompanionMood): void {
    if (mood === 'waiting' && this.waitingPane && this.note.id === 'ask') {
      this.bubble.classList.remove('show')
      this.bubble.tabIndex = -1
    } else if (mood === 'waiting' && this.waitingPane) {
      this.bubble.textContent = this.waitingTitle ? `${this.waitingTitle} needs you` : 'A session needs you'
      this.bubble.tabIndex = 0
      this.bubble.classList.add('show')
      this.timedBubble = false
    } else if (!this.timedBubble) {
      this.bubble.classList.remove('show')
      this.bubble.tabIndex = -1
    }
  }

  private say(text: string, ms: number): void {
    if (this.mood === 'waiting') return
    this.bubble.textContent = text
    this.bubble.classList.add('show')
    this.timedBubble = true
    window.clearTimeout(this.bubbleTimer)
    this.bubbleTimer = window.setTimeout(() => { this.timedBubble = false; this.syncBubble(this.mood ?? 'idle') }, ms)
  }

  /** Redraws the face for the current mood and short-lived feelings. No frame loop is needed for this. */
  private refresh(): void {
    if (!this.mood) return
    const now = Date.now()
    const state: ArtState = artFor({
      mood: this.mood, yawning: this.nap === 'yawn' && this.mood === 'idle', happy: now < this.happyUntil || this.nuzzling,
      confused: now < this.confusedUntil, barking: now < this.barkUntil, waving: this.introWave
    })
    const key = artKey(state)
    if (key !== this.shownArt) {
      this.shownArt = key
      this.art.innerHTML = renderPuppy(state)
      this.button.dataset.face = `${state.eyes}-${state.mouth}`
    }
    this.layer.classList.toggle('blush', this.hovering || this.nuzzling || now < this.happyUntil)
    this.layer.classList.toggle('hov', this.hovering)
    this.wake()
  }

  private get nuzzling(): boolean { return this.nuzzleHearts !== undefined }

  private place(snap: boolean): void {
    if (!this.settings) return
    const point = positionCompanion(this.settings, this.viewport, this.size)
    this.home = { x: point.left + this.size / 2, y: point.top + this.size }
    if (snap || !this.placed) { this.body = newBody(this.home.x, this.home.y); this.placed = true }
    const normalized = normalizeCompanionPoint(point, this.viewport, this.size)
    this.sideOf(this.home)
    this.wake()
    if (normalized.x !== this.settings.x || normalized.y !== this.settings.y) setCompanion(normalized)
  }

<<<<<<< HEAD
  private get target(): MotionPoint { return this.introSpot ?? this.nest ?? this.home }
=======
  private sideOf(at: MotionPoint): void {
    this.layer.classList.toggle('left', at.x < this.viewport.width / 2)
    this.layer.classList.toggle('below', at.y < 220)
  }

  private get target(): MotionPoint { return this.introSpot ?? this.walkAt ?? this.home }
>>>>>>> feat/1165-companion

  /** Starts the frame loop if it is not already running. It stops itself once nothing moves. */
  private wake(): void {
    if (this.frame !== null || document.hidden || this.layer.hidden) return
    this.lastFrame = performance.now()
    this.frame = window.requestAnimationFrame((t) => this.tick(t))
  }

  private stopFrames(): void {
    if (this.frame !== null) window.cancelAnimationFrame(this.frame)
    this.frame = null
  }

  private tick(time: number): void {
    this.frame = null
    const dt = clamp((time - this.lastFrame) / 1000, 0.001, 0.033)
    this.lastFrame = time
    const held = this.drag?.moved === true
    this.body = stepBody(this.body, this.target, dt, this.reduce, held)
    const headAt = { x: this.body.x, y: this.body.y - this.size * 0.55 - this.body.z }
    const lookTarget = lookVector(this.cursor, headAt)
    this.look = easeLook(this.look, lookTarget, dt, this.reduce)
    const tiltTarget = headTilt(this.cursor, headAt, this.viewport.width / 2) + (Date.now() < this.confusedUntil ? 14 : 0)
    this.tilt = this.reduce ? tiltTarget : this.tilt + (tiltTarget - this.tilt) * Math.min(1, dt * 10)
    const busy = held || bodyMoving(this.body, this.target) || !lookSettled(this.look, lookTarget) || Math.abs(this.tilt - tiltTarget) > 0.05
    if (!busy) this.body = settle(this.body, this.target)
    this.draw(busy)
    if (busy) this.frame = window.requestAnimationFrame((t) => this.tick(t))
  }

  private draw(busy: boolean): void {
    const { body, size } = this
    const { sx, sy } = squashScale(body.sq)
    this.layer.style.transform = `translate3d(${(body.x - size / 2).toFixed(1)}px, ${(body.y - size - body.z).toFixed(1)}px, 0)`
    this.squash.style.transform = `scale(${sx.toFixed(3)}, ${sy.toFixed(3)})`
    this.lean.style.rotate = `${(body.lean + this.tilt).toFixed(1)}deg`
    const style = this.layer.style
    style.setProperty('--earL', `${body.earL.toFixed(1)}deg`)
    style.setProperty('--earR', `${body.earR.toFixed(1)}deg`)
    style.setProperty('--lx', `${this.look.x.toFixed(2)}px`)
    style.setProperty('--ly', `${this.look.y.toFixed(2)}px`)
    this.shadow.style.transform = `translateY(${body.z.toFixed(1)}px) scale(${(1 - Math.min(body.z, 120) / 220).toFixed(3)})`
    const speed = Math.hypot(body.vx, body.vy)
    this.layer.classList.toggle('trot', !this.reduce && speed > 70 && body.z < 2 && this.nap === 'awake' && !this.drag?.moved)
    this.layer.classList.toggle('moving', busy)
    if (this.walkAt) this.sideOf(body)
  }

  private jump(velocity: number, squishAmount = 0): void {
    this.body = squish(hop(this.body, velocity, this.reduce), squishAmount, this.reduce)
    this.wake()
  }

  /** Plays a one-shot CSS animation class; one already playing is left to finish, so no layout is forced. */
  private pulse(name: string, ms: number): void {
    if (this.pulses.has(name)) return
    this.layer.classList.add(name)
    this.pulses.set(name, window.setTimeout(() => { this.layer.classList.remove(name); this.pulses.delete(name) }, ms))
  }

  private feel(kind: 'happy' | 'confused', ms: number): void {
    if (kind === 'happy') this.happyUntil = Date.now() + ms
    else this.confusedUntil = Date.now() + ms
    this.refresh()
    window.setTimeout(() => this.refresh(), ms + 30)
  }

  private onPointer(event: PointerEvent): void {
    if (this.layer.hidden) return
    this.cursor = { x: event.clientX, y: event.clientY }
    this.onInput()
    this.wake()
  }

  private onInput(): void {
    this.lastInput = Date.now()
    if (this.nap !== 'awake') this.wakeUp(true)
    else if (this.mood === 'sleeping') { this.lastActiveAt = Date.now(); this.update(store.state) }
  }

  private wakeUp(greet: boolean): void {
    this.nap = 'awake'
    this.stopZzz()
    window.clearTimeout(this.napTimer)
    this.napTimer = undefined
    this.armNap()
    if (greet) {
      this.jump(260, 0.12)
      this.pulse('flick', 350)
      this.feel('happy', 700)
    }
    this.update(store.state)
  }

  /** One timer, re-armed for whatever is left of the quiet time; it never polls. */
  private armNap(after = Math.max(250, NAP_AFTER_MS - (Date.now() - this.lastInput))): void {
    if (this.napTimer !== undefined || this.nap !== 'awake' || !this.settings?.enabled) return
    const wait = after
    this.napTimer = window.setTimeout(() => { this.napTimer = undefined; this.maybeYawn() }, wait)
  }

  private maybeYawn(): void {
    const quiet = Date.now() - this.lastInput >= NAP_AFTER_MS
    if (!quiet || this.mood !== 'idle' || this.drag || this.intro.active) return this.armNap(NAP_AFTER_MS)
    this.nap = 'yawn'
    this.update(store.state)
    this.napTimer = window.setTimeout(() => { this.napTimer = undefined; this.fallAsleep() }, YAWN_MS)
  }

  private fallAsleep(): void {
    if (this.nap !== 'yawn') return
    this.nap = 'asleep'
    bumpPip('naps')
    this.startZzz()
    this.update(store.state)
  }

  private startZzz(): void {
    if (this.zzzTimer !== undefined) return
    this.effects.zzz()
    this.zzzTimer = window.setInterval(() => this.effects.zzz(), 1700)
  }

  private stopZzz(): void {
    window.clearInterval(this.zzzTimer)
    this.zzzTimer = undefined
  }

  private onClick(): void {
    if (this.suppressClick) { this.suppressClick = false; return }
    if (this.waitingPane) return focusPaneFromNotification(this.waitingPane)
    this.menu()
  }

  private pet(): void {
    this.body = squish(this.body, 0.3, this.reduce)
    this.wake()
    this.effects.hearts(3)
    this.feel('happy', 800)
    bumpPip('pets')
  }

  private onDoubleClick(): void {
    bumpPip('pets')
    this.pulse('roll', 700)
    this.jump(420)
    this.effects.hearts(4)
    this.feel('happy', 900)
  }

  private hover(on: boolean): void {
    this.hovering = on
    window.clearTimeout(this.nuzzleTimer)
    this.stopNuzzle()
    if (on && !this.drag) this.nuzzleTimer = window.setTimeout(() => this.startNuzzle(), NUZZLE_AFTER_MS)
    this.refresh()
  }

  private startNuzzle(): void {
    if (!this.hovering || this.drag || this.nap !== 'awake') return
    this.layer.classList.toggle('nuz', !this.reduce)
    this.effects.hearts(1)
    this.nuzzleHearts = window.setInterval(() => this.effects.hearts(1), 1300)
    this.refresh()
  }

  private stopNuzzle(): void {
    window.clearInterval(this.nuzzleHearts)
    this.nuzzleHearts = undefined
    this.layer.classList.remove('nuz')
  }

  private startDrag(event: PointerEvent): void {
    if (event.button !== 0) return
    this.button.setPointerCapture(event.pointerId)
    this.drag = { sx: event.clientX, sy: event.clientY, gx: event.clientX - this.body.x, gy: event.clientY - this.body.y, moved: false, lastAt: performance.now(), vx: 0, vy: 0 }
    this.onInput()
  }

  private dragMove(event: PointerEvent): void {
    const drag = this.drag
    if (!drag) return this.nuzzleCheck(event)
    if (!drag.moved && Math.hypot(event.clientX - drag.sx, event.clientY - drag.sy) <= DRAG_START_PX) return
    if (!drag.moved) { drag.moved = true; this.hover(false); this.bubble.classList.remove('show'); this.update(store.state) }
    const pad = 8
    const x = clamp(event.clientX - drag.gx, pad + this.size / 2, this.viewport.width - pad - this.size / 2)
    const y = clamp(event.clientY - drag.gy, pad + this.size, this.viewport.height - pad)
    const now = performance.now()
    const seconds = Math.max(8, now - drag.lastAt) / 1000
    drag.vx = drag.vx * 0.6 + ((x - this.body.x) / seconds) * 0.4
    drag.vy = drag.vy * 0.6 + ((y - this.body.y) / seconds) * 0.4
    drag.lastAt = now
    this.body = { ...this.body, x, y, vx: drag.vx, vy: drag.vy, sq: clamp(-Math.hypot(drag.vx, drag.vy) / 4500, -0.16, 0) }
    this.wake()
  }

  private endDrag(event: PointerEvent): void {
    const drag = this.drag
    if (!drag) return
    this.drag = null
    if (this.button.hasPointerCapture(event.pointerId)) this.button.releasePointerCapture(event.pointerId)
    if (!drag.moved) return
    this.suppressClick = true
    window.setTimeout(() => { this.suppressClick = false }, 0)
    const vx = clamp(drag.vx, -900, 900)
    const vy = clamp(drag.vy, -900, 900)
    const pad = 8
    const toss = { x: clamp(this.body.x + vx * 0.2, pad + this.size / 2, this.viewport.width - pad - this.size / 2), y: clamp(this.body.y + vy * 0.2, pad + this.size, this.viewport.height - pad) }
    this.body = { ...this.body, vx, vy, vz: 0 }
    setCompanion(normalizeCompanionPoint({ left: toss.x - this.size / 2, top: toss.y - this.size }, this.viewport, this.size))
    this.feel('happy', 900)
    this.update(store.state)
  }

  private nuzzleCheck(event: PointerEvent): void {
    const here = { x: event.clientX, y: event.clientY }
    if (this.nuzzleAt && Math.hypot(here.x - this.nuzzleAt.x, here.y - this.nuzzleAt.y) < 4) return
    this.nuzzleAt = here
    if (!this.hovering) return
    window.clearTimeout(this.nuzzleTimer)
    this.stopNuzzle()
    this.nuzzleTimer = window.setTimeout(() => this.startNuzzle(), NUZZLE_AFTER_MS)
  }

  private onKey(event: KeyboardEvent): void {
    if (event.key === 'Escape' && this.intro.active && !document.querySelector(OVERLAYS)) {
      event.preventDefault()
      event.stopPropagation()
      this.intro.stop(false)
      return
    }
    if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey || this.layer.contains(event.target as Node)) return
    const target = event.target
    if (!(target instanceof HTMLElement) || !target.closest('input, textarea, [contenteditable="true"], .xterm, .monaco-editor')) return
    if (event.key.length !== 1 && !['Backspace', 'Enter', ' '].includes(event.key)) return
    this.typed(event.key)
  }

  private typed(key: string): void {
    const now = Date.now()
    this.lastInput = now
    const alreadyFocused = this.mood === 'focused'
    this.focusedUntil = now + TYPING_MS
    window.clearTimeout(this.focusTimer)
    this.focusTimer = window.setTimeout(() => this.update(store.state), TYPING_MS + 50)
    this.pulse('flick', 350)
    this.pulse('tap', 300)
    this.jump(150)
    if (key === 'Enter') { this.jump(560, 0.2); this.effects.hearts(4); this.feel('happy', 900) }
    if (key === 'Backspace') this.backspace(now)
    if (this.nap !== 'awake') this.wakeUp(true)
    else if (!alreadyFocused) this.update(store.state)
  }

  private backspace(now: number): void {
    this.backspaces = [...this.backspaces.filter((at) => now - at < 900), now]
    if (this.backspaces.length < 3) return
    this.backspaces = []
    this.feel('confused', 1300)
    this.say('?', 1300)
  }

  /** The first meeting waits a moment, and for any dialog to close, so it never lands on top of setup or What is new. */
  private maybeIntro(settings: CompanionSettings): void {
    if (settings.introSeen || this.intro.active || this.introRetry !== undefined) return
    this.introRetry = window.setTimeout(() => { this.introRetry = undefined; this.tryIntro() }, INTRO_DELAY_MS)
  }

  private tryIntro(): void {
    const settings = this.settings
    if (!settings?.enabled || settings.introSeen || this.intro.active || document.hidden) return
    if (document.querySelector(OVERLAYS)) { this.introRetry = window.setTimeout(() => { this.introRetry = undefined; this.tryIntro() }, 1500); return }
    this.intro.start()
  }

  private introHost(): IntroHost {
    return {
      reduced: () => this.reduce,
      peek: () => {
        this.introWave = false
        this.introSpot = { x: -this.size * 0.2, y: this.home.y }
        this.body = newBody(this.introSpot.x, this.introSpot.y)
        this.refresh()
      },
      trot: () => { this.introSpot = null; this.wake() },
      step: (index) => {
        this.introWave = index === 0
        this.jump(index === 0 ? 380 : 200, index === 0 ? 0.2 : 0)
        if (index === 1) this.effects.hearts(1)
        this.refresh()
      },
      end: (finished) => {
        this.introSpot = null
        this.introWave = null
        setCompanion({ introSeen: true })
        if (finished) { this.effects.hearts(3); this.jump(500); this.feel('happy', 900); this.say('See you around', 1600) }
        this.refresh()
      }
    }
  }

  private menu(): void {
    const settings = this.settings
    if (!settings) return
    const items = pipMenu({ needs: this.needing.size, focusActive: focusActive(settings.focusUntil, Date.now()), napping: this.napping })
    const entries: MenuEntry[] = items.flatMap((item): MenuEntry[] => [
      ...(item.separatorBefore ? [{ separator: true as const }] : []),
      { id: `companion-${item.id}`, label: item.badge ? `${item.label}  (${item.badge})` : item.label, hint: item.hint, disabled: item.disabled, onSelect: () => this.runMenu(item.id) }
    ])
    openMenu(this.button, entries, 230)
  }

  private runMenu(id: PipMenuId): void {
    const settings = this.settings
    if (!settings) return
    if (id === 'needs') focusNextAttention()
    else if (id === 'start') openQuickPick()
    else if (id === 'recap') this.showDayRecap()
    else if (id === 'focus') this.toggleFocus()
    else if (id === 'pet') this.pet()
    else if (id === 'nap') this.toggleNap()
    else if (id === 'customize') void openCustomizePip()
    else setCompanion({ enabled: false })
  }

  private toggleNap(): void {
    this.napping = !this.napping
    if (this.napping) bumpPip('naps')
    this.update(store.state)
  }

  private toggleFocus(): void {
    if (focusActive(this.settings?.focusUntil ?? 0, Date.now())) {
      setCompanion({ focusUntil: 0 })
      releaseHeld()
    } else setCompanion({ focusUntil: Date.now() + FOCUS_MS })
  }

  /** The timer chip and its one-second tick exist only while a focus timer runs. */
  private syncFocus(settings: CompanionSettings): void {
    const now = Date.now()
    const active = focusActive(settings.focusUntil, now)
    this.timer.hidden = !active
    this.layer.classList.toggle('has-timer', active)
    if (!active) {
      window.clearInterval(this.focusTick)
      this.focusTick = undefined
      if (settings.focusUntil !== 0) this.endFocus(now - settings.focusUntil < 10_000)
      return
    }
    this.paintTimer(settings.focusUntil, now)
    this.focusTick ??= window.setInterval(() => this.tickFocus(), 1000)
  }

  private paintTimer(until: number, now: number): void {
    const left = focusLeft(until, now)
    this.timerLabel.textContent = `Focus · ${focusLabel(left)}`
    this.timerBar.style.width = `${(focusProgress(left) * 100).toFixed(1)}%`
  }

  private tickFocus(): void {
    const until = this.settings?.focusUntil ?? 0
    const now = Date.now()
    if (!focusActive(until, now)) return this.update(store.state)
    this.paintTimer(until, now)
  }

  private endFocus(fresh: boolean): void {
    setCompanion({ focusUntil: 0 })
    const shown = releaseHeld()
    if (this.quiet || !fresh) return
    this.effects.hearts(3)
    this.jump(420)
    bumpPip('cheers')
    this.say(shown > 0 ? `Focus done. ${shown} notice${shown === 1 ? '' : 's'} waited for you` : 'Focus done. Nice one', 3200)
  }

  private onPipEvent(event: PipEvent): void {
    const settings = this.settings
    if (!settings?.enabled || !settings.celebrates || this.quiet || event.type === 'finished' || event.type === 'waited') return
    const text = event.type === 'merged' ? `PR #${event.number} merged!` : event.type === 'mission' ? 'Mission finished!' : 'Handed over cleanly'
    this.effects.confetti()
    this.effects.hearts(4)
    this.jump(520, 0.2)
    this.feel('happy', 1500)
    this.say(text, 2800)
    bumpPip('cheers')
    if (settings.sound) companionSounds.done()
  }

  private onAway(change: { away: boolean; since: number }): void {
    if (change.away) { this.awaySince = change.since; return }
    const since = this.awaySince ?? change.since
    this.awaySince = null
    const settings = this.settings
    const now = Date.now()
    if (!settings?.enabled || !settings.recap || this.quiet || now - since < RECAP_AWAY_MIN_MS) return
    const recap = buildRecap(pipEvents().filter((event) => event.at >= since), this.stillWaiting(), now - since, now)
    if (recap.lines.length === 0) return
    this.showRecap(recap, RECAP_TTL_MS)
  }

  private stillWaiting(): StillWaiting[] {
    return [...this.needSince].map(([paneId, entry]) => ({ paneId, name: entry.name, since: entry.since }))
  }

  private showDayRecap(): void {
    const now = Date.now()
    const midnight = new Date(now)
    midnight.setHours(0, 0, 0, 0)
    const recap = buildRecap(pipEvents().filter((event) => event.at >= Math.max(midnight.getTime(), now - DAY_MS)), this.stillWaiting(), null, now)
    const snapshot = pipSnapshot(store.state, now)
    const counters = `Cheers ${snapshot.stats.cheers} · Pets ${snapshot.stats.pets} · Naps ${snapshot.stats.naps}${snapshot.streak > 1 ? ` · ${snapshot.streak}-day streak` : ''}`
    this.showRecap({ ...recap, lines: [...(recap.lines.length > 0 ? recap.lines : ['Quiet so far. Ready when you are.']), counters] }, 20_000)
  }

  private showRecap(recap: { headline: string; lines: string[]; topPane: string | null; topName: string }, ttlMs: number): void {
    const open = recap.topPane
    this.note.show({
      id: 'recap', priority: RECAP_PRIORITY, title: recap.headline, lines: recap.lines, ttlMs,
      actions: [...(open ? [{ label: `Go to ${recap.topName || 'session'}`, primary: true, run: () => focusPaneFromNotification(open) }] : []), { label: 'Dismiss', run: () => undefined }]
    })
    this.jump(220)
    this.refresh()
  }

  /** Needs-you: Pip walks to the bottom of that pane and asks, with Allow when the screen shows a permission prompt. */
  private syncAsk(settings: CompanionSettings): void {
    const pane = this.waitingPane
    if (pane !== this.askDismissed) this.askDismissed = null
    if (!pane || !settings.walks || !settings.reacts || pane === this.askDismissed) {
      this.askedFor = null
      this.askDetail = null
      this.note.hide('ask')
      this.stopWalking()
      return
    }
    if (this.askedFor !== pane) {
      this.askedFor = pane
      const detail = parsePermissionDetail(permissionTail(pane))
      this.askDetail = { text: askText(detail.tool, detail.target, this.waitingTitle), canAllow: detail.options.length > 0 }
    }
    this.note.show({
      id: 'ask', priority: ASK_PRIORITY, lines: [this.askDetail?.text ?? ''],
      actions: [...(this.askDetail?.canAllow ? [{ label: 'Allow', primary: true, run: () => { this.askDismissed = pane; answerPermission(pane, true); this.syncAsk(settings) } }] : []), { label: 'Open', primary: !this.askDetail?.canAllow, run: () => { this.askDismissed = pane; focusPaneFromNotification(pane) } }]
    })
    this.walkTo(pane)
  }

  private walkTo(paneId: string): void {
    const now = performance.now()
    if (this.walkAt && now - this.walkCheckedAt < 300) return
    this.walkCheckedAt = now
    const element = document.querySelector<HTMLElement>(`.pane[data-pane-id="${CSS.escape(paneId)}"]`)
    const spot = element ? walkSpot(element.getBoundingClientRect(), this.viewport, this.size) : null
    if (!spot) return this.stopWalking()
    this.walkAt = spot
    this.layer.classList.add('walking')
    this.wake()
  }

  private stopWalking(): void {
    if (!this.walkAt) return
    this.walkAt = null
    this.layer.classList.remove('walking')
    this.sideOf(this.home)
    this.wake()
  }

  private maybeNudge(views: ReturnType<typeof derivePanes>): void {
    for (const view of views) {
      const relay = view.pane.relay
      const reading = view.info.limits.find((window) => window.key === 'five_hour')
      if (!relay || relay.active !== 'claude' || !reading) continue
      const { due, reset } = nudgeDue(reading.percent, this.nudged.has(view.pane.id))
      if (reset) this.nudged.delete(view.pane.id)
      if (!due || !installedAgent(NUDGE_AGENT)) continue
      const paneId = view.pane.id
      if (!this.note.show({
        id: 'nudge', priority: NUDGE_PRIORITY, lines: [nudgeText('Claude', reading.percent, 'Codex')], ttlMs: 60_000,
        actions: [{ label: 'Switch', primary: true, run: () => { void switchRelay(paneId, NUDGE_AGENT) } }, { label: 'Not now', run: () => undefined }]
      })) continue
      this.nudged.add(paneId)
      return
    }
  }
}
