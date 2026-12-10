import { EventEmitter } from 'node:events'
import type { Collection, Environment, EnvVariable, Folder, HttpRequest, HttpSettings, OpenTabs, SaveFilePurpose, SavedTab, VariableInfo, Workspace } from '../../shared/http/types'
import { describeVariables } from './describeVariables'
import { HttpStorage } from './storage'

export interface HttpServiceDeps {
  storage: HttpStorage
  settings(): HttpSettings
  saveSettings(settings: HttpSettings): Promise<void>
  settingsChanged?(settings: HttpSettings): Promise<void>
  pickFile?(purpose: 'import' | 'export' | 'body' | 'data'): Promise<string | null>
  trustCollection?(collection: Collection): Promise<boolean>
  chooseSavePath?(purpose: SaveFilePurpose, suggestedName: string): Promise<string | null>
}

export class WorkspaceService {
  protected readonly events = new EventEmitter()
  protected readonly storage: HttpStorage
  constructor(protected readonly deps: HttpServiceDeps) { this.storage = deps.storage }
  protected subscribe<T extends unknown[]>(event: string, listener: (...args: T) => void): () => void { this.events.on(event, listener); return () => { this.events.off(event, listener) } }
  onWorkspaceChanged(listener: (projectDir: string | null) => void): () => void { return this.subscribe('workspace', listener) }

