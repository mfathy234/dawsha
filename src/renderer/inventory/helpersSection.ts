import type { HelperEntry } from '../../shared/chatInventory'
import { formatElapsed, formatTokens } from '../../shared/inventoryHelpers'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { empty, lead, leadIcon, rowMeta, rowName, spinner, textColumn } from './inventoryRows'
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

const stateMark = (helper: HelperEntry): HTMLElement => {
  const label = INVENTORY_TEXT.helperStates[helper.status]
  if (helper.status === 'running') return spinner(label)
  return leadIcon(helper.status === 'done' ? ICONS.circleCheck : helper.status === 'failed' ? ICONS.circleAlert : ICONS.close, helper.status, label)
}

/** "worker · sonnet · 2m 14s · ↓ 3.2k tokens": kind, model, time and tokens, whichever are known. */
function metaLine(helper: HelperEntry): HTMLElement {
  const running = helper.status === 'running'
  const elapsed = running ? helperElapsed(helper.startedAt, Date.now()) : helper.durationMs > 0 ? formatElapsed(helper.durationMs) : ''
  const time = running && helper.startedAt > 0 ? h('span', { 'data-helper-start': String(helper.startedAt) }, elapsed) : elapsed ? h('span', {}, elapsed) : null
  const tokens = helper.tokens > 0 ? h('span', { title: INVENTORY_TEXT.helperTokensTitle(helper.tokensFinal) }, INVENTORY_TEXT.helperTokens(formatTokens(helper.tokens), helper.tokensFinal)) : null
  const parts = [h('span', {}, helper.type), helper.model ? h('span', {}, helper.model) : null, time, tokens].filter((part): part is HTMLElement => part !== null)
  return rowMeta(...parts.flatMap((part, index) => (index === 0 ? [part] : [' · ', part])))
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

/** One row per helper, running first: what it is doing (or its task once done) over its kind, model, time and tokens. A row opens its details. */
export function helpersBody(helpers: readonly HelperEntry[], state: HelpersState, actions: HelpersActions): Node[] {
  if (helpers.length === 0) return [empty(INVENTORY_TEXT.noHelpers)]
  return [
    h(
      'ul',
      { class: 'inv-rw-list inv-helpers' },
      ...helpers.map((helper) => {
        const open = state.open === helper.id
        const detailId = `inv-helper-${helper.id}`
        const what = helper.status === 'running' ? helper.activity || helper.description : helper.description || helper.activity
        const ended = helper.status === 'failed' || helper.status === 'stopped'
        return h(
          'li',
          { class: `inv-helper ${helper.status}${open ? ' open' : ''}`, 'data-inv-item': `h:${helper.id}`, 'data-inv-sig': `${helper.status}:${helper.activity}:${helper.tokens}` },
          h(
            'button',
            { class: 'inv-helper-row inv-rw', type: 'button', 'aria-expanded': String(open), 'aria-controls': detailId, 'data-inv-focus': `h:${helper.id}`, onClick: () => actions.toggle(helper.id) },
            lead(stateMark(helper)),
            textColumn(rowName(what), metaLine(helper)),
            h(
              'span',
              { class: 'inv-rw-r' },
              ended ? h('span', { class: `inv-helper-end ${helper.status}` }, INVENTORY_TEXT.helperStates[helper.status]) : null,
              h('span', { class: 'inv-conn-chevron', 'aria-hidden': 'true' }, icon(ICONS.chevronRight))
            )
          ),
          open ? details(helper, detailId) : null
        )
      })
    )
  ]
}
