import { limitTitle, notifyAtLabel, resetLine, resetsLater, sendAtLabel, type LimitSituation } from '../../shared/chatLimit'
import { CHAT_TEXT } from '../../shared/chatStrings'
import type { AgentChoice } from '../../shared/relayChoices'
import type { AgentKind } from '../../shared/types'
import { h } from '../dom'
import { agentMark } from '../components/agentMark'

export interface LimitActions {
  continueIn(to: AgentKind, message: string | null): void
  /** Keep the stopped message queued and send it at the reset. */
  sendAt(text: string, at: number): void
  notifyAt(at: number): void
}

export interface LimitCardInput {
  agentName: string
  /** Every other agent that can take the chat on, those at their own limit marked. */
  offers: readonly AgentChoice[]
  /** In a relay chat the buttons say "Switch to"; otherwise "Continue in". */
  relay: boolean
  situation: LimitSituation
  now: number
  /** The stopped message is already queued for the reset. */
  scheduled: boolean
  /** A reminder is already set for the reset. */
  reminded: boolean
  actions: LimitActions
}

function button(label: string, onClick: () => void, primary: boolean, disabled = false): HTMLElement {
  return h('button', { class: `chat-btn${primary ? ' primary' : ''}`, type: 'button', disabled, onClick }, label)
}

function offerButton(input: LimitCardInput, offer: AgentChoice, primary: boolean): HTMLElement {
  const label = input.relay ? CHAT_TEXT.switchTo(offer.name) : CHAT_TEXT.continueIn(offer.name)
  const limited = offer.state === 'limited'
  const node = h(
    'button',
    { class: `chat-btn${primary && !limited ? ' primary' : ''}${limited ? ' limited' : ''}`, type: 'button', 'data-agent': offer.agent, disabled: limited, title: limited ? offer.hint : undefined, onClick: () => input.actions.continueIn(offer.agent, input.situation.pendingText) },
    agentMark(offer.agent),
    label,
    limited ? h('span', { class: 'chat-quiet' }, offer.hint) : null
  )
  return node
}

function buttons(input: LimitCardInput): HTMLElement[] {
  const { situation, actions } = input
  const first = input.offers.findIndex((offer) => offer.state !== 'limited')
  const out = input.offers.map((offer, index) => offerButton(input, offer, index === first))
  const at = situation.resetsAt
  if (!resetsLater(at, input.now)) return out
  if (situation.pendingText !== null && !input.scheduled) out.push(button(sendAtLabel(at), () => actions.sendAt(situation.pendingText ?? '', at), false))
  out.push(input.reminded ? button('Reminder set', () => undefined, false, true) : button(notifyAtLabel(at), () => actions.notifyAt(at), false))
  return out
}

/** The card for a usage limit that stops the session: what happened, when it ends, and the three things to do about it. */
export function limitCard(input: LimitCardInput): HTMLElement {
  const stopped = input.situation.pendingText !== null
  return h(
    'div',
    { class: 'chat-notice chat-limit', role: 'status' },
    h('b', { dir: 'auto' }, limitTitle(input.agentName)),
    h('span', { class: 'chat-quiet' }, resetLine(input.situation.resetsAt, input.now, stopped && !input.scheduled)),
    h('div', { class: 'chat-acts' }, ...buttons(input))
  )
}
