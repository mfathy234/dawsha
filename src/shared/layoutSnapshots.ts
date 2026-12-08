import type { Workspace } from './types'

export const LAYOUT_SNAPSHOT_INTERVAL = 15 * 60_000
export const LAYOUT_SNAPSHOT_LIMIT = 48

export interface LayoutSnapshot {
  at: number
  workspace: Workspace
}

const MAX_NAMES = 4

/** "4 panes: Platforms, Billing API, ..." for the restore list. */
export function describeSnapshot(snapshot: LayoutSnapshot): string {
  const panes = snapshot.workspace.panes
  const names = panes.map(pane => {
    const tab = pane.tabs[pane.activeIndex] ?? pane.tabs[0]
    return tab?.name?.trim() || tab?.label || 'Session'
  })
  const shown = names.slice(0, MAX_NAMES).join(', ')
  return `${panes.length} pane${panes.length === 1 ? '' : 's'}: ${shown}${names.length > MAX_NAMES ? ', …' : ''}`
}
