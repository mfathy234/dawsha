import type { PullEntry } from '../../shared/chatInventory'
import { isPullUrl } from '../../shared/inventoryPulls'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { agoShort, splitPulls } from './inventoryModel'
import { moreButton } from './inventoryRows'
import { INVENTORY_TEXT } from './inventoryText'
import { quiet } from './todoSection'

export interface PullsState {
  /** The Earlier group is open. */
  earlierOpen: boolean
}

export interface PullsActions {
  open(pull: PullEntry): void
  menu(pull: PullEntry, anchor: HTMLElement): void
  /** Remembers whether Earlier is open, so a redraw keeps it. */
  setEarlier(open: boolean): void
}

/** The title it was opened with, else its repository and number. */
export const pullName = (pull: PullEntry): string => pull.title || `${pull.repo} #${pull.number}`

const GLYPHS: Record<PullEntry['state'], string> = { opened: ICONS.prOpen, merged: ICONS.prMerged, closed: ICONS.prClosed, seen: ICONS.prOpen }
const HOST_MARKS: Record<string, string> = { github: 'GH', azure: 'ADO' }

const glyph = (state: PullEntry['state']): HTMLElement =>
  h('span', { class: `inv-pr-g ${state}`, role: 'img', 'aria-label': INVENTORY_TEXT.pullStateLabels[state] ?? state, title: INVENTORY_TEXT.pullStateLabels[state] ?? state }, icon(GLYPHS[state]))

const hostMark = (pull: PullEntry): HTMLElement => {
  const name = INVENTORY_TEXT.pullHosts[pull.host] ?? ''
  return h('span', { class: 'inv-host', role: 'img', 'aria-label': name, title: name }, HOST_MARKS[pull.host] ?? name)
}

/** "GH owner/repo #412 · opened 12 min ago"; a row without a title leaves the repo out, since it is the title. */
function meta(pull: PullEntry): HTMLElement {
  const ago = agoShort(pull.lastAt, Date.now())
  const word = INVENTORY_TEXT.pullWords[pull.state] ?? ''
  return h(
    'span',
    { class: 'inv-pr-meta', dir: 'auto' },
    hostMark(pull),
    ' ',
    pull.title ? `${pull.repo} #${pull.number} · ` : null,
    word,
    ago ? ' ' : null,
    ago ? h('span', { 'data-inv-ago': String(pull.lastAt) }, ago) : null
  )
}

function pullRow(pull: PullEntry, actions: PullsActions, quietRow: boolean): HTMLElement {
  const name = pullName(pull)
  const more: HTMLButtonElement = moreButton('inv-pr-more', INVENTORY_TEXT.pullActions(name), () => actions.menu(pull, more))
  return h(
    'li',
    { class: `inv-pull${quietRow ? ' quiet' : ''}`, 'data-inv-item': `p:${pull.key}`, 'data-inv-sig': `${pull.state}:${pull.title}` },
    h(
      'button',
      { class: 'inv-pr-open', type: 'button', disabled: !isPullUrl(pull.url), title: pull.url, 'aria-label': INVENTORY_TEXT.pullOpen(name), 'data-inv-focus': `p:${pull.key}`, onClick: () => actions.open(pull) },
      glyph(pull.state),
      h('span', { class: 'inv-pr-text' }, h('span', { class: `inv-pr-title${pull.title ? '' : ' mono'}`, dir: 'auto' }, name), meta(pull))
    ),
    more
  )
}

/** "Earlier (n)": a button that folds the finished pull requests in place, so the animation survives. */
function earlierGroup(earlier: readonly PullEntry[], state: PullsState, actions: PullsActions): HTMLElement {
  const id = 'inv-pulls-earlier'
  const list = h('ul', { class: 'inv-pull-list' }, ...earlier.map((pull) => pullRow(pull, actions, true)))
  const inner = h('div', { class: 'inv-xp-in' }, list)
  const wrap = h('div', { class: 'inv-xp', id, role: 'group', 'aria-label': INVENTORY_TEXT.earlier(earlier.length) }, inner)
  const apply = (open: boolean): void => {
    wrap.classList.toggle('open', open)
    wrap.toggleAttribute('inert', !open)
    button.setAttribute('aria-expanded', String(open))
  }
  const button: HTMLButtonElement = h(
    'button',
    { class: 'inv-earlier', type: 'button', 'aria-expanded': 'false', 'aria-controls': id, 'data-inv-focus': 'earlier', onClick: () => {
      const open = button.getAttribute('aria-expanded') !== 'true'
      apply(open)
      actions.setEarlier(open)
    } },
    h('span', { class: 'inv-conn-chevron', 'aria-hidden': 'true' }, icon(ICONS.chevronRight)),
    INVENTORY_TEXT.earlier(earlier.length)
  )
  apply(state.earlierOpen)
  return h('div', { class: 'inv-earlier-group' }, button, wrap)
}

/**
 * Open pull requests first, each with a glyph for its state (open, merged, closed, or only seen) and a second line
 * of host, repository, number and age. Merged, closed and seen ones fold under "Earlier (n)", closed by default.
 */
export function pullsBody(pulls: readonly PullEntry[], state: PullsState, actions: PullsActions): Node[] {
  if (pulls.length === 0) return [quiet(INVENTORY_TEXT.noPulls), h('p', { class: 'inv-hint' }, INVENTORY_TEXT.noPullsHint)]
  const { live, earlier } = splitPulls(pulls)
  return [
    live.length > 0 ? h('ul', { class: 'inv-pull-list' }, ...live.map((pull) => pullRow(pull, actions, false))) : quiet(INVENTORY_TEXT.nothingOpen),
    earlier.length > 0 ? earlierGroup(earlier, state, actions) : null
  ].filter((node): node is HTMLElement => node !== null)
}
