import { AGENT_NAMES } from '../../shared/agents'
import { formatTokens } from '../../shared/relayText'
import type { AgentKind } from '../../shared/types'
import { h, leave, placeNearAnchor } from '../dom'
import { choiceDialog } from './dialogs'
import { makeActive, menuChoices, prepareHandover, relayOfPane, switchRelay } from '../relayActions'
import { toast } from './toast'
import { agentMark } from './agentMark'
import './relay.css'

let open: { menu: HTMLElement; anchor: HTMLElement; close: () => void } | null = null

export function closeRelayMenu(): void {
  open?.close()
}

/** What an agent would be handed, as a read-only preview with a way to go ahead. */
export async function previewHandover(paneId: string, agent: AgentKind): Promise<void> {
  const prepared = await prepareHandover(paneId, agent)
  if (!prepared) return void toast('The chat could not be read.')
  const { join, text } = prepared.handover
  const name = AGENT_NAMES[agent]
  const what = join.kind === 'first' ? `${name} has not been in this chat. It would read the whole of it` : `${name} would catch up on the turns it missed`
  const choice = await choiceDialog<'switch'>({
    title: `What ${name} gets`,
    body: `${what}: ${join.turns} turn${join.turns === 1 ? '' : 's'}, ${formatTokens(join.tokens)} tokens${join.trimmed ? ', with the oldest tool output trimmed' : ', nothing trimmed'}. That comes out of ${name}'s quota.`,
    preview: text,
    choices: [{ label: `Switch to ${name}`, value: 'switch', kind: 'primary' }]
  })
  if (choice === 'switch') await makeActive(paneId, agent)
}

/** The header menu of a relay chat: every agent with what switching to it means, and a way to preview what it would get. */
export async function openRelayMenu(anchor: HTMLElement, paneId: string): Promise<void> {
  if (open?.anchor === anchor) return closeRelayMenu()
  closeRelayMenu()
  const found = relayOfPane(paneId)
  if (!found) return
  const choices = await menuChoices(paneId)
  if (choices.length === 0 || open) return
  const rows = choices.map((choice) =>
    h(
      'button',
      {
        class: `menu-item relay-item${choice.state === 'active' ? ' current' : ''}`,
        type: 'button',
        role: 'menuitemradio',
        'aria-checked': String(choice.state === 'active'),
        'data-agent': choice.agent,
        disabled: choice.state === 'missing' || choice.state === 'limited',
        onClick: () => {
          closeRelayMenu()
          if (choice.state === 'ready') void switchRelay(paneId, choice.agent)
        }
      },
      agentMark(choice.agent),
      h('span', { class: 'relay-item-name' }, choice.name),
      h('span', { class: `relay-item-hint ${choice.state}` }, choice.hint)
    )
  )
  const previews = choices
    .filter((choice) => choice.state === 'ready')
    .map((choice) => h('button', { class: 'menu-item', type: 'button', role: 'menuitem', 'data-preview': choice.agent, onClick: () => {
      closeRelayMenu()
      void previewHandover(paneId, choice.agent)
    } }, `Preview what ${choice.name} gets…`))
  const menu = h('div', { class: 'popover menu floating relay-menu', role: 'menu', 'aria-label': 'Switch agent' }, ...rows, previews.length > 0 ? h('div', { class: 'menu-separator', role: 'separator' }) : null, ...previews)
  const outside = (event: Event): void => {
    if (!menu.contains(event.target as Node) && !anchor.contains(event.target as Node)) close()
  }
  const key = (event: KeyboardEvent): void => {
    if (event.key !== 'Escape') return
    event.stopPropagation()
    close()
    anchor.focus()
  }
  const close = (): void => {
    document.removeEventListener('pointerdown', outside, true)
    document.removeEventListener('keydown', key, true)
    anchor.setAttribute('aria-expanded', 'false')
    leave(menu)
    open = null
  }
  document.body.append(menu)
  anchor.setAttribute('aria-expanded', 'true')
  placeNearAnchor(menu, anchor, 6)
  open = { menu, anchor, close }
  menu.querySelector<HTMLElement>('button:not([disabled])')?.focus()
  window.setTimeout(() => {
    document.addEventListener('pointerdown', outside, true)
    document.addEventListener('keydown', key, true)
  }, 0)
}
