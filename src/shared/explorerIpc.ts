export const EXPLORER_IPC = {
  list: 'explorer:list',
  probe: 'explorer:probe',
  create: 'explorer:create',
  move: 'explorer:move'
} as const satisfies Record<string, `explorer:${string}`>

export type EntryKind = 'file' | 'folder'

export type ExplorerListResult =
  | { ok: true; files: string[]; truncated: boolean; repo: boolean; prefix: string; ignored: string[]; ignoredMore: number }
  | { ok: false; error: string }

export interface ProbeEntry {
  path: string
  /** Null when the path no longer exists. */
  kind: EntryKind | null
  ignored: boolean
}

export type ExplorerProbeResult = { ok: true; entries: ProbeEntry[] } | { ok: false; error: string }

export type ExplorerCreateResult = { ok: true } | { ok: false; error: string }

export type ExplorerMoveResult = { ok: true } | { ok: false; error: string }

export interface ExplorerApi {
  /** Every file of the project, plus the git-ignored ones when `showIgnored` is on. Paths are repo relative. */
  list(folder: string, showIgnored: boolean): Promise<ExplorerListResult>
  /** What each project-relative path is on disk now, for patching the tree after a watcher batch. */
  probe(folder: string, paths: string[]): Promise<ExplorerProbeResult>
  create(folder: string, path: string, kind: EntryKind): Promise<ExplorerCreateResult>
  /** Renames or moves one entry. Refuses to overwrite. Paths are project relative. */
  move(folder: string, from: string, to: string): Promise<ExplorerMoveResult>
}

export const PROBE_MAX_PATHS = 500
export const LIST_MAX_BYTES = 5 * 1024 * 1024
export const IGNORED_MAX = 2000
