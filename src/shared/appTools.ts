import type { ClipKind } from './clipboardHistory'
import type { StoredNotification } from './notifications'

export const APP_TOOLS_IPC = {
  notificationsLoad: 'app-tools:notifications-load',
  notificationsSave: 'app-tools:notifications-save',
  clipPage: 'app-tools:clip-page',
  clipText: 'app-tools:clip-text',
  clipCopy: 'app-tools:clip-copy',
  clipPin: 'app-tools:clip-pin',
  clipRemove: 'app-tools:clip-remove',
  clipClear: 'app-tools:clip-clear',
  clipNote: 'app-tools:clip-note',
  clipChanged: 'app-tools:clip-changed'
} as const

export interface AppToolsApi {
  loadNotifications(): Promise<StoredNotification[]>
  saveNotifications(list: StoredNotification[]): void
  clips: ClipboardHistoryApi
}

export interface ClipItem {
  id: string
  /** The start of the text; the whole text stays in main until it is pasted or copied. */
  preview: string
  truncated: boolean
  length: number
  kind: ClipKind
  at: number
  pinned: boolean
}

export interface ClipPage {
  items: ClipItem[]
  /** Clips matching the search and tab. */
  total: number
  pinned: number
  all: number
  /** False when the OS cannot encrypt, so the history lives in memory only. */
  persisted: boolean
}

export interface ClipQuery {
  query: string
  pinnedOnly: boolean
  offset: number
  limit: number
}

export interface ClipboardHistoryApi {
  page(query: ClipQuery): Promise<ClipPage>
  text(id: string): Promise<string | null>
  /** Puts a clip back on the system clipboard. */
  copy(id: string): Promise<boolean>
  togglePin(id: string): Promise<void>
  remove(id: string): Promise<void>
  clearUnpinned(): Promise<number>
  /** A copy made through the page's own clipboard API, which main cannot see. */
  note(text: string): void
  onChanged(listener: () => void): () => void
}
