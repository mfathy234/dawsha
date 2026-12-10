import { DEFAULT_SETTINGS, type Auth, type HttpMethod, type HttpRequest, type KeyValue, type RequestBody } from '../../shared/http/types'

let counter = 0

export const newId = (prefix: string): string => {
  counter += 1
  return `${prefix}-${Date.now().toString(36)}-${counter.toString(36)}-${Math.random().toString(36).slice(2, 6)}`
}

export function blankRequest(name = 'New request'): HttpRequest {
  return {
    id: newId('req'),
    name,
    kind: 'http',
    method: 'GET',
    url: '',
    params: [],
    pathVariables: [],
    headers: [],
    body: { type: 'none' },
    auth: { type: 'inherit' },
    scripts: { preRequest: '', postResponse: '' },
    settings: {},
    examples: []
  }
}

export const emptyRow = (): KeyValue => ({ key: '', value: '', enabled: true })

export const appendRow = (rows: readonly KeyValue[], row: KeyValue = emptyRow()): KeyValue[] => [...rows, row]

export const patchRow = <T extends KeyValue>(rows: readonly T[], index: number, patch: Partial<T>): T[] => rows.map((row, at) => (at === index ? { ...row, ...patch } : row))

export const removeRow = <T extends KeyValue>(rows: readonly T[], index: number): T[] => rows.filter((_, at) => at !== index)

export const hasContent = (rows: readonly KeyValue[]): number => rows.filter((row) => row.key.trim() !== '').length

export function splitQuery(url: string): { url: string; params: KeyValue[] } {
  const cut = url.indexOf('?')
  if (cut < 0) return { url, params: [] }
  const params = url
    .slice(cut + 1)
    .split('&')
    .filter((part) => part !== '')
    .map((part): KeyValue => {
      const eq = part.indexOf('=')
      const decode = (text: string): string => {
        try {
          return decodeURIComponent(text)
        } catch {
          return text
        }
      }
      return eq < 0 ? { key: decode(part), value: '', enabled: true } : { key: decode(part.slice(0, eq)), value: decode(part.slice(eq + 1)), enabled: true }
    })
  return { url: url.slice(0, cut), params }
}

export function pathVariableNames(url: string): string[] {
  const path = url.replace(/^[a-z][a-z0-9+.-]*:\/\/[^/]*/i, '').split('?')[0]
  return [...new Set([...path.matchAll(/\/:([A-Za-z_]\w*)/g)].map((match) => match[1]))]
}

export function syncPathVariables(url: string, existing: readonly KeyValue[]): KeyValue[] {
  return pathVariableNames(url).map((name) => existing.find((row) => row.key === name) ?? { key: name, value: '', enabled: true })
}

export function toBulk(rows: readonly KeyValue[]): string {
  return rows.map((row) => `${row.enabled ? '' : '//'}${row.key}:${row.value}`).join('\n')
}

export function fromBulk(text: string): KeyValue[] {
  return text
    .split(/\r?\n/)
    .filter((line) => line.trim() !== '')
    .map((line) => {
      const enabled = !line.startsWith('//')
      const body = enabled ? line : line.slice(2)
      const at = body.indexOf(':')
      return at < 0 ? { key: body.trim(), value: '', enabled } : { key: body.slice(0, at).trim(), value: body.slice(at + 1).trim(), enabled }
    })
}

export function withMethod(request: HttpRequest, method: HttpMethod): HttpRequest {
  return { ...request, kind: request.kind === 'websocket' ? 'http' : request.kind, method }
}

export function asKind(request: HttpRequest, kind: HttpRequest['kind']): HttpRequest {
  if (kind === 'graphql') return { ...request, kind, method: 'POST', body: request.body.type === 'graphql' ? request.body : { type: 'graphql', query: '', variables: '' } }
  if (kind === 'websocket') return { ...request, kind, method: 'GET', body: { type: 'none' } }
  return { ...request, kind }
}

export function withBodyType(body: RequestBody, type: RequestBody['type']): RequestBody {
  if (body.type === type) return body
  switch (type) {
    case 'none':
      return { type: 'none' }
    case 'raw':
      return { type: 'raw', language: 'json', text: '' }
    case 'urlencoded':
      return { type: 'urlencoded', fields: [] }
    case 'form':
      return { type: 'form', fields: [] }
    case 'binary':
      return { type: 'binary', file: '' }
    default:
      return { type: 'graphql', query: '', variables: '' }
  }
}

export const AUTH_LABELS: Record<Auth['type'], string> = {
  inherit: 'Inherit from collection',
  none: 'No auth',
  bearer: 'Bearer token',
  basic: 'Basic auth',
  apikey: 'API key',
  oauth2: 'OAuth 2.0',
  digest: 'Digest',
  aws: 'AWS Signature',
  ntlm: 'NTLM'
}

export function blankAuth(type: Auth['type']): Auth {
  switch (type) {
    case 'bearer':
      return { type, token: '{{token}}' }
    case 'basic':
    case 'digest':
      return { type, username: '', password: '' }
    case 'apikey':
      return { type, key: '', value: '', addTo: 'header' }
    case 'oauth2':
      return { type, grant: 'client_credentials', tokenUrl: '', clientId: '', tokenVariable: 'token' }
    case 'aws':
      return { type, accessKey: '', secretKey: '', region: '', service: '' }
    case 'ntlm':
      return { type, username: '', password: '' }
    default:
      return { type }
  }
}

export const effectiveSetting = <K extends keyof typeof DEFAULT_SETTINGS>(request: HttpRequest, key: K): (typeof DEFAULT_SETTINGS)[K] => (request.settings[key] ?? DEFAULT_SETTINGS[key]) as (typeof DEFAULT_SETTINGS)[K]

export const sameRequest = (a: HttpRequest, b: HttpRequest): boolean => JSON.stringify(a) === JSON.stringify(b)
