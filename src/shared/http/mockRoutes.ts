import type { Collection, HttpMethod, HttpRequest, SavedExample } from './types'

export interface MockRoute {
  requestId: string
  exampleId: string
  method: HttpMethod
  path: string
  status: number
  name: string
}

export const MOCK_STATUS_CODES = [200, 201, 204, 400, 401, 403, 404, 409, 422, 500, 503] as const
export const MOCK_METHODS: readonly HttpMethod[] = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE']

const ORIGIN = /^(?:\{\{[^{}]+\}\}|[a-z][a-z0-9+.-]*:\/\/[^/?#]*)/i

export function pathOfUrl(url: string): string {
  const rest = url.replace(ORIGIN, '').split('?')[0]
  return rest === '' ? '/' : rest
}

/** The url with its path replaced: an origin or {{variable}} prefix stays, the query goes. */
export function withPath(url: string, path: string): string {
  const prefix = ORIGIN.exec(url)?.[0] ?? ''
  const clean = path.trim().replace(/^\/*/, '/')
  return `${prefix}${clean}`
}

export function routesOf(collection: Collection | undefined): MockRoute[] {
  if (!collection) return []
  return Object.values(collection.requests).flatMap((request) => request.examples.map((example) => ({
    requestId: request.id,
    exampleId: example.id,
    method: request.method,
    path: pathOfUrl(request.url),
    status: example.status,
    name: example.name
  })))
}

/** The folder a request sits in, or null for the collection root. */
export function parentOf(collection: Collection, requestId: string): string | null {
  return Object.values(collection.folders).find((folder) => folder.order.includes(requestId))?.id ?? null
}

export const routeLabel = (route: Pick<MockRoute, 'method' | 'path'>): string => `${route.method} ${route.path}`

/** A path with its :parameters filled in, so a test request can reach the route. */
export const testPath = (path: string): string => path.replace(/:[A-Za-z_]\w*/g, '1')

export function newRoute(ids: { request: string; example: string }, method: HttpMethod, path: string): HttpRequest {
  const example: SavedExample = { id: ids.example, name: 'Example', status: 200, headers: [{ key: 'Content-Type', value: 'application/json', enabled: true }], body: '{\n  "ok": true\n}' }
  return {
    id: ids.request,
    name: `${method} ${path}`,
    kind: 'http',
    method,
    url: path,
    params: [],
    pathVariables: [],
    headers: [],
    body: { type: 'none' },
    auth: { type: 'inherit' },
    scripts: { preRequest: '', postResponse: '' },
    settings: {},
    examples: [example]
  }
}

export function editRoute(request: HttpRequest, exampleId: string, patch: { method?: HttpMethod; path?: string; status?: number; body?: string }): HttpRequest {
  const next = { ...request }
  if (patch.method) next.method = patch.method
  if (patch.path !== undefined) next.url = withPath(request.url, patch.path)
  if (patch.status !== undefined || patch.body !== undefined) {
    next.examples = request.examples.map((example) => (example.id === exampleId ? { ...example, ...(patch.status !== undefined ? { status: patch.status } : {}), ...(patch.body !== undefined ? { body: patch.body } : {}) } : example))
  }
  return next
}
