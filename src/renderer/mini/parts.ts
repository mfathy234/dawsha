import { AGENT_NAMES } from '../../shared/agents'
import { planCountText } from '../../shared/miniDetail'
import type { MiniSession } from '../../shared/miniWindow'
import type { AgentKind } from '../../shared/types'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { agentMark } from '../components/agentMark'

export interface MiniHost {
  open(session: MiniSession): void
  select(paneId: string): void
  review(session: MiniSession): void
  answer(session: MiniSession, allow: boolean): void
  send(session: MiniSession, text: string): void
  hide(session: MiniSession): void
  unhide(): void
  switchAgent(session: MiniSession, agent: AgentKind): void
}

/** The agent's own tile (Claude, Codex, Antigravity colours), with a small relay mark on a relay chat. */
export function tile(session: Pick<MiniSession, 'agent' | 'relay'>, size = 36): HTMLElement {
  const mark = agentMark(session.agent) ?? h('span', {}, '>_')
  return h('span', { class: 'mini-tile', style: `--tile-size:${size}px` }, mark, session.relay ? h('span', { class: 'mini-relay-mark', title: 'Relay chat' }, icon(ICONS.relay)) : null)
}

export const tileKey = (session: Pick<MiniSession, 'agent' | 'relay'>): string => `${session.agent}${session.relay ? '.relay' : ''}`

/** A relay chat's row: the relay chip with the active agent, and one button per agent it can hand over to. */
export class RelayRow {
  readonly el = h('div', { class: 'mini-relay', hidden: true })
  private key = ''

  constructor(private readonly host: MiniHost, private readonly current: () => MiniSession) {}

  update(session: MiniSession): void {
    const relay = session.relay
    const key = relay ? JSON.stringify(relay) : ''
    if (key === this.key) return
    this.key = key
    this.el.hidden = !relay
    if (!relay) { this.el.replaceChildren(); return }
    this.el.replaceChildren(
      h('span', { class: 'mini-chip mini-chip-relay' }, icon(ICONS.relay), `Relay · ${AGENT_NAMES[relay.active]}`),
      ...relay.others.map(agent => h('button', {
        type: 'button', class: 'mini-chip mini-chip-action mini-switch-agent', title: 'Switch agent', 'aria-label': `Switch agent to ${AGENT_NAMES[agent]}`,
        onClick: () => this.host.switchAgent(this.current(), agent)
      }, `Switch to ${AGENT_NAMES[agent]}`)))
  }
}

export function setText(element: HTMLElement, text: string): void {
  if (element.textContent !== text) element.textContent = text
}

export function setAttr(element: HTMLElement, name: string, value: string): void {
  if (element.getAttribute(name) !== value) element.setAttribute(name, value)
}

/** One line on a card: "3 of 7" and the step in progress, with a thin bar. The fill is scaled, not resized, so a change in progress slides. */
export class ProgressBar {
  readonly el = h('div', { class: 'mini-progress', hidden: true })
  private readonly count = h('b')
  private readonly now = h('span', { class: 'mini-progress-now', dir: 'auto' })
  private readonly fill = h('i')
  private readonly track = h('div', { class: 'mini-track', role: 'progressbar', 'aria-label': 'To-do progress', 'aria-valuemin': '0' }, this.fill)

  constructor() {
    this.el.append(h('span', { class: 'mini-progress-line' }, this.count, this.now), this.track)
  }

  update(plan: MiniSession['plan']): void {
    this.el.hidden = !plan
    if (!plan) return
    setText(this.count, planCountText(plan.done, plan.total))
    setText(this.now, plan.current)
    setAttr(this.el, 'title', plan.current ? `${planCountText(plan.done, plan.total)}: ${plan.current}` : planCountText(plan.done, plan.total))
    setAttr(this.el, 'aria-label', `To-do, ${planCountText(plan.done, plan.total)} done${plan.current ? `. Now: ${plan.current}` : ''}`)
    setAttr(this.track, 'aria-valuemax', String(plan.total))
    setAttr(this.track, 'aria-valuenow', String(plan.done))
    this.fill.style.setProperty('--p', String(Math.min(1, Math.max(0, plan.done / plan.total))))
  }
}

/** The approval box. It is rebuilt only when the request itself changes, so a focused button stays focused. */
export class PermissionBlock {
  readonly el = h('div', { class: 'mini-permission', hidden: true })
  private key = ''

  constructor(private readonly host: MiniHost) {}

  update(session: MiniSession): void {
    const permission = session.permission
    const key = permission ? JSON.stringify([permission.prompt, permission.command]) : ''
    if (key === this.key) return
    this.key = key
    this.el.hidden = !permission
    if (!permission) { this.el.replaceChildren(); return }
    this.el.replaceChildren(...[
      permission.command ? h('pre', { dir: 'auto' }, permission.command) : null,
      h('div', { class: 'mini-actions' },
        h('button', { type: 'button', class: 'mini-allow', onClick: () => this.host.answer(session, true) }, 'Allow'),
        h('button', { type: 'button', onClick: () => this.host.answer(session, false) }, 'Deny'),
        h('button', { type: 'button', class: 'mini-open-text', onClick: () => this.host.open(session) }, 'Open in Dawsha'))].filter((node): node is HTMLPreElement | HTMLDivElement => node !== null))
  }
}

/** What a needs-you session waits on when it is not an approval: the question and its choices, read-only, and a way into Dawsha. */
export class WaitingBlock {
  readonly el = h('div', { class: 'mini-waiting', hidden: true })
  private key = ''

  constructor(private readonly host: MiniHost) {}

  update(session: MiniSession): void {
    const waiting = session.waiting
    const key = waiting ? JSON.stringify(waiting) : ''
    if (key === this.key) return
    this.key = key
    this.el.hidden = !waiting
    if (!waiting) { this.el.replaceChildren(); return }
    this.el.replaceChildren(
      h('p', { class: 'mini-waiting-question', dir: 'auto' }, waiting.question || 'The agent is waiting for you. Open the session to see what it needs.'),
      ...(waiting.choices.length ? [h('ul', { class: 'mini-waiting-choices', 'aria-label': 'Choices' }, ...waiting.choices.map(choice => h('li', { dir: 'auto' }, choice)))] : []),
      h('div', { class: 'mini-actions' }, h('button', { type: 'button', class: 'mini-open-text', onClick: () => this.host.open(session) }, 'Open in Dawsha')))
  }
}
