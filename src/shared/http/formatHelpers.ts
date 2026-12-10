import { HTTP_METHODS, type Collection, type EnvVariable, type HttpMethod, type HttpRequest, type KeyValue } from './types'

/** External documents have heterogeneous, versioned shapes; normalize at the import boundary. */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Document = Record<string, any>
export const uid = (): string => globalThis.crypto.randomUUID()
export const pair = (key: string, value: unknown, enabled = true): KeyValue => ({ key, value: String(value ?? ''), enabled })
export const method = (value: unknown): HttpMethod => {
  const upper = String(value ?? 'GET').toUpperCase()
  if (!HTTP_METHODS.includes(upper as HttpMethod)) throw new Error(`Unsupported HTTP method: ${upper}`)
  return upper as HttpMethod
}

export function newRequest(name = 'Request', url = ''): HttpRequest {
  return { id: uid(), name, kind: 'http', method: 'GET', url, params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'inherit' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [] }
}

export function newCollection(name: string): Collection {
  return { id: uid(), name, dir: '', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [], order: [], folders: {}, requests: {} }
}

export const secretName = (key: string): boolean => /token|secret|password|passwd|api[-_]?key|authorization|credential|private[-_]?key/i.test(key)
export const isReference = (value: string): boolean => !value || /^\{\{[^{}]+\}\}$/.test(value)

export function moveSecret(key: string, value: string, secrets: Record<string, string>): string {
  if (isReference(value)) return value
  const base = key.replace(/[^a-zA-Z0-9_]/g, '_') || 'secret'
  let name = base
  let suffix = 2
  while (Object.hasOwn(secrets, name) && secrets[name] !== value) name = `${base}_${suffix++}`
  secrets[name] = value
  return `{{${name}}}`
}

function sanitizePairs(rows: KeyValue[], secrets: Record<string, string>): void {
  for (const row of rows) {
    if (row.key.toLowerCase() === 'authorization') {
      const [scheme, ...value] = row.value.split(/\s+/)
      row.value = value.length ? `${scheme} ${moveSecret(scheme.toLowerCase() === 'bearer' ? 'token' : 'authorization', value.join(' '), secrets)}` : moveSecret('authorization', row.value, secrets)
    } else if (secretName(row.key)) row.value = moveSecret(row.key, row.value, secrets)
  }
}

function sanitizeJson(value: unknown, secrets: Record<string, string>): unknown {
  if (Array.isArray(value)) return value.map((item) => sanitizeJson(item, secrets))
  if (!value || typeof value !== 'object') return value
  return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, secretName(key) && typeof item === 'string' ? moveSecret(key, item, secrets) : sanitizeJson(item, secrets)]))
}

export function sanitizeRequest(request: HttpRequest, secrets: Record<string, string>): void {
  sanitizeAuth(request.auth, secrets)
  sanitizePairs(request.headers, secrets)
  sanitizePairs(request.params, secrets)
  sanitizePairs(request.pathVariables, secrets)
  // Preserve variable syntax and URL encoding instead of normalizing through URL.href.
  request.url = request.url.replace(/([?&])([^=&]+)=([^&#]*)/g, (all, separator: string, key: string, value: string) => {
    if (!secretName(key)) return all
    let decoded = value
    try { decoded = decodeURIComponent(value) } catch { /* Retain malformed input for engine validation. */ }
    return `${separator}${key}=${moveSecret(key, decoded, secrets)}`
  }).replace(/\/\/([^/@:]+):([^/@]+)@/, (_all, user: string, password: string) => `//${user}:${moveSecret('password', password, secrets)}@`)
  if (request.body.type === 'form' || request.body.type === 'urlencoded') sanitizePairs(request.body.fields, secrets)
  if (request.body.type === 'raw') request.body.text = sanitizeJsonText(request.body.text, secrets)
  if (request.body.type === 'graphql') request.body.variables = sanitizeJsonText(request.body.variables, secrets)
}

function sanitizeJsonText(text: string, secrets: Record<string, string>): string {
  try {
    const original: unknown = JSON.parse(text)
    const sanitized = sanitizeJson(original, secrets)
    return JSON.stringify(original) === JSON.stringify(sanitized) ? text : JSON.stringify(sanitized)
  } catch { return text /* Raw partial JSON is valid editor content. */ }
}

export function sanitizeAuth(auth: Document, secrets: Record<string, string>): void {
  for (const key of ['token', 'password', 'value', 'clientSecret', 'accessKey', 'secretKey', 'sessionToken']) {
    if (typeof auth[key] === 'string') auth[key] = moveSecret(key === 'value' ? String(auth.key ?? 'apiKey') : key, auth[key], secrets)
  }
}

export function envVariables(values: Document[], secrets: Record<string, string>): EnvVariable[] {
  return values.map((value) => {
    const key = String(value.key ?? value.name ?? '')
    const text = String(value.value ?? value.sharedValue ?? '')
    const secret = value.type === 'secret' || secretName(key)
    if (secret) moveSecret(key, text, secrets)
    // Internal import values go directly to encrypted machine storage, never to shared files or IPC.
    return { key, type: secret ? 'secret' : 'default', sharedValue: secret ? '' : text, currentValue: secret ? text : '', enabled: value.enabled !== false && value.disabled !== true }
  })
}

export function addRequest(collection: Collection, request: HttpRequest, parent?: string): void {
  collection.requests[request.id] = request
  ;(parent ? collection.folders[parent].order : collection.order).push(request.id)
}
