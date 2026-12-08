import type { Workspace } from './types'

export const LAYOUT_SNAPSHOT_INTERVAL = 15 * 60_000
export const LAYOUT_SNAPSHOT_LIMIT = 48

export interface LayoutSnapshot {
  at: number
  workspace: Workspace
}
