import type { WorkItem } from './devops'

export type WorkStage = 'doing' | 'todo' | 'review'

export const STAGE_TITLE: Record<WorkStage, string> = {
  doing: 'In progress',
  todo: 'To do',
  review: 'Resolved, waiting to close'
}
export const STAGE_ORDER: readonly WorkStage[] = ['doing', 'todo', 'review']

const DOING = new Set(['active', 'in progress', 'doing', 'committed', 'started'])
const REVIEW = new Set(['resolved', 'in review', 'ready for test', 'testing', 'ready'])

/** Maps the many Azure DevOps process states (Agile, Scrum, Basic) and GitHub's Open onto three stages. */
export function workStage(state: string): WorkStage {
  const key = state.trim().toLowerCase()
  if (REVIEW.has(key)) return 'review'
  if (DOING.has(key)) return 'doing'
  return 'todo'
}

export function groupWorkItems<T extends WorkItem>(items: readonly T[]): Record<WorkStage, T[]> {
  const groups: Record<WorkStage, T[]> = { doing: [], todo: [], review: [] }
  for (const item of items) groups[workStage(item.state)].push(item)
  return groups
}

/** "User Story", "Task", "Bug" or "Issue"; "Item" when the service did not say. */
export const workTypeLabel = (type: string | undefined): string => (type ?? '').trim() || 'Item'
