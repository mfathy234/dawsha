import { app } from 'electron'
import { join } from 'node:path'
import { HistoryStore } from './store'

let store: HistoryStore | null = null

/** The one store of the app, created on the first save; its folder is the app data folder, never a project. */
export function historyStore(): HistoryStore {
  if (!store) {
    store = new HistoryStore(join(app.getPath('userData'), 'local-history'))
  }
  return store
}

/** Writes what the store still holds; called on a confirmed quit, before the app closes. */
export function flushLocalHistory(): void {
  store?.flushSync()
}

/** Called after a save succeeded; failures never reach the save. */
export function recordSave(folder: string, rel: string, text: string): void {
  try {
    void historyStore().record(folder, rel, text, { source: 'you', label: 'Saved' }).catch(() => undefined)
  } catch { /* No app data folder (a unit test): nothing to keep. */ }
}

export function recordAgentEdit(folder: string, rel: string, text: string, agent: 'claude' | 'codex', at: number): void {
  try {
    void historyStore().record(folder, rel, text, { source: 'agent', by: agent === 'claude' ? 'Claude' : 'Codex', label: 'Edited by an agent', at }).catch(() => undefined)
  } catch { /* No app data folder (a unit test): nothing to keep. */ }
}
