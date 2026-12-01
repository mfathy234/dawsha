/**
 * Whether Claude Code's to-do switches are on, as the Claude Code features page reads them from
 * ~/.claude/settings.json. The To-do card asks only when it has no list to show, and at most every REFRESH_MS,
 * so an empty card never nags about switches that are already on.
 */
import { todoToolsState } from '../../shared/agentFeatures'
import { api } from '../api'

const REFRESH_MS = 30_000

let known: boolean | null = null
let checkedAt = 0
let pending: Promise<void> | null = null

/** The last known state; null before the first read finishes or when it failed. */
export const todoToolsOn = (): boolean | null => known

/** Reads the switches again if the last read is old, then calls `changed` when the answer moved. */
export function refreshTodoTools(changed: () => void, now = Date.now()): void {
  if (pending || now - checkedAt < REFRESH_MS) return
  checkedAt = now
  pending = api.agentFeatures
    .list()
    .then((result) => todoToolsState(result))
    .catch(() => null)
    .then((next) => {
      pending = null
      if (next === known) return
      known = next
      changed()
    })
}

/** Forget the last read, so the next refresh asks at once (after the person turned a switch on). */
export function resetTodoTools(): void {
  checkedAt = 0
}
