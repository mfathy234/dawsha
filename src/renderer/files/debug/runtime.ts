import type { RunMode } from '../../../shared/debug'
import type { EditorBridge } from './editorBridge'

/** What the Files view lends the debug feature. Set once by attachDebug. */
export interface DebugHostHooks {
  folder(): string | null
  prefix(): string
  visible(): boolean
  /** Opens a path (repo-relative) and puts the caret on a line. */
  openAt(path: string, line: number): void
  showPanel(id: string): void
  showDebugView(): void
  say(text: string): void
  /** The editor of the file in view and its repo path, when it has one. */
  active(): { path: string; line: number } | null
}

export const runtime: { host: DebugHostHooks | null; bridge: EditorBridge | null; run: ((id: string, mode: RunMode) => void) | null } = { host: null, bridge: null, run: null }

export const relativeToFolder = (path: string): string => {
  const prefix = runtime.host?.prefix() ?? ''
  return prefix && path.startsWith(prefix) ? path.slice(prefix.length) : path
}

export const repoPath = (file: string): string => `${runtime.host?.prefix() ?? ''}${file}`
