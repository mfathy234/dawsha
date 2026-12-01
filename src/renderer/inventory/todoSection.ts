import type { InventoryPlan } from '../../shared/chatInventory'
import { todoCard } from '../chat/chatCards'
import { h } from '../dom'
import type { TabAgent } from '../../shared/types'
import { INVENTORY_TEXT, todoEmptyText } from './inventoryText'

export const quiet = (text: string): HTMLElement => h('p', { class: 'inv-quiet' }, text)

const doneCount = (plan: InventoryPlan): number => plan.steps.filter((step) => step.status === 'completed').length

/** "3 of 7" for the header and the summary, or nothing before there is a list. */
export function todoCount(plan: InventoryPlan): string {
  return plan.steps.length === 0 ? '' : `${doneCount(plan)} of ${plan.steps.length}`
}

/** A progress bar, then the list drawn with the chat's own to-do card. A step in progress reads in its present tense. */
export function todoBody(plan: InventoryPlan, agent: TabAgent): Node[] {
  if (plan.steps.length === 0) return [quiet(todoEmptyText(agent))]
  const done = doneCount(plan)
  const percent = Math.round((done / plan.steps.length) * 100)
  const todos = plan.steps.map((step) => ({ text: step.status === 'in_progress' && step.active ? step.active : step.text, status: step.status }))
  return [
    ...(plan.title ? [h('p', { class: 'inv-plan-title', dir: 'auto' }, plan.title)] : []),
    h(
      'div',
      { class: 'inv-progress', role: 'progressbar', 'aria-label': INVENTORY_TEXT.progress, 'aria-valuemin': '0', 'aria-valuemax': String(plan.steps.length), 'aria-valuenow': String(done), 'aria-valuetext': INVENTORY_TEXT.progressText(done, plan.steps.length) },
      h('span', { class: 'inv-progress-fill', style: `width:${percent}%` })
    ),
    todoCard(todos)
  ]
}
