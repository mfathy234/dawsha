import type { Collection, Environment, Folder, HttpRequest, MockServer, OpenTabs, Workspace } from '../../shared/http/types'
import { confirmDialog, promptDialog } from '../components/dialogs'
import { toast } from '../components/toast'
import { folderOfPane, paneById, store } from '../state'
import { http } from './httpClient'
import { httpUi, rememberProject, savedProject } from './httpState'
import { newId } from './requestModel'
import { dropMissing, emptyTabs, openTab, refreshBaselines, savedTabId, type RequestTab } from './tabsModel'
import { fromOpenTabs, rememberSavedTabs } from './tabsPersist'
import { applyMove, dropPlacement, type DropWhere, type ProjectTree } from './treeModel'
import { blankRequest } from './requestModel'

export function defaultProjectDir(): string | null {
  const saved = savedProject()
  if (saved !== undefined) return saved
  const state = store.state
  const pane = paneById(state, state.focusedId)
  return pane ? folderOfPane(state, pane) : null
}

export const projectChoices = (): { name: string; folder: string | null }[] => [{ name: 'Personal', folder: null }, ...store.state.settings.projects.map((project) => ({ name: project.name, folder: project.folder }))]

export const projectName = (folder: string | null): string => projectChoices().find((choice) => choice.folder === folder)?.name ?? 'Personal'

export async function loadWorkspace(projectDir: string | null, options: { blankTab?: boolean } = {}): Promise<void> {
  httpUi.set({ loading: true, loadError: null, projectDir }, 'page', 'side', 'tabs')
  try {
    const [workspace, history, settings, mocks, stored] = await Promise.all([http().load(projectDir), http().history(projectDir, { limit: 200 }), http().settings(), http().mocks(projectDir).catch((): MockServer[] => []), http().loadTabs(projectDir).catch((): OpenTabs => ({ tabs: [], activeId: null }))])
    rememberSavedTabs(stored)
    const restored = httpUi.state.tabs.tabs.length > 0 ? httpUi.state.tabs : fromOpenTabs(stored)
    const tabs = refreshBaselines(dropMissing(restored, (tab) => workspace.collections.some((entry) => entry.id === tab.collectionId && tab.draft.id in entry.requests)), (tab) => workspace.collections.find((entry) => entry.id === tab.collectionId)?.requests[tab.draft.id] ?? null)
    httpUi.set({ workspace, history, settings, mocks, tabs, loading: false }, 'page', 'side', 'tabs', 'request', 'response', 'chrome')
    syncEverything(workspace)
    if (tabs.tabs.length === 0 && options.blankTab !== false) openBlankTab()
  } catch (error) {
    httpUi.set({ loading: false, loadError: error instanceof Error ? error.message : 'The workspace could not be loaded.' }, 'page', 'side')
  }
}

export async function reloadWorkspace(): Promise<void> {
  const projectDir = httpUi.state.projectDir
  try {
    const workspace = await http().load(projectDir)
    httpUi.set({ workspace }, 'side', 'page', 'chrome', 'tabs')
    syncEverything(workspace)
  } catch {
    toast('Could not refresh the collections.', 'error')
  }
}

export function switchProject(projectDir: string | null): void {
  if (projectDir === httpUi.state.projectDir && httpUi.state.workspace) {
    httpUi.set({ allProjects: false, everything: null }, 'side')
    return
  }
  rememberProject(projectDir)
  httpUi.set({ tabs: { tabs: [], activeId: null }, responses: {}, baselines: {}, allProjects: false, everything: null })
  void loadWorkspace(projectDir)
}

function syncEverything(workspace: Workspace): void {
  const { everything, projectDir } = httpUi.state
  if (everything) httpUi.set({ everything: everything.map((entry) => (entry.folder === projectDir ? { ...entry, collections: workspace.collections } : entry)) }, 'side')
}

