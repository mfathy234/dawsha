import { describe, expect, it } from 'vitest'
import type { Collection, HttpRequest } from '../../src/shared/http/types'
import { applyMove, dropPlacement, flattenCollections, flattenProjects, parentOf, projectKey, requestPath, type ProjectTree } from '../../src/renderer/http/treeModel'
import { blankRequest } from '../../src/renderer/http/requestModel'

const request = (id: string, name: string, method: HttpRequest['method'] = 'GET'): HttpRequest => ({ ...blankRequest(name), id, method })

function sample(): Collection {
  return {
    id: 'c1',
    name: 'Service stock',
    dir: '/x',
    auth: { type: 'none' },
    scripts: { preRequest: '', postResponse: '' },
    variables: [],
    order: ['f1', 'r3'],
    folders: {
      f1: { id: 'f1', name: 'Stock', auth: { type: 'inherit' }, scripts: { preRequest: '', postResponse: '' }, order: ['r1', 'f2', 'r2'] },
      f2: { id: 'f2', name: 'Deep', auth: { type: 'inherit' }, scripts: { preRequest: '', postResponse: '' }, order: [] }
    },
    requests: { r1: request('r1', 'List stock'), r2: request('r2', 'Purchase', 'POST'), r3: request('r3', 'Health') }
  }
}

describe('HTTP tree', () => {
  it('flattens nested folders in saved order with depth', () => {
    const rows = flattenCollections([sample()], new Set())
    expect(rows.map((row) => `${row.depth}:${row.name}`)).toEqual(['0:Service stock', '1:Stock', '2:List stock', '2:Deep', '2:Purchase', '1:Health'])
  })

  it('hides the children of closed folders and collections', () => {
    expect(flattenCollections([sample()], new Set(['f1'])).map((row) => row.name)).toEqual(['Service stock', 'Stock', 'Health'])
    expect(flattenCollections([sample()], new Set(['c1'])).map((row) => row.name)).toEqual(['Service stock'])
  })

  it('filters by name and keeps the folders on the way to a match', () => {
    expect(flattenCollections([sample()], new Set(['f1']), 'purch').map((row) => row.name)).toEqual(['Service stock', 'Stock', 'Purchase'])
    expect(flattenCollections([sample()], new Set(), 'nothing')).toEqual([])
  })

  it('finds parents and the path of a request', () => {
    const collection = sample()
    expect(parentOf(collection, 'r1')).toBe('f1')
    expect(parentOf(collection, 'r3')).toBeNull()
    expect(parentOf(collection, 'zzz')).toBeUndefined()
    expect(requestPath(collection, 'r2')).toEqual(['Service stock', 'Stock'])
  })

  it('places a drop before, after and into a target', () => {
    const collection = sample()
    expect(dropPlacement(collection, 'r3', 'r1', 'before')).toEqual({ parentId: 'f1', index: 0 })
    expect(dropPlacement(collection, 'r3', 'r2', 'after')).toEqual({ parentId: 'f1', index: 3 })
    expect(dropPlacement(collection, 'r1', 'f2', 'into')).toEqual({ parentId: 'f2', index: 0 })
    expect(dropPlacement(collection, 'r1', 'r2', 'after')).toEqual({ parentId: 'f1', index: 2 })
    expect(dropPlacement(collection, 'r1', 'c1', 'into')).toEqual({ parentId: null, index: 2 })
  })

  it('refuses to drop a folder into itself or its own child', () => {
    const collection = sample()
    expect(dropPlacement(collection, 'f1', 'f2', 'into')).toBeNull()
    expect(dropPlacement(collection, 'f1', 'f1', 'after')).toBeNull()
    expect(dropPlacement(collection, 'f1', 'r1', 'before')).toBeNull()
  })

  it('applies a move without touching the original', () => {
    const collection = sample()
    const moved = applyMove(collection, 'r3', { parentId: 'f1', index: 0 })
    expect(moved.folders.f1.order).toEqual(['r3', 'r1', 'f2', 'r2'])
    expect(moved.order).toEqual(['f1'])
    expect(collection.order).toEqual(['f1', 'r3'])
    expect(applyMove(collection, 'r1', { parentId: null, index: 1 }).order).toEqual(['f1', 'r1', 'r3'])
  })
})

describe('Runner ordering', () => {
  it('lists the requests under a folder or the whole collection in tree order', async () => {
    const { requestsUnder } = await import('../../src/renderer/http/treeModel')
    expect(requestsUnder(sample(), null)).toEqual(['r1', 'r2', 'r3'])
    expect(requestsUnder(sample(), 'f1')).toEqual(['r1', 'r2'])
    expect(requestsUnder(sample(), 'f2')).toEqual([])
  })

  it('moves one item to a new slot', async () => {
    const { reorder } = await import('../../src/renderer/http/treeModel')
    expect(reorder(['a', 'b', 'c', 'd'], 0, 2)).toEqual(['b', 'c', 'a', 'd'])
    expect(reorder(['a', 'b', 'c', 'd'], 3, 0)).toEqual(['d', 'a', 'b', 'c'])
    expect(reorder(['a', 'b'], 1, 1)).toEqual(['a', 'b'])
    expect(reorder(['a', 'b'], 5, 0)).toEqual(['a', 'b'])
  })
})

describe('all projects tree', () => {
  const projects: ProjectTree[] = [
    { name: 'Personal', folder: null, collections: [] },
    { name: 'Shop', folder: 'C:/shop', collections: [sample()] },
    { name: 'Broken', folder: 'C:/broken', collections: null }
  ]

  it('groups every project collection under the project name, one level deeper', () => {
    const rows = flattenProjects(projects, new Set())
    expect(rows[0]).toEqual({ kind: 'project', id: projectKey(null), name: 'Personal', folder: null, open: true, note: 'No collections yet.' })
    expect(rows[1]).toMatchObject({ kind: 'project', name: 'Shop', folder: 'C:/shop', note: null })
    expect(rows[2]).toMatchObject({ kind: 'collection', name: 'Service stock', depth: 1, folder: 'C:/shop' })
    expect(rows.filter((row) => row.kind === 'request').every((row) => row.folder === 'C:/shop')).toBe(true)
    expect(rows.at(-1)).toMatchObject({ kind: 'project', name: 'Broken', note: 'Could not be loaded.' })
  })

  it('folds a closed project and drops projects with no match while searching', () => {
    expect(flattenProjects(projects, new Set([projectKey('C:/shop')])).filter((row) => row.kind !== 'project')).toEqual([])
    const found = flattenProjects(projects, new Set([projectKey('C:/shop')]), 'purch')
    expect(found.map((row) => row.name)).toEqual(['Shop', 'Service stock', 'Stock', 'Purchase'])
  })
})
