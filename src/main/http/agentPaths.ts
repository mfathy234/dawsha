import type { Collection, HttpRequest } from '../../shared/http/types'

export interface SavedRequestPath { collection: Collection; request: HttpRequest; path: string }

export function requestPaths(collection: Collection, folderId: string | null = null): SavedRequestPath[] {
  const result: SavedRequestPath[] = []
  const visited = new Set<string>()
  const visit = (ids: string[], prefix: string): void => {
    for (const id of ids) {
      if (visited.has(id)) continue
      visited.add(id)
      const request = collection.requests[id]
      if (request) result.push({ collection, request, path: `${prefix}/${request.name}` })
      const folder = collection.folders[id]
      if (folder) visit(folder.order, `${prefix}/${folder.name}`)
    }
  }
  const folder = folderId ? collection.folders[folderId] : null
  visit(folder?.order ?? collection.order, folder ? `${collection.name}/${folder.name}` : collection.name)
  return result
}

export function findFolder(collection: Collection, path: string): string | null | undefined {
  if (path === collection.name || path === collection.id) return null
  const parts = path.split('/').slice(1)
  let order = collection.order
  let found: string | undefined
  for (const part of parts) {
    found = order.find(id => collection.folders[id]?.name === part)
    if (!found) return undefined
    order = collection.folders[found].order
  }
  return found
}

export function collectionPaths(collection: Collection): unknown[] {
  const paths: unknown[] = [{ kind: 'collection', collectionId: collection.id, path: collection.name }]
  const visited = new Set<string>()
  const visit = (order: string[], prefix: string): void => {
    for (const id of order) {
      const folder = collection.folders[id]
      if (!folder || visited.has(id)) continue
      visited.add(id)
      const path = `${prefix}/${folder.name}`
      paths.push({ kind: 'folder', collectionId: collection.id, folderId: id, path })
      visit(folder.order, path)
    }
  }
  visit(collection.order, collection.name)
  return [...paths, ...requestPaths(collection).map(({ request, path }) => ({ path, collectionId: collection.id, requestId: request.id, method: request.method, kind: request.kind }))]
}