export async function showAllProjects(): Promise<void> {
  httpUi.set({ allProjects: true, everything: null }, 'side')
  const trees = await Promise.all(projectChoices().map(async (choice): Promise<ProjectTree> => {
    const { projectDir, workspace } = httpUi.state
    if (choice.folder === projectDir && workspace) return { ...choice, collections: workspace.collections }
    try {
      return { ...choice, collections: (await http().load(choice.folder)).collections }
    } catch {
      return { ...choice, collections: null }
    }
  }))
  if (httpUi.state.allProjects) httpUi.set({ everything: trees }, 'side')
}

export async function openFromProject(projectDir: string | null, collectionId: string, requestId: string): Promise<void> {
  if (projectDir !== httpUi.state.projectDir) {
    rememberProject(projectDir)
    httpUi.set({ tabs: emptyTabs, responses: {}, baselines: {} })
    await loadWorkspace(projectDir, { blankTab: false })
  }
  openSaved(collectionId, requestId)
  if (httpUi.state.tabs.tabs.length === 0) openBlankTab()
}

export function focusUrl(): void {
  requestAnimationFrame(() => {
    if (httpUi.state.page !== 'workspace') return
    const input = document.getElementById('hx-url') as HTMLInputElement | null
    if (input && input.offsetParent !== null) input.focus()
  })
}

export function openBlankTab(): void {
  const draft = blankRequest()
  httpUi.set((state) => ({ tabs: openTab(state.tabs, { id: draft.id, draft, baseline: draft, collectionId: null, parentId: null }), reqTab: 'params' }), 'tabs', 'request', 'response', 'chrome')
}

export function openDraft(draft: HttpRequest, options: { collectionId?: string | null; parentId?: string | null; saved?: boolean } = {}): void {
  const collectionId = options.collectionId ?? null
  const tab: RequestTab = { id: collectionId ? savedTabId(collectionId, draft.id) : draft.id, draft, baseline: options.saved ? draft : null, collectionId, parentId: options.parentId ?? null }
  httpUi.set((state) => ({ page: 'workspace', tabs: openTab(state.tabs, tab) }), 'tabs', 'request', 'response', 'chrome', 'page')
}

export function openSaved(collectionId: string, requestId: string): void {
  const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === collectionId)
  const request = collection?.requests[requestId]
  if (!collection || !request) return
  const parent = Object.values(collection.folders).find((folder) => folder.order.includes(requestId))?.id ?? null
  openDraft(request, { collectionId, parentId: parent, saved: true })
}

export function allRequests(): { id: string; collectionId: string; name: string }[] {
  return (httpUi.state.workspace?.collections ?? []).flatMap((collection) => Object.values(collection.requests).map((request) => ({ id: request.id, collectionId: collection.id, name: request.name })))
}

export async function newCollection(): Promise<void> {
  const name = await promptDialog({ title: 'New collection', label: 'Collection name', confirmLabel: 'Create collection', validate: (value) => (value.trim() === '' ? 'Give the collection a name.' : null) })
  if (!name) return
  const collection = await http().saveCollection(httpUi.state.projectDir, { id: newId('col'), name, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [], order: [] })
  await reloadWorkspace()
  toast(`Created ${collection.name}.`, 'info')
}

export async function newFolder(collectionId: string, parentId: string | null): Promise<void> {
  const name = await promptDialog({ title: 'New folder', label: 'Folder name', confirmLabel: 'Create folder', validate: (value) => (value.trim() === '' ? 'Give the folder a name.' : null) })
  if (!name) return
  const folder: Folder = { id: newId('fld'), name, auth: { type: 'inherit' }, scripts: { preRequest: '', postResponse: '' }, order: [] }
  await http().saveFolder(httpUi.state.projectDir, collectionId, parentId, folder)
  await reloadWorkspace()
}

export async function renameItem(kind: 'collection' | 'folder' | 'request', collectionId: string, id: string, current: string): Promise<void> {
  const name = await promptDialog({ title: `Rename ${kind}`, label: 'Name', initial: current, confirmLabel: 'Rename', validate: (value) => (value.trim() === '' ? 'Give it a name.' : null) })
  if (!name || name === current) return
  const dir = httpUi.state.projectDir
  const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === collectionId)
  if (!collection) return
  if (kind === 'collection') await http().saveCollection(dir, { ...collection, name })
  else if (kind === 'folder') {
    const parent = Object.values(collection.folders).find((folder) => folder.order.includes(id))?.id ?? null
    await http().saveFolder(dir, collectionId, parent, { ...collection.folders[id], name })
  } else {
    const parent = Object.values(collection.folders).find((folder) => folder.order.includes(id))?.id ?? null
    await http().saveRequest(dir, collectionId, parent, { ...collection.requests[id], name })
  }
  await reloadWorkspace()
}

