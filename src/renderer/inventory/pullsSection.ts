import type { PullEntry } from '../../shared/chatInventory'
import { isPullUrl } from '../../shared/inventoryPulls'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { quiet } from './todoSection'
import { INVENTORY_TEXT } from './inventoryText'

export interface PullsActions {
  open(pull: PullEntry): void
  menu(pull: PullEntry, anchor: HTMLElement): void
}

/** The title it was opened with, else its repository and number. */
export const pullName = (pull: PullEntry): string => pull.title || `${pull.repo} #${pull.number}`

const STATE_TONE: Record<PullEntry['state'], string> = { opened: ' accent', merged: ' done', closed: '', seen: '' }

/**
 * One row per pull request, most recent first, in the Artifacts card's row style. A row opens it in the
 * browser; the second line says where it lives: GitHub or Azure DevOps, and the repository and number when the
 * first line is a title rather than those.
 */
export function pullsBody(pulls: readonly PullEntry[], actions: PullsActions): Node[] {
  if (pulls.length === 0) return [quiet(INVENTORY_TEXT.noPulls)]
  return [
    h(
      'ul',
      { class: 'inv-artifacts inv-pulls' },
      ...pulls.map((pull) => {
        const name = pullName(pull)
        const state = INVENTORY_TEXT.pullStates[pull.state] ?? ''
        const more: HTMLButtonElement = h(
          'button',
          { class: 'inv-artifact-more', type: 'button', 'aria-haspopup': 'menu', 'aria-label': INVENTORY_TEXT.pullActions(name), onClick: () => actions.menu(pull, more) },
          icon(ICONS.more)
        )
        return h(
          'li',
          { class: 'inv-artifact inv-pull', 'data-inv-item': `p:${pull.key}`, 'data-inv-sig': `${pull.state}:${pull.title}` },
          h(
            'button',
            { class: 'inv-artifact-open', type: 'button', disabled: !isPullUrl(pull.url), title: pull.url, 'aria-label': INVENTORY_TEXT.pullOpen(name), 'data-inv-focus': `p:${pull.key}`, onClick: () => actions.open(pull) },
            h('span', { class: 'inv-artifact-text' },
              h('span', { class: 'inv-artifact-title', dir: 'auto' }, name),
              h('span', { class: 'inv-artifact-meta', dir: 'auto' }, pull.title ? `${INVENTORY_TEXT.pullHosts[pull.host] ?? ''} · ${pull.repo} #${pull.number}` : (INVENTORY_TEXT.pullHosts[pull.host] ?? ''))
            ),
            state ? h('span', { class: `inv-tag${STATE_TONE[pull.state]}` }, state) : null
          ),
          more
        )
      })
    )
  ]
}
