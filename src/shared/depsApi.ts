import type { DepsProject, OutdatedPackage, UpdateTarget } from './depsOutdated'

export const DEPS_IPC = {
  scan: 'tools:deps-scan',
  check: 'tools:deps-check',
  cached: 'tools:deps-cached',
  cancel: 'tools:deps-cancel',
  update: 'tools:deps-update',
  output: 'tools:deps-output'
} as const

export type DepsScan = { ok: true; projects: DepsProject[] } | { ok: false; error: string }
export type DepsCheck = { ok: true; packages: OutdatedPackage[]; checkedAt: number; note?: string } | { ok: false; error: string; cancelled?: boolean }
export type DepsUpdateStart = { ok: true; updateId: string; commands: string[] } | { ok: false; error: string }

export interface DepsOutput {
  updateId: string
  /** A piece of the command's output. */
  text?: string
  /** Set once, when the last command has finished. */
  done?: { ok: boolean; code: number | null; error?: string }
}

export interface DepsUpdateRequest {
  folder: string
  projectId: string
  packages: UpdateTarget[]
}

/** Dependency updates of the Files bottom panel. Nothing runs until the person opens the tab, presses Check or confirms an update. */
export interface DepsApi {
  scan(folder: string): Promise<DepsScan>
  /** The last result kept in memory for this project, or null. Runs nothing. */
  cached(request: { folder: string; projectId: string }): Promise<DepsCheck | null>
  /** Runs the package manager's own outdated command. Only called when the person presses Check. */
  check(request: { folder: string; projectId: string }): Promise<DepsCheck>
  /** Stops the running check or update of this project, with every process it started. */
  cancel(request: { folder: string; projectId: string }): Promise<void>
  update(request: DepsUpdateRequest): Promise<DepsUpdateStart>
  onOutput(listener: (event: DepsOutput) => void): () => void
}
