import type { InventoryPlan } from '../../shared/chatInventory'
import { h } from '../dom'
import type { TabAgent } from '../../shared/types'
import { ICONS } from '../icons'
import { empty, lead, leadIcon, ring, rowName, spinner, textColumn } from './inventoryRows'
import { INVENTORY_TEXT, todoEmptyText } from './inventoryText'
import { resetTodoTools, todoToolsOn } from './todoTools'
import { openSettings } from '../actions'

export const quiet = (text: string): HTMLElement => h('p', { class: 'inv-quiet' }, text)

const doneCount = (plan: InventoryPlan): number => plan.steps.filter((step) => step.status === 'completed').length

/** "3 of 7" for the header and the summary, or nothing before there is a list. */
export function todoCount(plan: InventoryPlan): string {
  return plan.steps.length === 0 ? '' : `${doneCount(plan)} of ${plan.steps.length}`
}

/** The empty card: the plain line, or, when Claude's to-do switches are off, why and a way to turn them on. */
function emptyTodo(agent: TabAgent): Node[] {
  const toolsOn = todoToolsOn()
  const line = empty(todoEmptyText(agent, toolsOn))
  if (agent !== 'claude' || toolsOn !== false) return [line]
  const open = h('button', { class: 'btn small inv-todo-tools', type: 'button', onClick: () => { resetTodoTools(); openSettings('features') } }, INVENTORY_TEXT.turnOnTodoTools)
  return [line, open]
}

const ROW_CLASS = { completed: 'dn', in_progress: 'cur', pending: 'pend' } as const

/** One step: a lead mark (done check, spinner for the step under way, hollow ring for the rest) and its text. */
function stepRow(step: InventoryPlan['steps'][number]): HTMLElement {
  const label = INVENTORY_TEXT.todoStates[step.status] ?? ''
  const mark = step.status === 'completed' ? leadIcon(ICONS.circleCheck, 'done', label) : step.status === 'in_progress' ? spinner(label) : ring(label)
  const text = step.status === 'in_progress' && step.active ? step.active : step.text
  return h('li', { class: `inv-rw ${ROW_CLASS[step.status]}` }, lead(mark), textColumn(rowName(text, 'reg'), null), h('span'))
}

/** A thin progress bar, then the steps: done ones grey, the one under way with a spinner and its present tense, the rest plain. */
export function todoBody(plan: InventoryPlan, agent: TabAgent): Node[] {
  if (plan.steps.length === 0) return emptyTodo(agent)
  const done = doneCount(plan)
  const percent = Math.round((done / plan.steps.length) * 100)
  return [
    ...(plan.title ? [h('p', { class: 'inv-plan-title', dir: 'auto' }, plan.title)] : []),
    h(
      'div',
      { class: 'inv-progress', role: 'progressbar', 'aria-label': INVENTORY_TEXT.progress, 'aria-valuemin': '0', 'aria-valuemax': String(plan.steps.length), 'aria-valuenow': String(done), 'aria-valuetext': INVENTORY_TEXT.progressText(done, plan.steps.length) },
      h('span', { class: 'inv-progress-fill', style: `width:${percent}%` })
    ),
    h('ul', { class: 'inv-rw-list inv-todos', dir: 'auto', 'aria-label': INVENTORY_TEXT.sections.todo }, ...plan.steps.map(stepRow))
  ]
}
