import { canOfferStop, formatUptime, portUrl, visiblePorts, type DevPort, type DevPortsResult, type PortConflict } from '../../shared/devPorts'
import { saveSettings, focusPane } from '../actions'
import { openContextMenu } from '../components/contextMenu'
import { derivePanes } from '../derive'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { store, type AppState } from '../state'
import { copyPortUrl, openPort, openPortInDawsha, stopPort } from './portActions'
import { devPortsStore } from './devPortsStore'
import './devPorts.css'

export interface PortsScope {
  /** Terminal tabs of one session; leave out for every port. */
  tabIds?: ReadonlySet<string>
}

/** "Refactor billing hooks · web-app" for the session that holds a tab, or null when no open session does. */
export function sessionOfTab(state: AppState, tabId: string | null): { paneId: string; title: string } | null {
  if (!tabId) return null
  const pane = state.panes.find(item => item.tabs.some(tab => tab.id === tabId))
  if (!pane) return null
  const view = derivePanes(state).find(item => item.pane.id === pane.id)
  const title = view?.title ?? 'Session'
  return { paneId: pane.id, title: view?.project?.name ? `${title} · ${view.project.name}` : title }
}

/** Everything a view paints from, reduced to a string so a repaint happens only when something shows differently. */
export function portsKey(state: AppState, scope: PortsScope): string {
  const result = devPortsStore.result
  const minute = Math.floor(state.now / 60_000)
  if (!result?.ok) return JSON.stringify([result?.ok, result?.ok === false ? result.error : devPortsStore.loading, scope.tabIds ? [...scope.tabIds] : null])
  const owners = result.ports.map(port => [port.port, port.pid, port.name, port.run?.id, port.https, port.tabId, port.noise, sessionOfTab(state, port.tabId)?.title ?? null])
  return JSON.stringify([owners, result.conflicts.map(item => [item.port, item.tabId, sessionOfTab(state, item.tabId)?.title]), state.settings.showAllPorts, minute, scope.tabIds ? [...scope.tabIds] : null])
}

const uptimeOf = (port: DevPort): string => port.startedAt === null ? '' : formatUptime(Date.now() - port.startedAt)

function menu(port: DevPort, owner: string | null, anchor: HTMLElement): void {
  const rect = anchor.getBoundingClientRect()
  openContextMenu({
    x: rect.left, y: rect.bottom, anchor: rect, label: `Actions for port ${port.port}`, returnFocus: anchor,
    entries: [
      { label: 'Open in browser', run: () => openPort(port) },
      { label: "Open in Dawsha's browser", run: () => openPortInDawsha(port) },
      { label: 'Copy address', run: () => copyPortUrl(port) },
      ...(canOfferStop(port) ? ['separator' as const, { label: `Stop ${port.name}…`, run: () => void stopPort(port, owner) }] : [])
    ]
  })
}

const textButton = (label: string, run: () => void, title?: string): HTMLButtonElement => h('button', { type: 'button', class: 'btn ghost small dp-act', title: title ?? label, onClick: run }, label)

function portRow(port: DevPort, owner: string | null, showOwner: boolean): HTMLElement {
  const up = uptimeOf(port)
  const who = showOwner ? owner ?? 'Outside Dawsha' : null
  const meta = [port.name, `PID ${port.pid}`, who].filter((part): part is string => part !== null).join(' · ')
  const more = h('button', { type: 'button', class: 'icon-btn dp-more', 'aria-label': `Actions for port ${port.port}`, 'aria-haspopup': 'menu', title: 'Actions', onClick: () => menu(port, owner, more) }, icon(ICONS.more))
  return h('li', { class: 'dp-row', 'data-port': String(port.port), title: up ? `${meta} · up ${up}` : meta },
    h('span', { class: 'dp-num' }, String(port.port)),
    h('button', { type: 'button', class: 'dp-url', title: `Open ${portUrl(port)}`, 'aria-label': `Open ${portUrl(port)}`, onClick: () => openPort(port) }, h('span', { class: 'dp-host' }, 'localhost'), h('span', { class: 'dp-colon' }, `:${port.port}`)),
    h('span', { class: 'dp-meta' }, meta),
    port.command ? h('span', { class: 'dp-cmd', title: port.command }, port.command) : h('span', { class: 'dp-cmd' }),
    h('span', { class: 'dp-up' }, up),
    h('span', { class: 'dp-acts' },
      textButton('Open', () => openPort(port), 'Open in the default browser'),
      textButton('Browser', () => openPortInDawsha(port), "Open in Dawsha's browser"),
      textButton('Copy', () => copyPortUrl(port), 'Copy the address'),
      canOfferStop(port) ? textButton('Stop…', () => void stopPort(port, owner), `Stop ${port.name} on port ${port.port}`) : null),
    more)
}

