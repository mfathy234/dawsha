import { ipcMain } from 'electron'
import { LOCAL_HISTORY_IPC, type HistoryList, type HistoryRead, type HistorySnapshotResult, type HistoryVersion } from '../shared/localHistoryIpc'
import type { HistorySource } from '../shared/localHistoryCaps'
import { git, repoRoot } from './gitCommit'
import { resolveProjectFile } from './gitWorkspace'
import { historyStore } from './localHistory/service'
import type { AreaIpcContext } from './areaContext'

const GIT_PREFIX = 'git:'
const GIT_LIMIT = 20
const HASH = /^[0-9a-f]{7,40}$/

interface Target { folder: string; rel: string }

async function target(context: AreaIpcContext, request: { folder?: unknown; path?: unknown }): Promise<Target | { error: string }> {
  const folder = await context.known(request?.folder)
  if (!folder) return { error: 'Unknown project folder.' }
  const resolved = await resolveProjectFile(folder, request.path)
  return resolved.ok ? { folder, rel: resolved.rel } : { error: resolved.error }
}

async function gitVersions(folder: string, rel: string): Promise<HistoryVersion[]> {
  const root = await repoRoot(folder)
  if (!root) return []
  const out = await git(folder, ['log', `-n${GIT_LIMIT}`, '--format=%h%x1f%ct%x1f%an%x1f%s', '--', rel])
  if (!out.ok) return []
  return out.stdout.split('\n').filter(Boolean).map((line) => {
    const [hash, at, by, subject] = line.split('\x1f')
    return { id: `${GIT_PREFIX}${hash}`, at: Number(at) * 1000, source: 'git' as const, by, label: `${hash} ${subject}`, size: 0 }
  })
}

export function registerLocalHistoryIpc(context: AreaIpcContext): void {
  ipcMain.handle(LOCAL_HISTORY_IPC.list, async (_event, request: { folder?: unknown; path?: unknown; git?: unknown }): Promise<HistoryList> => {
    const where = await target(context, request)
    if ('error' in where) return { ok: false, error: where.error }
    const saved = (await historyStore().list(where.folder, where.rel)).map((entry) => ({ id: entry.id, at: entry.at, source: entry.source, by: entry.by, label: entry.label, size: entry.size }))
    const commits = request.git === true ? await gitVersions(where.folder, where.rel) : []
    return { ok: true, versions: [...saved, ...commits].sort((a, b) => b.at - a.at) }
  })
  ipcMain.handle(LOCAL_HISTORY_IPC.read, async (_event, request: { folder?: unknown; path?: unknown; id?: unknown }): Promise<HistoryRead> => {
    const where = await target(context, request)
    if ('error' in where) return { ok: false, error: where.error }
    const id = request.id
    if (typeof id !== 'string') return { ok: false, error: 'Unknown version.' }
    if (id.startsWith(GIT_PREFIX)) {
      const hash = id.slice(GIT_PREFIX.length)
      if (!HASH.test(hash) || !(await repoRoot(where.folder))) return { ok: false, error: 'Unknown commit.' }
      const shown = await git(where.folder, ['show', `${hash}:./${where.rel}`])
      return shown.ok ? { ok: true, text: shown.stdout } : { ok: false, error: 'That commit has no copy of this file.' }
    }
    const text = await historyStore().read(where.folder, where.rel, id)
    return text === null ? { ok: false, error: 'That version is no longer kept.' } : { ok: true, text }
  })
  ipcMain.handle(LOCAL_HISTORY_IPC.snapshot, async (_event, request: { folder?: unknown; path?: unknown; text?: unknown; source?: unknown }): Promise<HistorySnapshotResult> => {
    const where = await target(context, request)
    if ('error' in where) return { ok: false, error: where.error }
    if (typeof request.text !== 'string' || (request.source !== 'buffer' && request.source !== 'disk')) return { ok: false, error: 'Invalid snapshot.' }
    const source: HistorySource = request.source
    await historyStore().record(where.folder, where.rel, request.text, { source, label: source === 'buffer' ? 'Unsaved buffer kept' : 'Disk version kept' })
    return { ok: true }
  })
}
