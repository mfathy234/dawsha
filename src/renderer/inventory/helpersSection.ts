import type { HelperEntry } from '../../shared/chatInventory'
import { formatElapsed, formatTokens } from '../../shared/inventoryHelpers'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { quiet } from './todoSection'
import { INVENTORY_TEXT } from './inventoryText'

export interface HelpersState {
  /** Id of the helper whose details are open; '' for none. */
  open: string
}

export interface HelpersActions {
  toggle(id: string): void
}

/** The elapsed time of a running helper, counted from when it started. */
export const helperElapsed = (startedAt: number, now: number): string => (startedAt > 0 ? formatElapsed(now - startedAt) : '')

const stateMark = (helper: HelperEntry): HTMLElement =>
  helper.status === 'running'
    ? h('span', { class: 'inv-helper-state', role: 'img', 'aria-label': INVENTORY_TEXT.helperStates.running }, h('span', { class: 'inv-helper-spinner', 'aria-hidden': 'true' }))
    : h('span', { class: 'inv-helper-state', role: 'img', 'aria-label': INVENTORY_TEXT.helperStates[helper.status] }, icon(helper.status === 'done' ? ICONS.check : ICONS.close))

function timeAndTokens(helper: HelperEntry): HTMLElement {
  const running = helper.status === 'running'
  const elapsed = running ? helperElapsed(helper.startedAt, Date.now()) : helper.durationMs > 0 ? formatElapsed(helper.durationMs) : ''
  const time = running && helper.startedAt > 0 ? h('span', { 'data-helper-start': String(helper.startedAt) }, elapsed) : elapsed ? h('span', {}, elapsed) : null
  const tokens = helper.tokens > 0 ? h('span', { title: INVENTORY_TEXT.helperTokensTitle(helper.tokensFinal) }, INVENTORY_TEXT.helperTokens(formatTokens(helper.tokens), helper.tokensFinal)) : null
  return h('span', { class: 'inv-helper-meta' }, ...(time && tokens ? [time, ' · ', tokens] : [time, tokens]))
}

function details(helper: HelperEntry, id: string): HTMLElement {
  const rows = [
    [INVENTORY_TEXT.helperTask, helper.description],
    [INVENTORY_TEXT.helperModel, helper.model],
    [INVENTORY_TEXT.helperBranch, helper.branch],
    [INVENTORY_TEXT.helperFolder, helper.worktree]
  ].filter(([, value]) => value !== '')
  const steps = helper.recent.length > 0 ? [h('dt', {}, INVENTORY_TEXT.helperRecent), h('dd', {}, h('ol', { class: 'inv-helper-steps', dir: 'auto' }, ...[...helper.recent].reverse().map((step) => h('li', {}, step))))] : []
  return h('dl', { class: 'inv-helper-detail', id, 'aria-label': INVENTORY_TEXT.helperRow(helper.type, helper.description) }, ...rows.flatMap(([name, value]) => [h('dt', {}, name), h('dd', { dir: 'auto' }, value)]), ...steps)
}

/** One row per helper, running first: a spinner or a mark, its kind, what it is doing (or its task once done), its time and tokens. A row opens its details. */
export function helpersBody(helpers: readonly HelperEntry[], state: HelpersState, actions: HelpersActions): Node[] {
  if (helpers.length === 0) return [quiet(INVENTORY_TEXT.noHelpers)]
  return [
    h(
      'ul',
      { class: 'inv-helpers' },
      ...helpers.map((helper) => {
        const open = state.open === helper.id
        const detailId = `inv-helper-${helper.id}`
        const what = helper.status === 'running' ? helper.activity || helper.description : helper.description || helper.activity
        return h(
          'li',
          { class: `inv-helper ${helper.status}${open ? ' open' : ''}`, 'data-inv-item': `h:${helper.id}`, 'data-inv-sig': `${helper.status}:${helper.activity}:${helper.tokens}` },
          h(
            'button',
            { class: 'inv-helper-row', type: 'button', 'aria-expanded': String(open), 'aria-controls': detailId, 'data-inv-focus': `h:${helper.id}`, onClick: () => actions.toggle(helper.id) },
            stateMark(helper),
            h('span', { class: 'inv-tag' }, helper.type),
            h('span', { class: 'inv-helper-what', dir: 'auto', title: helper.description }, what),
            timeAndTokens(helper)
          ),
          open ? details(helper, detailId) : null
        )
      })
    )
  ]
}