function conflictCard(conflict: PortConflict, ports: readonly DevPort[], state: AppState): HTMLElement | null {
  const holder = ports.find(port => port.port === conflict.port && port.pid === conflict.holderPid)
  if (!holder) return null
  const wanted = sessionOfTab(state, conflict.tabId)
  const holderOwner = sessionOfTab(state, holder.tabId)
  const up = uptimeOf(holder)
  const held = holderOwner ? `${holder.name} from ${holderOwner.title}` : `${holder.name}, which Dawsha did not start,`
  return h('div', { class: 'dp-conflict', role: 'status' },
    h('b', {}, `Port ${conflict.port} is taken.`),
    ` ${wanted?.title ?? 'A session'} tried to use it, but ${held} holds it (PID ${holder.pid}${up ? `, up ${up}` : ''}).`,
    h('div', { class: 'dp-choices' },
      canOfferStop(holder) ? textButton(`Stop ${holder.name}…`, () => void stopPort(holder, holderOwner?.title ?? null)) : null,
      wanted ? textButton('Show terminal', () => focusPane(wanted.paneId)) : null))
}

const hiddenNote = (hidden: number, showAll: boolean): HTMLElement | null => {
  if (hidden === 0 && !showAll) return null
  const toggle = h('button', { type: 'button', class: 'dp-link', onClick: () => { store.set(s => ({ ...s, settings: { ...s.settings, showAllPorts: !showAll } })); void saveSettings({ showAllPorts: !showAll }) } }, showAll ? 'Hide them' : 'Show')
  return h('p', { class: 'dp-hidden' }, showAll ? 'Showing system and background ports · ' : `${hidden} system and background port${hidden === 1 ? '' : 's'} hidden · `, toggle)
}

export interface PortsText {
  empty: string
  emptyHint: string
}

/** The body of a ports view: failure, empty state, conflicts and rows, grouped by session on Home. */
export function portsBody(state: AppState, scope: PortsScope, text: PortsText): Node[] {
  const result: DevPortsResult | null = devPortsStore.result
  if (!result) return [h('p', { class: 'hw-empty inv-quiet', role: 'status' }, 'Reading ports…')]
  if (!result.ok) return [h('p', { class: 'hw-empty inv-quiet', role: 'status' }, `Could not read ports. ${result.error}`), h('button', { type: 'button', class: 'btn small', onClick: () => void devPortsStore.refresh() }, 'Try again')]
  const inScope = (port: DevPort): boolean => !scope.tabIds || (port.tabId !== null && scope.tabIds.has(port.tabId))
  const shown = visiblePorts(result.ports, state.settings.showAllPorts).filter(inScope)
  const hidden = result.ports.filter(inScope).length - shown.length
  const conflicts = result.conflicts.filter(item => !scope.tabIds || scope.tabIds.has(item.tabId) || result.ports.some(port => port.pid === item.holderPid && port.tabId !== null && scope.tabIds?.has(port.tabId)))
    .map(item => conflictCard(item, result.ports, state)).filter((node): node is HTMLElement => node !== null)
  const note = scope.tabIds ? null : hiddenNote(hidden, state.settings.showAllPorts)
  if (shown.length === 0) return [...conflicts, h('p', { class: 'hw-empty inv-quiet', role: 'status' }, text.empty), h('p', { class: 'dp-hint' }, text.emptyHint), ...(note ? [note] : [])]
  const owned = shown.filter(port => port.tabId !== null || port.run)
  const outside = shown.filter(port => port.tabId === null && !port.run)
  const rows = (ports: DevPort[], showOwner: boolean): HTMLElement => h('ul', { class: 'dp-list' }, ...ports.map(port => portRow(port, port.run?.name ?? sessionOfTab(state, port.tabId)?.title ?? null, showOwner)))
  if (scope.tabIds) return [...conflicts, rows(owned, false)]
  const group = (title: string, ports: DevPort[], showOwner: boolean): Node[] => ports.length === 0 ? [] : [owned.length > 0 && outside.length > 0 ? h('div', { class: 'dp-group' }, title) : null, rows(ports, showOwner)].filter((node): node is HTMLElement => node !== null)
  return [...conflicts, ...group('From Dawsha', owned, true), ...group('Outside Dawsha', outside, true), note].filter((node): node is Node => node !== null)
}