export async function duplicateRequest(collectionId: string, requestId: string): Promise<void> {
  const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === collectionId)
  const request = collection?.requests[requestId]
  if (!collection || !request) return
  const parent = Object.values(collection.folders).find((folder) => folder.order.includes(requestId))?.id ?? null
  await http().saveRequest(httpUi.state.projectDir, collectionId, parent, { ...request, id: newId('req'), name: `${request.name} copy` })
  await reloadWorkspace()
}

export async function deleteItem(kind: 'collection' | 'folder' | 'request', collectionId: string, id: string, name: string): Promise<void> {
  const what = kind === 'collection' ? 'the collection' : kind === 'folder' ? 'the folder' : 'the request'
  const extra = kind === 'request' ? '' : ' and everything inside it'
  const ok = await confirmDialog({ title: `Delete ${kind}?`, body: `This deletes ${what} "${name}"${extra}. It cannot be undone.`, confirmLabel: `Delete ${name}` })
  if (!ok) return
  const dir = httpUi.state.projectDir
  if (kind === 'collection') await http().deleteCollection(dir, collectionId)
  else if (kind === 'folder') await http().deleteFolder(dir, collectionId, id)
  else await http().deleteRequest(dir, collectionId, id)
  await reloadWorkspace()
  const workspace = httpUi.state.workspace
  if (workspace) httpUi.set((state) => ({ tabs: dropMissing(state.tabs, (tab) => workspace.collections.some((entry) => entry.id === tab.collectionId && tab.draft.id in entry.requests)) }), 'tabs', 'request', 'response')
}

export async function moveItem(collectionId: string, itemId: string, targetId: string, where: DropWhere): Promise<void> {
  const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === collectionId)
  if (!collection) return
  const placement = dropPlacement(collection, itemId, targetId, where)
  if (!placement) return
  const moved: Collection = applyMove(collection, itemId, placement)
  httpUi.set((state) => ({ workspace: state.workspace && { ...state.workspace, collections: state.workspace.collections.map((entry) => (entry.id === collectionId ? moved : entry)) } }), 'side')
  try {
    await http().move(httpUi.state.projectDir, collectionId, itemId, placement.parentId, placement.index)
  } catch {
    toast('Could not move that item.', 'error')
    await reloadWorkspace()
  }
}

export async function setActiveEnvironment(environmentId: string | null): Promise<void> {
  await http().setActiveEnvironment(httpUi.state.projectDir, environmentId)
  httpUi.set((state) => ({ workspace: state.workspace && { ...state.workspace, activeEnvironmentId: environmentId } }), 'chrome', 'tabs', 'page', 'side', 'request')
}

export async function newEnvironment(): Promise<void> {
  const name = await promptDialog({ title: 'New environment', label: 'Environment name', confirmLabel: 'Create environment', validate: (value) => (value.trim() === '' ? 'Give the environment a name.' : null) })
  if (!name) return
  const environment: Environment = { id: newId('env'), name, variables: [] }
  await http().saveEnvironment(httpUi.state.projectDir, environment)
  await reloadWorkspace()
  httpUi.set({ envEdit: environment.id }, 'page')
}

export async function deleteEnvironment(environment: Environment): Promise<void> {
  const ok = await confirmDialog({ title: 'Delete environment?', body: `This deletes the environment "${environment.name}" and its variables.`, confirmLabel: `Delete ${environment.name}` })
  if (!ok) return
  await http().deleteEnvironment(httpUi.state.projectDir, environment.id)
  httpUi.set({ envEdit: 'globals' }, 'page')
  await reloadWorkspace()
}
