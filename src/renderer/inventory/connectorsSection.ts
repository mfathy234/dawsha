import type { ConnectorCall, ConnectorEntry, FailedServer } from '../../shared/chatInventory'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { quiet } from './todoSection'
import { INVENTORY_TEXT } from './inventoryText'

/** Calls listed before "Show all". */
const CALLS_SHOWN = 40
/** How long a Reconnect button reads "Sent /mcp" before it can be pressed again. */
const RECONNECT_SENT_MS = 4000

export interface ConnectorsState {
  /** Key of the connector whose calls are open; '' for none. */
  open: string
  /** Connectors whose whole call list was asked for. */
  all: ReadonlySet<string>
}

export interface ConnectorsActions {
  toggle(key: string): void
  showAll(key: string): void
  /** Types /mcp into the session; true when it went in. */
  reconnect(server: FailedServer): boolean
  /** Opens Settings > MCP. */
  manage(): void
}

export const clock = (at: number): string => (at > 0 ? new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) : '')

function callRow(call: ConnectorCall): HTMLElement {
  const time = clock(call.at)
  return h(
    'li',
    { class: `inv-call${call.failed ? ' failed' : ''}`, 'data-inv-item': `call:${call.id}`, 'data-inv-sig': call.failed ? 'failed' : '' },
    h('span', { class: 'inv-call-dot', 'aria-hidden': 'true' }),
    h(
      'span',
      { class: 'inv-call-main' },
      h('span', { class: 'inv-call-tool' }, call.tool),
      call.summary ? h('span', { class: 'inv-call-summary', dir: 'auto', title: call.summary }, call.summary) : null
    ),
    call.byHelper ? h('span', { class: 'inv-tag' }, INVENTORY_TEXT.helper) : null,
    call.failed ? h('span', { class: 'inv-call-failtext' }, INVENTORY_TEXT.failedTag) : null,
    time ? h('time', { class: 'inv-call-time', datetime: new Date(call.at).toISOString() }, time) : null
  )
}

function callList(entry: ConnectorEntry, showAll: boolean, actions: ConnectorsActions): HTMLElement {
  const newest = [...entry.calls].reverse()
  const shown = showAll ? newest : newest.slice(0, CALLS_SHOWN)
  const dropped = entry.count - entry.calls.length
  return h(
    'div',
    { class: 'inv-calls', id: `inv-calls-${entry.key}`, role: 'region', 'aria-label': INVENTORY_TEXT.callsOf(entry.name) },
    h('ol', { class: 'inv-call-list' }, ...shown.map(callRow)),
    shown.length < newest.length
      ? h('button', { class: 'inv-more', type: 'button', onClick: () => actions.showAll(entry.key) }, INVENTORY_TEXT.showAll(newest.length))
      : null,
    dropped > 0 && shown.length === newest.length ? quiet(INVENTORY_TEXT.olderCalls(dropped)) : null
  )
}

/** A quiet Reconnect button: it types /mcp into the session, then reads "Sent /mcp" for a few seconds. */
function reconnectButton(server: FailedServer, actions: ConnectorsActions): HTMLButtonElement {
  const button: HTMLButtonElement = h(
    'button',
    { class: 'inv-btn-s', type: 'button', 'aria-label': INVENTORY_TEXT.reconnectLabel(server.name), title: INVENTORY_TEXT.reconnectTip, 'data-inv-focus': `r:${server.key}`, onClick: () => {
      if (button.disabled || !actions.reconnect(server)) return
      button.disabled = true
      button.title = INVENTORY_TEXT.reconnectSentTip
      button.replaceChildren(icon(ICONS.check), INVENTORY_TEXT.reconnectSent)
      setTimeout(() => {
        if (!button.isConnected) return
        button.disabled = false
        button.title = INVENTORY_TEXT.reconnectTip
        button.replaceChildren(icon(ICONS.refresh), INVENTORY_TEXT.reconnect)
      }, RECONNECT_SENT_MS)
    } },
    icon(ICONS.refresh),
    INVENTORY_TEXT.reconnect
  )
  return button
}

