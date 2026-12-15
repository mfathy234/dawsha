import type { RunMode } from '../../../shared/debug'
import { toProjectPath, toRepoPath } from '../../../shared/projectPaths'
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

export const relativeToFolder = (path: string): string => toProjectPath(runtime.host?.prefix() ?? '', path)

export const repoPath = (file: string): string => toRepoPath(runtime.host?.prefix() ?? '', file)
