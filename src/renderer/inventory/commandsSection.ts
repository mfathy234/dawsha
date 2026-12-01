import type { CommandRun, CommandSummary } from '../../shared/chatInventory'
import { h } from '../dom'
import { clock } from './connectorsSection'
import { quiet } from './todoSection'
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
    { class: 'inv-cmd-row', type: 'button', title: run.text, 'aria-haspopup': 'menu', 'data-inv-focus': `cmd:${run.id}`, onClick: () => actions.menu(run, row) },
    h('span', { class: 'inv-call-dot', 'aria-hidden': 'true' }),
    h(
      'span',
      { class: 'inv-cmd-main' },
      run.description ? h('span', { class: 'inv-cmd-desc', dir: 'auto' }, run.description) : null,
      h('code', { class: 'inv-cmd-text' }, run.text)
    ),
    run.byHelper ? h('span', { class: 'inv-tag' }, INVENTORY_TEXT.helper) : null,
    run.failed ? h('span', { class: 'inv-tag danger' }, INVENTORY_TEXT.failedTag) : null,
    time ? h('time', { class: 'inv-call-time', datetime: new Date(run.at).toISOString() }, time) : null
  )
  return h('li', { class: `inv-call inv-cmd${run.failed ? ' failed' : ''}`, 'data-inv-item': `cmd:${run.id}`, 'data-inv-sig': run.failed ? 'failed' : '' }, row)
}

/** The commands the session ran, newest first, each with what it was for when the agent said. */
export function commandsBody(commands: CommandSummary, showAll: boolean, actions: CommandsActions): Node[] {
  if (commands.count === 0) return [quiet(INVENTORY_TEXT.noCommands)]
  const shown = showAll ? commands.recent : commands.recent.slice(0, COMMANDS_SHOWN)
  const dropped = commands.count - commands.recent.length
  const nodes: Node[] = [h('ol', { class: 'inv-call-list inv-cmds', 'aria-label': INVENTORY_TEXT.sections.commands }, ...shown.map((run) => commandRow(run, actions)))]
  if (shown.length < commands.recent.length) nodes.push(h('button', { class: 'inv-more', type: 'button', onClick: () => actions.showAll() }, INVENTORY_TEXT.showAll(commands.recent.length)))
  else if (dropped > 0) nodes.push(quiet(INVENTORY_TEXT.olderCommands(dropped)))
  return nodes
}