/** A server Claude Code could not connect to, in the same list: a hollow amber dot, plain words and a quiet Reconnect. */
function downRow(server: FailedServer, actions: ConnectorsActions): HTMLElement {
  return h(
    'li',
    { class: 'inv-conn inv-failed-server', 'data-inv-item': `down:${server.key}`, 'data-inv-sig': server.error, title: server.error || server.server },
    h(
      'div',
      { class: 'inv-conn-down-row' },
      h('span', { class: 'inv-conn-dot hollow', 'aria-hidden': 'true' }),
      h('span', { class: 'inv-conn-text' }, h('span', { class: 'inv-conn-name', dir: 'auto' }, server.name), h('span', { class: 'inv-conn-state' }, INVENTORY_TEXT.notConnected)),
      reconnectButton(server, actions)
    )
  )
}

function usedRow(entry: ConnectorEntry, state: ConnectorsState, actions: ConnectorsActions): HTMLElement {
  const open = state.open === entry.key
  const last = entry.calls[entry.calls.length - 1]
  return h(
    'li',
    { class: `inv-conn${open ? ' open' : ''}`, 'data-inv-item': `conn:${entry.key}`, 'data-inv-sig': `${entry.count}:${entry.failed}` },
    h(
      'button',
      { class: 'inv-conn-row', type: 'button', 'aria-expanded': String(open), 'aria-controls': `inv-calls-${entry.key}`, 'data-inv-focus': `c:${entry.key}`, title: entry.server, onClick: () => actions.toggle(entry.key) },
      h('span', { class: 'inv-conn-dot', 'aria-hidden': 'true' }),
      h(
        'span',
        { class: 'inv-conn-text' },
        h('span', { class: 'inv-conn-name', dir: 'auto' }, entry.name),
        last ? h('span', { class: 'inv-conn-last', dir: 'auto' }, [last.tool, clock(last.at)].filter(Boolean).join(' · ')) : null
      ),
      entry.failed > 0 ? h('span', { class: 'inv-conn-fail' }, INVENTORY_TEXT.failed(entry.failed)) : null,
      h('span', { class: 'inv-conn-count' }, String(entry.count), h('span', { class: 'sr-only' }, ` ${INVENTORY_TEXT.calls(entry.count)}`)),
      h('span', { class: 'inv-conn-chevron', 'aria-hidden': 'true' }, icon(ICONS.chevronRight))
    ),
    open ? callList(entry, state.all.has(entry.key), actions) : null
  )
}

/** The footer: one line about Reconnect and a link to Settings > MCP when a server is down, else just the link. */
function footer(failed: readonly FailedServer[], actions: ConnectorsActions): HTMLElement {
  const manage = h('button', { class: 'inv-link', type: 'button', title: INVENTORY_TEXT.manageServersTip, onClick: () => actions.manage() }, INVENTORY_TEXT.manageServers)
  if (failed.length > 0) return h('p', { class: 'inv-conn-foot' }, `${INVENTORY_TEXT.reconnectFoot} `, manage)
  return h('button', { class: 'inv-conn-manage', type: 'button', title: INVENTORY_TEXT.manageServersTip, onClick: () => actions.manage() }, icon(ICONS.settings), INVENTORY_TEXT.manageServers)
}

/** One list: the connectors used, most recent first, then the servers that are down. A row opens its calls, newest first. */
export function connectorsBody(connectors: readonly ConnectorEntry[], state: ConnectorsState, actions: ConnectorsActions, failed: readonly FailedServer[] = []): Node[] {
  const rows = [...connectors.map((entry) => usedRow(entry, state, actions)), ...failed.map((server) => downRow(server, actions))]
  return [
    ...(connectors.length === 0 && failed.length === 0 ? [quiet(INVENTORY_TEXT.noConnectors)] : []),
    ...(rows.length > 0 ? [h('ul', { class: 'inv-connectors' }, ...rows)] : []),
    footer(failed, actions)
  ]
}
