import { api } from './api'
import { folderOfPane, mapPane, paneById, store } from './state'

/** Keep the saved path visible rather than launching a restored conversation somewhere else. */
export async function guardPaneFolder(paneId: string): Promise<boolean> {
  if (!store.state.settings.agentStatus.keepMissingFolders) {
    clearMissingFolder(paneId)
    return true
  }
  const pane = paneById(store.state, paneId)
  const folder = pane && folderOfPane(store.state, pane)
  if (!pane || !folder) return false
  const check = await api.checkFolder(folder).catch(() => ({ ok: false }))
  if (check.ok) {
    clearMissingFolder(paneId)
    return true
  }
  store.set(state => mapPane(state, paneId, current => ({ ...current, missingFolder: folder,
    tabs: current.tabs.map(tab => tab.status === 'starting' ? { ...tab, status: 'exited' } : tab) })))
  return false
}

function clearMissingFolder(paneId: string): void {
  if (!paneById(store.state, paneId)?.missingFolder) return
  store.set(state => mapPane(state, paneId, pane => ({ ...pane, missingFolder: undefined })))
}

export async function choosePaneFolder(paneId: string): Promise<string[]> {
  const pane = paneById(store.state, paneId)
  if (!pane?.missingFolder) return []
  const folder = await api.pickFolder()
  if (!folder) return []
  const check = await api.checkFolder(folder)
  if (!check.ok) throw new Error(check.error)
  const oldFolder = pane.missingFolder
  const projectFolder = pane.folder === undefined
  const affected = store.state.panes.filter(current => current.missingFolder === oldFolder
    && (projectFolder ? current.projectId === pane.projectId && current.folder === undefined : current.id === paneId))
  const ids = affected.map(current => current.id)
  const projects = store.state.settings.projects.map(project => projectFolder && project.id === pane.projectId ? { ...project, folder } : project)
  const settings = await api.updateSettings({ projects })
  store.set(state => ({
    ...state, settings: { ...state.settings, projects: settings.projects },
    panes: state.panes.map(current => !ids.includes(current.id) ? current : {
      ...current, missingFolder: undefined, folder: projectFolder ? undefined : folder,
      worktree: current.worktree ? { ...current.worktree, path: folder } : undefined,
      tabs: current.tabs.map(tab => ({ ...tab, baseline: undefined }))
    })
  }))
  return ids
}
