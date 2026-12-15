import { createHash } from 'node:crypto'
import { watch, type FSWatcher } from 'node:fs'
import { mkdir, readFile, readdir, rm, stat, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import type { Collection, CookieRow, Environment, EnvVariable, HistoryEntry, HttpRequest, MockServer, RunRecord, StoredResponse, Workspace } from '../../shared/http/types'
import { assertSafePath, atomicJson, readJson, slug, within } from './files'
import { protectWorkspace, sharedVariables } from './secrets'

export const MAX_STORED_RESPONSE_BYTES = 200 * 1024 * 1024
/** Bodies longer than this are kept in a file of their own: the stored response is masked already, and encrypting a big body blocks the main process. */
export const INLINE_BODY_LIMIT = 256 * 1024

export interface Cipher { encryptString(value: string): Buffer; decryptString(value: Buffer): string }
export interface MachineState {
  values: Record<string, Record<string, string>>
  activeEnvironmentId: string | null
  cookies: CookieRow[]
  history: HistoryEntry[]
  tabs: unknown[]
  activeTab: string | null
  responses: Record<string, StoredResponse>
  trusted: string[]
  untrusted: string[]
  mocks: MockServer[]
  runs: RunRecord[]
}
const emptyMachine = (): MachineState => ({ values: {}, activeEnvironmentId: null, cookies: [], history: [], tabs: [], activeTab: null, responses: {}, trusted: [], untrusted: [], mocks: [], runs: [] })

export class HttpStorage {
  private machines = new Map<string, MachineState>()
  private managed = new Map<string, Set<string>>()
  private watchers = new Map<string, FSWatcher>()
  private pending = new Map<string, Promise<unknown>>()
  constructor(private readonly appData: string, private readonly cipher: Cipher) {}

  key(projectDir: string | null): string { return createHash('sha256').update(projectDir ?? 'personal').digest('hex').slice(0, 24) }
  root(projectDir: string | null): string { return projectDir ? join(projectDir, '.dawsha', 'http') : join(this.appData, 'http', 'personal') }
  /** App-data folder that holds every machine and response file; the symlink check stops here. */
  private appRoot(): string { return join(this.appData, 'http') }
  private machineFile(projectDir: string | null): string { return join(this.appData, 'http', this.key(projectDir), 'current.json') }

  async machine(projectDir: string | null): Promise<MachineState> {
    const key = this.key(projectDir)
    if (!this.machines.has(key)) {
      const saved = await readJson<{ encrypted?: string }>(this.machineFile(projectDir), {}, this.appRoot())
      const state = saved.encrypted ? JSON.parse(this.cipher.decryptString(Buffer.from(saved.encrypted, 'base64'))) as MachineState : emptyMachine()
      this.machines.set(key, { ...emptyMachine(), ...state })
    }
    return this.machines.get(key)!
  }

  private responseDir(projectDir: string | null): string { return join(this.appData, 'http', this.key(projectDir), 'responses') }
  private responseFile(projectDir: string | null, id: string): string {
    if (!/^[\w-]{1,80}$/.test(id)) throw new Error('Invalid history id')
    return join(this.responseDir(projectDir), `${id}.json`)
  }

  private bodyFile(projectDir: string | null, id: string): string { return this.responseFile(projectDir, id).replace(/\.json$/, '.body') }

  async saveResponse(projectDir: string | null, id: string, response: StoredResponse): Promise<void> {
    const file = this.responseFile(projectDir, id)
    const big = typeof response.bodyText === 'string' && response.bodyText.length > INLINE_BODY_LIMIT
    if (big) {
      await mkdir(dirname(file), { recursive: true })
      await writeFile(this.bodyFile(projectDir, id), response.bodyText as string, { encoding: 'utf8', mode: 0o600 })
    } else await rm(this.bodyFile(projectDir, id), { force: true })
    const meta = big ? { ...response, bodyText: '' } : response
    await atomicJson(file, { encrypted: this.cipher.encryptString(JSON.stringify(meta)).toString('base64'), ...(big ? { bodyFile: true } : {}) }, this.appRoot())
  }

  async readResponse(projectDir: string | null, id: string): Promise<StoredResponse | null> {
    const saved = await readJson<{ encrypted?: string; bodyFile?: boolean }>(this.responseFile(projectDir, id), {}, this.appRoot())
    if (!saved.encrypted) return null
    const response = JSON.parse(this.cipher.decryptString(Buffer.from(saved.encrypted, 'base64'))) as StoredResponse
    if (!saved.bodyFile) return response
    return { ...response, bodyText: await readFile(this.bodyFile(projectDir, id), 'utf8').catch(() => null) }
  }

  async pruneResponses(projectDir: string | null, keep: ReadonlySet<string>, ceilingBytes = MAX_STORED_RESPONSE_BYTES): Promise<void> {
    const dir = this.responseDir(projectDir)
    let names: string[] = []
    try { names = await readdir(dir) } catch { return }
    const kept: Array<{ file: string; size: number; at: number }> = []
    for (const name of names) {
      const file = join(dir, name)
      const known = (name.endsWith('.json') || name.endsWith('.body')) && keep.has(name.slice(0, -5))
      if (!known) { await rm(file, { force: true }); continue }
      try { const info = await stat(file); kept.push({ file, size: info.size, at: info.mtimeMs }) } catch { /* Removed by someone else. */ }
    }
    let total = kept.reduce((sum, entry) => sum + entry.size, 0)
    for (const entry of kept.sort((a, b) => a.at - b.at)) {
      if (total <= ceilingBytes) break
      await rm(entry.file, { force: true })
      if (entry.file.endsWith('.json')) await rm(entry.file.replace(/\.json$/, '.body'), { force: true })
      total -= entry.size
    }
  }

  async saveMachine(projectDir: string | null): Promise<void> {
    const state = await this.machine(projectDir)
    await atomicJson(this.machineFile(projectDir), { encrypted: this.cipher.encryptString(JSON.stringify(state)).toString('base64') }, this.appRoot())
  }

  async transaction<T>(projectDir: string | null, action: (workspace: Workspace) => Promise<T> | T): Promise<T> {
    const key = this.key(projectDir)
    const previous = this.pending.get(key) ?? Promise.resolve()
    const next = previous.catch(() => undefined).then(async () => {
      const workspace = await this.load(projectDir)
      const result = await action(workspace)
      await this.save(workspace)
      return result
    })
    this.pending.set(key, next)
    try { return await next } finally { if (this.pending.get(key) === next) this.pending.delete(key) }
  }

  async load(projectDir: string | null): Promise<Workspace> {
    const root = this.root(projectDir)
    const boundary = dirname(root)
    await assertSafePath(root, boundary); await mkdir(root, { recursive: true })
    const machine = await this.machine(projectDir)
    const managed = new Set<string>()
    const collections: Collection[] = []
    const environments: Environment[] = []
    for (const entry of await readdir(root, { withFileTypes: true })) {
      if (entry.isSymbolicLink()) throw new Error('HTTP workspace cannot contain symbolic links')
      if (entry.name === 'environments' || !entry.isDirectory()) continue
      const dir = join(root, entry.name)
      const file = join(dir, 'collection.json')
      const collection = await readJson<Collection | null>(file, null, boundary)
      if (!collection) continue
      collection.dir = dir; collection.requests = {}; collection.folders ??= {}
      managed.add(file)
      await this.readRequests(dir, collection, managed, boundary)
      collections.push(collection)
    }
    const envDir = join(root, 'environments')
    await assertSafePath(envDir, boundary); await mkdir(envDir, { recursive: true })
    for (const entry of await readdir(envDir, { withFileTypes: true })) {
      if (entry.isSymbolicLink()) throw new Error('HTTP workspace cannot contain symbolic links')
      if (!entry.isFile() || !entry.name.endsWith('.json')) continue
      const file = join(envDir, entry.name)
      const environment = await readJson<Environment | null>(file, null, boundary)
      if (environment) { environment.variables = this.restore(environment.variables, machine.values[environment.id]); environments.push(environment); managed.add(file) }
    }
    const globals = this.restore(await readJson<EnvVariable[]>(join(root, 'globals.json'), [], boundary), machine.values.globals)
    this.managed.set(this.key(projectDir), managed)
    return { projectDir, collections, environments, globals, activeEnvironmentId: machine.activeEnvironmentId }
  }

  private restore(variables: EnvVariable[], values: Record<string, string> = {}): EnvVariable[] {
    return variables.map(v => ({ ...v, sharedValue: v.type === 'secret' ? '' : v.sharedValue, currentValue: values[v.key] ?? (v.type === 'secret' ? '' : v.sharedValue) }))
  }

  private async readRequests(dir: string, collection: Collection, managed: Set<string>, boundary: string): Promise<void> {
    for (const entry of await readdir(dir, { withFileTypes: true })) {
      const file = join(dir, entry.name)
      if (entry.isSymbolicLink()) throw new Error('HTTP workspace cannot contain symbolic links')
      if (entry.isDirectory()) await this.readRequests(file, collection, managed, boundary)
      else if (entry.name !== 'collection.json' && entry.name.endsWith('.json')) {
        const request = await readJson<HttpRequest | null>(file, null, boundary)
        if (request?.id && request.method && request.kind) { collection.requests[request.id] = request; managed.add(file) }
      }
    }
  }

  async save(input: Workspace): Promise<void> {
    const workspace = protectWorkspace(input)
    const { projectDir } = workspace
    const root = this.root(projectDir)
    const machine = await this.machine(projectDir)
    machine.activeEnvironmentId = workspace.activeEnvironmentId
    machine.values = Object.fromEntries([{ id: 'globals', variables: workspace.globals }, ...workspace.environments]
      .map(e => [e.id, Object.fromEntries(e.variables.map(v => [v.key, v.currentValue]))]))
    // Save credentials first: a failed project write must not lose them.
    await this.saveMachine(projectDir)
    const next = new Set<string>()
    const write = async (file: string, data: unknown): Promise<void> => { if (!within(root, file)) throw new Error('Invalid HTTP storage path'); await atomicJson(file, data, dirname(root)); next.add(file) }
    for (const collection of workspace.collections) await this.writeCollection(root, collection, write)
    for (const env of workspace.environments) await write(join(root, 'environments', `${slug(env.name, env.id)}.json`), { ...env, variables: sharedVariables(env.variables) })
    await write(join(root, 'globals.json'), sharedVariables(workspace.globals))
    for (const file of this.managed.get(this.key(projectDir)) ?? []) {
      if (!next.has(file) && within(root, file)) { await assertSafePath(file, dirname(root)); await rm(file, { force: true }) }
    }
    this.managed.set(this.key(projectDir), next)
  }

  private async writeCollection(root: string, collection: Collection, write: (path: string, data: unknown) => Promise<void>): Promise<void> {
    const dir = join(root, slug(collection.name, collection.id))
    const { requests, dir: _dir, ...meta } = collection
    await write(join(dir, 'collection.json'), meta)
    const visited = new Set<string>()
    const walk = async (ids: string[], parent: string): Promise<void> => {
      for (const id of ids) {
        if (visited.has(id)) throw new Error('HTTP collection contains a cycle or duplicate item')
        visited.add(id)
        const folder = collection.folders[id]
        if (folder) {
          const folderDir = join(parent, slug(folder.name, folder.id))
          await assertSafePath(folderDir, dirname(root)); await mkdir(folderDir, { recursive: true })
          await walk(folder.order, folderDir)
        }
        else if (requests[id]) await write(join(parent, `${slug(requests[id].name, id)}.json`), requests[id])
      }
    }
    await walk(collection.order, dir)
    for (const request of Object.values(requests)) if (!visited.has(request.id)) await write(join(dir, `${slug(request.name, request.id)}.json`), request)
  }

  watch(projectDir: string | null, listener: (projectDir: string | null) => void): void {
    const key = this.key(projectDir)
    if (this.watchers.has(key)) return
    let timer: ReturnType<typeof setTimeout> | undefined
    const watcher = watch(this.root(projectDir), { recursive: true }, (_event, file) => {
      if (file?.toString().endsWith('.tmp')) return
      clearTimeout(timer); timer = setTimeout(() => listener(projectDir), 60)
    })
    watcher.on('error', () => { watcher.close(); this.watchers.delete(key) })
    watcher.once('close', () => clearTimeout(timer))
    this.watchers.set(key, watcher)
  }

  close(): void { for (const watcher of this.watchers.values()) watcher.close(); this.watchers.clear() }
}
