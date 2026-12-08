import { requestTitle, type ApprovalRequest } from '../../shared/agentApprovals'
import { AGENT_NAMES } from '../../shared/agents'
import { answerRequest } from '../agentApprovals'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { store } from '../state'
import './agentControl.css'

type Answer = 'once' | 'always' | 'deny'

export function alwaysLabel(request: ApprovalRequest): string {
  if (request.kind === 'open') return 'Always'
  return `Always allow ${AGENT_NAMES[request.callerAgent]} to ${request.targetAgent ? AGENT_NAMES[request.targetAgent] : 'it'}`
}

/** The question an agent's command waits on, shown in the pane that asked: who, what exactly, and Allow once, Always or Deny. Esc denies. */
export class AgentRequestBanner {
  readonly el = h('div', { class: 'agent-request', role: 'alert', hidden: true, tabIndex: -1 })
  private shownId: number | null = null

  constructor(private readonly paneId: string) {
    this.el.addEventListener('keydown', (event) => {
      if (event.key !== 'Escape' || this.shownId === null) return
      event.preventDefault()
      event.stopPropagation()
      this.answer('deny')
    })
  }

  private answer(answer: Answer): void {
    if (this.shownId !== null) answerRequest(this.shownId, answer)
  }

  update(focused: boolean): void {
    const mine = store.state.agentRequests.filter((request) => request.callerPaneId === this.paneId)
    const current = mine[0]
    if (current?.id === this.shownId) return this.showMore(mine.length)
    this.shownId = current?.id ?? null
    this.el.hidden = !current
    if (!current) return this.el.replaceChildren()
    this.el.replaceChildren(...this.content(current, mine.length - 1))
    if (focused) this.el.querySelector<HTMLElement>('[data-deny]')?.focus()
  }

  private showMore(count: number): void {
    const more = this.el.querySelector('.agent-request-more')
    if (more) more.textContent = count > 1 ? `${count - 1} more waiting` : ''
  }

  private content(request: ApprovalRequest, more: number): Node[] {
    const where = request.kind === 'open' && request.cwd ? h('div', { class: 'agent-request-where' }, `Folder: ${request.cwd}`) : null
    const text = request.text ? h('blockquote', { class: 'agent-request-text', dir: 'auto', tabindex: '0', 'aria-label': 'The full text' }, request.text) : null
    return [
      h('span', { class: 'agent-request-icon', 'aria-hidden': 'true' }, icon(ICONS.info)),
      h('div', { class: 'agent-request-body' }, h('b', {}, requestTitle(request)), where, text,
        h('span', { class: 'agent-request-more cnt-note' }, more > 0 ? `${more} more waiting` : '')),
      h('div', { class: 'agent-request-actions' },
        h('button', { class: 'btn small', type: 'button', 'data-deny': '', onClick: () => this.answer('deny') }, 'Deny'),
        h('button', { class: 'btn small primary', type: 'button', onClick: () => this.answer('once') }, 'Allow once'),
        h('button', { class: 'btn small ghost', type: 'button', title: 'Until you turn agent control off or restart Dawsha', onClick: () => this.answer('always') }, alwaysLabel(request)))
    ]
  }
}
