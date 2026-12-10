import type { HistoryEntry } from '../../shared/http/types'
import { http } from './httpClient'
import { httpUi } from './httpState'

let entries: readonly HistoryEntry[] = []
let loadedFor: string | null | undefined
let subscribed = false

export const allHistory = (): readonly HistoryEntry[] => entries

export async function refreshHistory(): Promise<void> {
  const project = httpUi.state.projectDir
  loadedFor = project
  entries = await http().history(project).catch((): HistoryEntry[] => [])
  httpUi.set({}, 'request', 'page')
}

export function ensureHistory(): void {
  if (!subscribed) {
    subscribed = true
    http().onHistory(() => void refreshHistory())
  }
  if (loadedFor !== httpUi.state.projectDir) void refreshHistory()
}
