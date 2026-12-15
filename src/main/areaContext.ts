import type { BrowserWindow } from 'electron'

export interface AreaIpcContext {
  known: (folder: unknown) => Promise<string | null>
  window: () => BrowserWindow | null
}
