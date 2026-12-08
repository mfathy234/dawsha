import './reasonPopover.css'
import type { StateNote } from '../../shared/agentRules/explainFormat'
import type { SessionState } from '../../shared/sessionState'
import { api } from '../api'
import { openSettings } from '../actions'
import type { PaneView } from '../derive'
import { h, placeNearAnchor } from '../dom'
import { store } from '../state'
import { stateNoteFor } from '../stateReason'
import { statePill } from './stateIcon'
import { toast } from './toast'

const HOVER_OPEN_MS = 400
const HOVER_CLOSE_MS = 150

/** F1: the state badge opens a popover naming the signal, rule, evidence and time. Hover previews it; a click pins it. */
export class ReasonPopover {
  private popover: HTMLElement | null = null
  private pinned = false
  private openTimer = 0
  private closeTimer = 0
  private context: { view: PaneView; state: SessionState } | null = null
  private enabled = false

  constructor(private readonly host: HTMLElement) {
    host.addEventListener('click', () => (this.popover && this.pinned ? this.close() : this.open(true)))
    host.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); this.open(true) }
    })
    host.addEventListener('pointerenter', () => this.hover(true))
    host.addEventListener('pointerleave', () => this.hover(false))
  }

  sync(view: PaneView, state: SessionState): void {
    this.context = { view, state }
    const enabled = store.state.settings.agentStatus.explainState
    if (enabled !== this.enabled) this.setEnabled(enabled)
    if (this.popover) this.render()
  }

  private setEnabled(enabled: boolean): void {
    this.enabled = enabled
    this.host.classList.toggle('explainable', enabled)
    for (const [name, value] of Object.entries({ role: 'button', tabindex: '0', 'aria-haspopup': 'dialog', 'aria-expanded': 'false', 'aria-label': 'Why this state?' })) {
      if (enabled) this.host.setAttribute(name, value)
      else this.host.removeAttribute(name)
    }
    if (!enabled) this.close()
  }

  private hover(inside: boolean): void {
    window.clearTimeout(this.openTimer)
    window.clearTimeout(this.closeTimer)
    if (!this.enabled) return
    if (inside && !this.popover) this.openTimer = window.setTimeout(() => this.open(false), HOVER_OPEN_MS)
    if (!inside && this.popover && !this.pinned) this.closeTimer = window.setTimeout(() => this.close(), HOVER_CLOSE_MS)
  }

  private open(pin: boolean): void {
    if (!this.enabled || !this.context) return
    window.clearTimeout(this.closeTimer)
    this.pinned = this.pinned || pin
    if (!this.popover) {
      this.popover = h('div', { class: 'reason-pop', role: 'dialog' })
      this.popover.addEventListener('pointerenter', () => window.clearTimeout(this.closeTimer))
      this.popover.addEventListener('pointerleave', () => this.hover(false))
      document.body.append(this.popover)
      document.addEventListener('pointerdown', this.onOutside, true)
      document.addEventListener('keydown', this.onKey, true)
    }
    this.host.setAttribute('aria-expanded', 'true')
    this.render()
    placeNearAnchor(this.popover, this.host)
    if (this.pinned) this.popover.querySelector<HTMLElement>('button')?.focus()
  }

  close(): void {
    window.clearTimeout(this.openTimer)
    window.clearTimeout(this.closeTimer)
    this.pinned = false
    this.host.setAttribute('aria-expanded', 'false')
    document.removeEventListener('pointerdown', this.onOutside, true)
    document.removeEventListener('keydown', this.onKey, true)
    this.popover?.remove()
    this.popover = null
  }

  private readonly onOutside = (event: Event): void => {
    const target = event.target as Node
    if (this.popover?.contains(target) || this.host.contains(target)) return
    this.close()
  }

  private readonly onKey = (event: KeyboardEvent): void => {
    if (event.key !== 'Escape') return
    event.preventDefault()
    event.stopPropagation()
    this.close()
    this.host.focus()
  }

  private render(): void {
    if (!this.popover || !this.context) return
    const { view, state } = this.context
    const note = stateNoteFor(view, state)
    this.popover.setAttribute('aria-label', note.title)
    this.popover.replaceChildren(
      h('h5', {}, statePill(state), note.title),
      detailList(note),
      h('div', { class: 'pf' },
        h('button', { class: 'inv-link', type: 'button', onClick: () => { this.close(); openSettings('agent-status') } }, 'Show all rules'),
        h('button', { class: 'btn small', type: 'button', id: 'reason-wrong', title: 'Opens agent-rules.json in your editor', onClick: () => void reportWrong() }, 'This is wrong')))
  }
}

async function reportWrong(): Promise<void> {
  const failure = await api.openAgentRules()
  if (failure) toast(`Could not open the rules file: ${failure}`)
}

function detailList(note: StateNote): HTMLElement {
  const snippet = note.snippet
    ? h('div', { class: 'snip' }, ...note.snippet.lines.map((line, index) => h('span', { class: index === note.snippet?.highlight ? 'hl' : '' }, line || ' ')))
    : null
  return h('dl', {},
    h('dt', {}, 'Signal'), h('dd', { class: 'signals' }, ...note.signals.map((signal) => h('span', { class: 'srcb' }, signal))),
    h('dt', {}, 'Rule'), h('dd', { dir: 'auto' }, note.rule),
    h('dt', {}, 'Matched'), h('dd', {}, note.matched, snippet),
    h('dt', {}, 'When'), h('dd', { class: 'when' }, note.when))
}
