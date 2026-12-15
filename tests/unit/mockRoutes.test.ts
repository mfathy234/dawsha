import { describe, expect, it } from 'vitest'
import { editRoute, newRoute, parentOf, pathOfUrl, routesOf, testPath, withPath } from '../../src/shared/http/mockRoutes'
import type { Collection } from '../../src/shared/http/types'

const collection = (): Collection => {
  const orders = newRoute({ request: 'r1', example: 'e1' }, 'GET', '/api/orders')
  const health = { ...newRoute({ request: 'r2', example: 'e2' }, 'GET', '{{baseUrl}}/api/health?x=1'), examples: [] }
  return {
    id: 'c', name: 'C', dir: '', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [], order: ['r1', 'f1'],
    folders: { f1: { id: 'f1', name: 'F', auth: { type: 'inherit' }, scripts: { preRequest: '', postResponse: '' }, order: ['r2'] } },
    requests: { r1: orders, r2: health }
  }
}

describe('paths', () => {
  it('reads and replaces the path while keeping the origin or variable prefix', () => {
    expect(pathOfUrl('{{baseUrl}}/api/orders?page=2')).toBe('/api/orders')
    expect(pathOfUrl('https://x.test')).toBe('/')
    expect(withPath('{{baseUrl}}/api/orders?page=2', 'api/items')).toBe('{{baseUrl}}/api/items')
    expect(withPath('/old', '/new')).toBe('/new')
    expect(withPath('http://localhost:1/a', '/b')).toBe('http://localhost:1/b')
  })

  it('fills :parameters for a test request', () => {
    expect(testPath('/api/orders/:id/lines/:line_no')).toBe('/api/orders/1/lines/1')
  })
})

describe('routes', () => {
  it('lists a route per example and finds the folder of a request', () => {
    const c = collection()
    expect(routesOf(c)).toEqual([{ requestId: 'r1', exampleId: 'e1', method: 'GET', path: '/api/orders', status: 200, name: 'Example' }])
    expect(parentOf(c, 'r2')).toBe('f1')
    expect(parentOf(c, 'r1')).toBeNull()
    expect(routesOf(undefined)).toEqual([])
  })

  it('edits method, path, status and body without touching the other fields or examples', () => {
    const request = collection().requests.r1
    const edited = editRoute(request, 'e1', { method: 'POST', path: '/api/new', status: 201, body: '{}' })
    expect(edited).toMatchObject({ method: 'POST', url: '/api/new' })
    expect(edited.examples[0]).toMatchObject({ status: 201, body: '{}', name: 'Example' })
    expect(request.url).toBe('/api/orders')
    expect(editRoute(request, 'e1', {}).examples[0]).toEqual(request.examples[0])
  })
})
