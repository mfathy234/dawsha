import type { HistorySource } from './localHistoryCaps'

export const LOCAL_HISTORY_IPC = {
  list: 'localHistory:list',
  read: 'localHistory:read',
  snapshot: 'localHistory:snapshot'
} as const satisfies Record<string, `localHistory:${string}`>

export interface HistoryVersion {
  id: string
  at: number
  source: HistorySource
  by?: string
  label?: string
  size: number
}

export type HistoryList = { ok: true; versions: HistoryVersion[] } | { ok: false; error: string }
export type HistoryRead = { ok: true; text: string } | { ok: false; error: string }
export type HistorySnapshotResult = { ok: true } | { ok: false; error: string }

export interface LocalHistoryApi {
  /** Saved versions of one file, newest first, with the file's git commits when `git` is set. Nothing is listed until asked. */
  list(request: { folder: string; path: string; git?: boolean }): Promise<HistoryList>
  read(request: { folder: string; path: string; id: string }): Promise<HistoryRead>
  /** Keeps text that is about to be replaced (the buffer before a restore or a merge). */
  snapshot(request: { folder: string; path: string; text: string; source: 'buffer' | 'disk' }): Promise<HistorySnapshotResult>
}
