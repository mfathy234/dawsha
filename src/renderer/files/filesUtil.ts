import { currentBundle } from '../themeManager'
import type { EditorTheme } from './editorApi'

export type CheckoutsRefresh = 'ok' | 'failed' | 'stale'

export const baseName = (path: string): string => path.slice(path.lastIndexOf('/') + 1)
export const themeKind = (): EditorTheme => (currentBundle().theme.kind === 'light' ? 'light' : 'dark')
export const folderTail = (folder: string): string => folder.replace(/\\/g, '/').replace(/\/+$/, '').split('/').pop() ?? folder
export const wait = (ms: number): Promise<void> => new Promise((resolve) => window.setTimeout(resolve, ms))
