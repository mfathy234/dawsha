import './peek.css'
import { agentLabel } from '../../shared/agents'
import type { PeekState } from '../../shared/peek'
import type { AppState } from '../state'
import { derivePanes, type PaneView } from '../derive'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { answerPeek, closeAgentPeek, focusPeekTerminal, keepPeekAsPane, peekAnswersFor } from '../peekActions'
import { ensureTerminal, getTerminal } from '../terminals'
import { store } from '../state'
import { agentMark } from './agentMark'
import { rowFacts } from './sidebarRows'
import { statePill } from './stateIcon'

const kbd = (text: string): HTMLElement => h('span', { class: 'kbd' }, text)

/** The agent peek: the pane's own live terminal, lent to a right drawer (default) or a centered sheet. */
export class PeekOverlay {
  readonly el = h('div', { class: 'peek-root', hidden: true })
  private open: { paneId: string; mode: PeekState['mode']; tabId: string; shell: HTMLElement; head: HTMLElement; ask: HTMLElement; term: HTMLElement } | null = null
  private signature = ''
  private previousFocus: HTMLElement | null = null

  constructor() {
    document.addEventListener('keydown', (event) => {
      if (!this.open || event.key !== 'Escape' || event.defaultPrevented) return
      event.preventDefault()
      event.stopPropagation()
      closeAgentPeek()
    }, true)
  }

  update(state: AppState): void {
    const view = state.peek ? derivePanes(state).find((candidate) => candidate.pane.id === state.peek?.paneId) : undefined
    if (!state.peek || !view) {
      if (state.peek && !view) queueMicrotask(closeAgentPeek)
      return this.close()
    }
    if (!this.open || this.open.paneId !== state.peek.paneId || this.open.mode !== state.peek.mode || this.open.tabId !== view.primaryTabId) this.show(state.peek, view)
    this.refresh(state, state.peek, view)
  }

  private show(peek: PeekState, view: PaneView): void {
    this.release()
    if (!this.open) this.previousFocus = document.activeElement as HTMLElement | null
    const sheet = peek.mode === 'sheet'
    const head = h('div', { class: 'peek-head' })
    const ask = h('div', { class: 'peek-ask', hidden: true })
    const term = h('div', { class: 'peek-term' })
    const foot = h('div', { class: 'peek-foot' },
      h('span', {}, sheet ? 'The session keeps running. Esc closes this view and your layout stays as it is.' : 'Quick answers appear when Dawsha knows the options. Otherwise use Answer.'),
      h('span', { class: 'peek-foot-end' }, sheet ? `Typing goes to ${view.title}` : 'Esc'))
    const shell = h('div', { class: `peek-${sheet ? 'sheet' : 'drawer'}`, role: 'dialog', 'aria-modal': sheet ? 'true' : null, 'aria-label': `Peek at ${view.title}` }, head, ask, term, foot)
    const dim = h('div', { class: sheet ? 'peek-scrim' : 'peek-dim', onClick: () => closeAgentPeek() })
    this.el.replaceChildren(dim, shell)
    this.el.hidden = false
    this.open = { paneId: peek.paneId, mode: peek.mode, tabId: view.primaryTabId, shell, head, ask, term }
    this.signature = ''
    ensureTerminal(view.primaryTabId, view.pane.fontSize).lendTo(term)
    requestAnimationFrame(() => focusPeekTerminal())
  }

  private refresh(state: AppState, peek: PeekState, view: PaneView): void {
    if (!this.open) return
    const facts = rowFacts(state, view)
    // A pane that is focused but hidden behind another view counts as watched, so its attention stays quiet; the peek is
    // what the owner is looking at, so a waiting prompt shows as Needs you here regardless.
    const waiting = state.waiting[view.pane.id] === true && facts.state !== 'exited'
    const shown = waiting ? 'needs' : facts.state
    const answers = shown === 'needs' && peek.mode === 'drawer' ? peekAnswersFor(view.pane.id) : []
    const signature = JSON.stringify([view.title, view.agent, view.branch, shown, facts.time, facts.ask, answers.map((answer) => answer.label)])
    if (signature === this.signature) return
    this.signature = signature
    this.open.head.replaceChildren(...this.headParts(peek, view, shown, facts.time))
    this.open.ask.hidden = answers.length === 0
    this.open.ask.replaceChildren(...(answers.length === 0 ? [] : [
      h('span', { class: 'peek-ask-q', dir: 'auto' }, h('b', {}, `${agentLabel(view.agent)} asks: `), facts.ask || 'Waiting for your answer'),
      h('span', { class: 'peek-act' }, ...answers.map((answer) => h('button', { class: 'btn small peek-quick', type: 'button', title: answer.label, 'aria-label': answer.label, onClick: () => answerPeek(answer.number) }, answer.label)))
    ]))
  }

  private headParts(peek: PeekState, view: PaneView, state: ReturnType<typeof rowFacts>['state'], time: string): HTMLElement[] {
    const needs = state === 'needs'
    const branch = [view.branch ?? '', `from ${peek.from}`].filter(Boolean).join('  ·  ')
    return [
      ...(agentMark(view.agent) ? [agentMark(view.agent) as HTMLElement] : []),
      h('div', { class: 'peek-title' }, h('b', { dir: 'auto' }, `${view.title}, ${agentLabel(view.agent)}`), h('span', { dir: 'auto' }, branch)),
      statePill(state, time),
      h('div', { class: 'peek-act' },
        h('button', { class: 'btn small', type: 'button', id: 'peek-keep', onClick: () => keepPeekAsPane() }, icon(ICONS.panelRight), 'Keep as pane'),
        needs ? h('button', { class: 'btn small primary', type: 'button', id: 'peek-answer', onClick: () => focusPeekTerminal() }, 'Answer') : null,
        h('button', { class: 'btn small ghost', type: 'button', id: 'peek-close', 'aria-label': 'Close, Escape', onClick: () => closeAgentPeek() }, 'Close', kbd('Esc')))
    ].filter((part): part is HTMLElement => part !== null)
  }

  private release(): void {
    if (!this.open) return
    getTerminal(this.open.tabId)?.returnLoan()
  }

  private close(): void {
    if (!this.open) return
    this.release()
    this.open = null
    this.signature = ''
    this.el.hidden = true
    this.el.replaceChildren()
    const back = this.previousFocus
    this.previousFocus = null
    queueMicrotask(() => {
      store.patch({ now: Date.now() })
      if (back?.isConnected) back.focus()
    })
  }
}
