import type { CommandRun, CommandSummary } from '../../shared/chatInventory'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { clock } from './connectorsSection'
import { empty, lead, leadIcon, rowName, textColumn } from './inventoryRows'
import { INVENTORY_TEXT } from './inventoryText'

/** Commands listed before "Show all". */
const COMMANDS_SHOWN = 12

export interface CommandsActions {
  showAll(): void
  menu(run: CommandRun, anchor: HTMLElement): void
}

/** "62" for the header, or "62 · 2 failed". */
export function commandsCount(commands: CommandSummary): string {
  if (commands.count === 0) return ''
  return commands.failed > 0 ? `${commands.count} · ${INVENTORY_TEXT.failed(commands.failed)}` : String(commands.count)
}

function commandRow(run: CommandRun, actions: CommandsActions): HTMLElement {
  const time = clock(run.at)
  const row: HTMLButtonElement = h(
    'button',
    { class: 'inv-cmd-row inv-rw', type: 'button', title: run.text, 'aria-haspopup': 'menu', 'data-inv-focus': `cmd:${run.id}`, onClick: () => actions.menu(run, row) },
    lead(run.failed ? leadIcon(ICONS.close, 'fail', INVENTORY_TEXT.failedTag) : leadIcon(ICONS.toolShell)),
    run.description
      ? textColumn(rowName(run.description), h('code', { class: 'inv-rw-m inv-cmd-text', dir: 'ltr' }, run.text))
      : textColumn(h('code', { class: 'inv-rw-n mono inv-cmd-text', dir: 'ltr' }, run.text), null),
    h(
      'span',
      { class: 'inv-rw-r' },
      run.failed ? h('span', { class: 'inv-cmd-failed' }, INVENTORY_TEXT.failedTag) : null,
      run.byHelper ? h('span', {}, INVENTORY_TEXT.helper) : null,
      time ? h('time', { datetime: new Date(run.at).toISOString() }, time) : null,
      h('span', { class: 'inv-rw-more', 'aria-hidden': 'true' }, icon(ICONS.more))
    )
  )
  return h('li', { class: `inv-cmd${run.failed ? ' failed' : ''}`, 'data-inv-item': `cmd:${run.id}`, 'data-inv-sig': run.failed ? 'failed' : '' }, row)
}

/** The commands the session ran, newest first, each with what it was for when the agent said. */
export function commandsBody(commands: CommandSummary, showAll: boolean, actions: CommandsActions): Node[] {
  if (commands.count === 0) return [empty(INVENTORY_TEXT.noCommands)]
  const shown = showAll ? commands.recent : commands.recent.slice(0, COMMANDS_SHOWN)
  const dropped = commands.count - commands.recent.length
  const nodes: Node[] = [h('ol', { class: 'inv-rw-list inv-cmds', 'aria-label': INVENTORY_TEXT.sections.commands }, ...shown.map((run) => commandRow(run, actions)))]
  if (shown.length < commands.recent.length) nodes.push(h('button', { class: 'inv-more', type: 'button', onClick: () => actions.showAll() }, INVENTORY_TEXT.showAll(commands.recent.length)))
  else if (dropped > 0) nodes.push(h('p', { class: 'inv-quiet' }, INVENTORY_TEXT.olderCommands(dropped)))
  return nodes
}