  async load(projectDir: string | null): Promise<Workspace> {
    const workspace = await this.storage.load(projectDir)
    this.storage.watch(projectDir, project => this.events.emit('workspace', project))
    const publicWorkspace = structuredClone(workspace)
    for (const variable of [...publicWorkspace.globals, ...publicWorkspace.environments.flatMap(e => e.variables)]) if (variable.type === 'secret') variable.currentValue = ''
    return publicWorkspace
  }
  protected async mutate<T>(project: string | null, action: (workspace: Workspace) => Promise<T> | T): Promise<T> {
    const result = await this.storage.transaction(project, action)
    this.events.emit('workspace', project); return result
  }
  async getCollection(project: string | null, id: string): Promise<Collection> {
    return this.findCollection(await this.storage.load(project), id)
  }
  protected findCollection(workspace: Workspace, id: string): Collection {
    const collection = workspace.collections.find(c => c.id === id)
    if (!collection) throw new Error('HTTP collection not found')
    return collection
  }
  async saveCollection(project: string | null, input: Omit<Collection, 'dir' | 'requests' | 'folders'> & { folders?: Collection['folders'] }): Promise<Collection> {
    await this.mutate(project, workspace => {
      const index = workspace.collections.findIndex(c => c.id === input.id)
      const previous = workspace.collections[index]
      const next: Collection = { ...previous, ...input, dir: '', folders: input.folders ?? previous?.folders ?? {}, requests: previous?.requests ?? {} }
      if (index < 0) workspace.collections.push(next); else workspace.collections[index] = next
    })
    return (await this.load(project)).collections.find(c => c.id === input.id)!
  }
  async deleteCollection(project: string | null, id: string): Promise<void> {
    await this.mutate(project, workspace => { this.findCollection(workspace, id); workspace.collections = workspace.collections.filter(c => c.id !== id) })
  }
  private parent(collection: Collection, id: string | null): string[] {
    if (id === null) return collection.order
    const folder = collection.folders[id]; if (!folder) throw new Error('HTTP parent folder not found')
    return folder.order
  }
  private detach(collection: Collection, id: string): void {
    collection.order = collection.order.filter(item => item !== id)
    for (const folder of Object.values(collection.folders)) folder.order = folder.order.filter(item => item !== id)
  }
  async saveFolder(project: string | null, collectionId: string, parentId: string | null, folder: Folder): Promise<void> {
    await this.mutate(project, workspace => {
      const collection = this.findCollection(workspace, collectionId)
      if (collection.requests[folder.id]) throw new Error('HTTP item id is already a request')
      if (parentId === folder.id || (parentId && this.descendants(collection, folder.id).has(parentId))) throw new Error('Cannot nest a folder inside itself')
      this.parent(collection, parentId)
      collection.folders[folder.id] = structuredClone(folder)
      this.detach(collection, folder.id); this.parent(collection, parentId).push(folder.id)
    })
  }
  private descendants(collection: Collection, id: string, seen = new Set<string>()): Set<string> {
    if (seen.has(id)) throw new Error('HTTP folder cycle')
    seen.add(id)
    for (const child of collection.folders[id]?.order ?? []) this.descendants(collection, child, seen)
    return seen
  }
  async deleteFolder(project: string | null, collectionId: string, folderId: string): Promise<void> {
    await this.mutate(project, workspace => {
      const collection = this.findCollection(workspace, collectionId)
      if (!collection.folders[folderId]) throw new Error('HTTP folder not found')
      for (const id of this.descendants(collection, folderId)) { delete collection.folders[id]; delete collection.requests[id]; this.detach(collection, id) }
    })
  }
  async saveRequest(project: string | null, collectionId: string, parentId: string | null, request: HttpRequest): Promise<void> {
    await this.mutate(project, workspace => {
      const collection = this.findCollection(workspace, collectionId)
      if (collection.folders[request.id]) throw new Error('HTTP item id is already a folder')
      this.parent(collection, parentId); this.detach(collection, request.id)
      collection.requests[request.id] = structuredClone(request); this.parent(collection, parentId).push(request.id)
    })
  }
  async deleteRequest(project: string | null, collectionId: string, requestId: string): Promise<void> {
    await this.mutate(project, workspace => { const c = this.findCollection(workspace, collectionId); if (!c.requests[requestId]) throw new Error('HTTP request not found'); delete c.requests[requestId]; this.detach(c, requestId) })
  }
  async move(project: string | null, collectionId: string, id: string, parentId: string | null, index: number): Promise<void> {
    await this.mutate(project, workspace => {
      const c = this.findCollection(workspace, collectionId)
      if (!c.folders[id] && !c.requests[id]) throw new Error('HTTP item not found')
      if (parentId && this.descendants(c, id).has(parentId)) throw new Error('Cannot move a folder inside itself')
      this.parent(c, parentId); this.detach(c, id)
      const order = this.parent(c, parentId); order.splice(Math.max(0, Math.min(order.length, index)), 0, id)
    })
  }
  private preserveSecrets(incoming: EnvVariable[], previous: EnvVariable[]): EnvVariable[] {
    return incoming.map(v => ({ ...v, currentValue: v.type === 'secret' && !v.currentValue ? previous.find(old => old.key === v.key)?.currentValue ?? '' : v.currentValue }))
  }
  async saveEnvironment(project: string | null, environment: Environment): Promise<void> {
    await this.mutate(project, workspace => {
      const index = workspace.environments.findIndex(e => e.id === environment.id)
      const next = { ...environment, variables: this.preserveSecrets(environment.variables, workspace.environments[index]?.variables ?? []) }
      if (index < 0) workspace.environments.push(next); else workspace.environments[index] = next
    })
  }
  async deleteEnvironment(project: string | null, id: string): Promise<void> {
    await this.mutate(project, workspace => { workspace.environments = workspace.environments.filter(e => e.id !== id); if (workspace.activeEnvironmentId === id) workspace.activeEnvironmentId = null })
  }
  async saveGlobals(project: string | null, globals: EnvVariable[]): Promise<void> {
    await this.mutate(project, workspace => { workspace.globals = this.preserveSecrets(globals, workspace.globals) })
  }
  async setActiveEnvironment(project: string | null, id: string | null): Promise<void> {
    await this.mutate(project, workspace => { if (id && !workspace.environments.some(e => e.id === id)) throw new Error('HTTP environment not found'); workspace.activeEnvironmentId = id })
  }
  async revealSecret(project: string | null, id: string, key: string): Promise<string> {
    const workspace = await this.storage.load(project)
    const variables = id === 'globals' ? workspace.globals : workspace.environments.find(e => e.id === id)?.variables ?? []
    return variables.find(v => v.key === key)?.currentValue ?? ''
  }
  async describeVariables(project: string | null, collectionId: string | null, environmentId: string | null, names: string[]): Promise<VariableInfo[]> {
    return describeVariables(await this.storage.load(project), collectionId, environmentId, names)
  }
  async loadTabs(project: string | null): Promise<OpenTabs> {
    const machine = await this.storage.machine(project)
    return { tabs: structuredClone(machine.tabs as SavedTab[]), activeId: machine.activeTab }
  }
  async saveTabs(project: string | null, tabs: OpenTabs): Promise<void> {
    const machine = await this.storage.machine(project)
    machine.tabs = structuredClone(tabs.tabs); machine.activeTab = tabs.activeId
    await this.storage.saveMachine(project)
  }
  async settings(): Promise<HttpSettings> { return structuredClone(this.deps.settings()) }
  async saveSettings(settings: HttpSettings): Promise<void> { await this.deps.saveSettings(settings); await this.deps.settingsChanged?.(settings) }
  async pickFile(purpose: 'import' | 'export' | 'body' | 'data'): Promise<string | null> { return this.deps.pickFile?.(purpose) ?? null }
}
