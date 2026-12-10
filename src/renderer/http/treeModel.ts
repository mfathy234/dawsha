import type { Collection, HttpMethod, HttpRequest } from '../../shared/http/types'

export type TreeKind = 'collection' | 'folder' | 'request'

export interface TreeRow {
  kind: TreeKind
  id: string
  collectionId: string
  parentId: string | null
  depth: number
  name: string
  open: boolean
  method?: HttpMethod
  requestKind?: HttpRequest['kind']
  examples?: number
}

export type DropWhere = 'before' | 'after' | 'into'

export interface Placement {
  parentId: string | null
  index: number
}

export const orderOf = (collection: Collection, parentId: string | null): readonly string[] => (parentId === null ? collection.order : (collection.folders[parentId]?.order ?? []))

export function parentOf(collection: Collection, itemId: string): string | null | undefined {
  if (collection.order.includes(itemId)) return null
  for (const [id, folder] of Object.entries(collection.folders)) if (folder.order.includes(itemId)) return id
  return undefined
}

function matches(collection: Collection, id: string, query: string): boolean {
  const folder = collection.folders[id]
  if (folder) return folder.name.toLowerCase().includes(query) || folder.order.some((child) => matches(collection, child, query))
  const request = collection.requests[id]
  return request ? request.name.toLowerCase().includes(query) || request.url.toLowerCase().includes(query) : false
}

function walk(collection: Collection, ids: readonly string[], parentId: string | null, depth: number, closed: ReadonlySet<string>, query: string, out: TreeRow[]): void {
  for (const id of ids) {
    if (query !== '' && !matches(collection, id, query)) continue
    const folder = collection.folders[id]
    if (folder) {
      const open = query !== '' || !closed.has(id)
      out.push({ kind: 'folder', id, collectionId: collection.id, parentId, depth, name: folder.name, open })
      if (open) walk(collection, folder.order, id, depth + 1, closed, query, out)
      continue
    }
    const request = collection.requests[id]
    if (request) out.push({ kind: 'request', id, collectionId: collection.id, parentId, depth, name: request.name, open: false, method: request.method, requestKind: request.kind, examples: request.examples.length })
  }
}

export function flattenCollections(collections: readonly Collection[], closed: ReadonlySet<string>, filter = ''): TreeRow[] {
  const query = filter.trim().toLowerCase()
  const out: TreeRow[] = []
  for (const collection of collections) {
    const open = query !== '' || !closed.has(collection.id)
    const before = out.length
    out.push({ kind: 'collection', id: collection.id, collectionId: collection.id, parentId: null, depth: 0, name: collection.name, open })
    if (open) walk(collection, collection.order, null, 1, closed, query, out)
    if (query !== '' && out.length === before + 1 && !collection.name.toLowerCase().includes(query)) out.pop()
  }
  return out
}

export interface ProjectTree {
  name: string
  folder: string | null
  /** Null when the project could not be loaded. */
  collections: readonly Collection[] | null
}

export type ProjectRow = { kind: 'project'; id: string; name: string; folder: string | null; open: boolean; note: string | null }
export type AllRow = ProjectRow | (TreeRow & { folder: string | null })

export const projectKey = (folder: string | null): string => `project:${folder ?? ''}`

export function flattenProjects(projects: readonly ProjectTree[], closed: ReadonlySet<string>, filter = ''): AllRow[] {
  const searching = filter.trim() !== ''
  return projects.flatMap((project): AllRow[] => {
    const id = projectKey(project.folder)
    const open = searching || !closed.has(id)
    const rows = project.collections ? flattenCollections(project.collections, closed, filter) : []
    if (searching && rows.length === 0) return []
    const note = project.collections === null ? 'Could not be loaded.' : project.collections.length === 0 ? 'No collections yet.' : null
    const head: ProjectRow = { kind: 'project', id, name: project.name, folder: project.folder, open, note }
    return [head, ...(open ? rows.map((row) => ({ ...row, depth: row.depth + 1, folder: project.folder })) : [])]
  })
}

export function requestPath(collection: Collection, requestId: string): string[] {
  const names: string[] = []
  let current: string | null | undefined = parentOf(collection, requestId)
  while (current) {
    names.unshift(collection.folders[current]?.name ?? '')
    current = parentOf(collection, current)
  }
  return [collection.name, ...names]
}

function inside(collection: Collection, ancestorId: string, id: string): boolean {
  if (ancestorId === id) return true
  const folder = collection.folders[ancestorId]
  return folder ? folder.order.some((child) => inside(collection, child, id)) : false
}

export function dropPlacement(collection: Collection, itemId: string, targetId: string, where: DropWhere): Placement | null {
  if (itemId === targetId) return null
  if (collection.folders[itemId] && inside(collection, itemId, targetId)) return null
  if (where === 'into') {
    if (!collection.folders[targetId] && targetId !== collection.id) return null
    const parentId = targetId === collection.id ? null : targetId
    return { parentId, index: orderOf(collection, parentId).filter((id) => id !== itemId).length }
  }
  const parentId = parentOf(collection, targetId)
  if (parentId === undefined) return null
  const siblings = orderOf(collection, parentId).filter((id) => id !== itemId)
  return { parentId, index: siblings.indexOf(targetId) + (where === 'after' ? 1 : 0) }
}

export function applyMove(collection: Collection, itemId: string, placement: Placement): Collection {
  const strip = (order: readonly string[]): string[] => order.filter((id) => id !== itemId)
  const insert = (order: readonly string[]): string[] => {
    const rest = strip(order)
    const at = Math.min(rest.length, Math.max(0, placement.index))
    return [...rest.slice(0, at), itemId, ...rest.slice(at)]
  }
  const folders = Object.fromEntries(Object.entries(collection.folders).map(([id, folder]) => [id, { ...folder, order: id === placement.parentId ? insert(folder.order) : strip(folder.order) }]))
  return { ...collection, order: placement.parentId === null ? insert(collection.order) : strip(collection.order), folders }
}

export const countRequests = (collection: Collection): number => Object.keys(collection.requests).length

export function requestsUnder(collection: Collection, folderId: string | null): string[] {
  const walkIds = (ids: readonly string[]): string[] => ids.flatMap((id) => (collection.folders[id] ? walkIds(collection.folders[id].order) : collection.requests[id] ? [id] : []))
  return walkIds(folderId === null ? collection.order : (collection.folders[folderId]?.order ?? []))
}

export function reorder<T>(items: readonly T[], from: number, to: number): T[] {
  if (from === to || from < 0 || from >= items.length) return [...items]
  const rest = items.filter((_, at) => at !== from)
  const at = Math.min(rest.length, Math.max(0, to))
  return [...rest.slice(0, at), items[from], ...rest.slice(at)]
}
