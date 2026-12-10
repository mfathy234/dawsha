import type { Auth, EnvVariable, HttpRequest, Workspace } from './types'

export type VariableOverrides = Record<string, string> | { data?: Record<string, string>; local?: Record<string, string> }

function current(variables: EnvVariable[]): Record<string, string> {
  return Object.fromEntries(variables.filter(v => v.enabled).map(v => [v.key, v.currentValue || v.sharedValue]))
}

function inheritedAuth(workspace: Workspace, collectionId: string | null, requestId: string): Auth {
  const collection = workspace.collections.find(c => c.id === collectionId)
  if (!collection) return { type: 'none' }
  const visit = (ids: string[], auth: Auth, seen: Set<string>): Auth | undefined => {
    for (const id of ids) {
      if (id === requestId) return auth
      const folder = collection.folders[id]
      if (!folder || seen.has(id)) continue
      seen.add(id)
      const found = visit(folder.order, folder.auth.type === 'inherit' ? auth : folder.auth, seen)
      if (found) return found
    }
    return undefined
  }
  return visit(collection.order, collection.auth, new Set()) ?? collection.auth
}

function dynamic(key: string): string | undefined {
  switch (key) {
    case '$guid': return crypto.randomUUID()
    case '$timestamp': return String(Math.floor(Date.now() / 1000))
    case '$isoTimestamp': return new Date().toISOString()
    case '$randomInt': return String(Math.floor(Math.random() * 1001))
    default: return undefined
  }
}

function mapStrings<T>(value: T, replace: (text: string) => string): T {
  if (typeof value === 'string') return replace(value) as T
  if (Array.isArray(value)) return value.map(item => mapStrings(item, replace)) as T
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, mapStrings(item, replace)])) as T
  }
  return value
}

function basicValue(username: string, password: string): string {
  return btoa(Array.from(new TextEncoder().encode(`${username}:${password}`), byte => String.fromCharCode(byte)).join(''))
}

function literalSecrets(request: HttpRequest): string[] {
  const secrets: string[] = []
  try {
    const url = new URL(request.url)
    if (url.password) {
      const password = decodeURIComponent(url.password)
      secrets.push(password, basicValue(decodeURIComponent(url.username), password))
    }
  } catch { /* Unresolved URLs are validated when sent. */ }
  for (const header of request.headers.filter(value => value.enabled)) {
    if (/^(authorization|proxy-authorization)$/i.test(header.key)) secrets.push(header.value.replace(/^\S+\s+/, ''))
    if (/token|secret|password|api[-_]?key/i.test(header.key)) secrets.push(header.value)
    if (/^cookie$/i.test(header.key)) for (const pair of header.value.split(';')) secrets.push(pair.slice(pair.indexOf('=') + 1).trim())
  }
  return secrets.filter(Boolean)
}

export function resolveRequest(request: HttpRequest, workspace: Workspace, collectionId: string | null, environmentId: string | null, overrides: VariableOverrides = {}): { request: HttpRequest; secrets: string[]; usesSecret: boolean } {
  const collection = workspace.collections.find(c => c.id === collectionId)
  const environment = workspace.environments.find(e => e.id === environmentId)
  const layered = typeof overrides.local === 'object' || typeof overrides.data === 'object'
  const extra = layered ? { ...(overrides.data as Record<string, string>), ...(overrides.local as Record<string, string>) } : overrides as Record<string, string>
  const values: Record<string, string> = Object.assign(Object.create(null) as Record<string, string>, current(workspace.globals), Object.fromEntries((collection?.variables ?? []).filter(v => v.enabled).map(v => [v.key, v.value])), current(environment?.variables ?? []), extra)
  const secretVars = new Set<string>()
  const track = (rows: EnvVariable[]): void => { for (const row of rows.filter(v => v.enabled)) { if (row.type === 'secret') secretVars.add(row.key); else secretVars.delete(row.key) } }
  track(workspace.globals)
  for (const row of collection?.variables ?? []) secretVars.delete(row.key)
  track(environment?.variables ?? [])
  for (const key of Object.keys(extra)) secretVars.delete(key)
  let usesSecret = false
  const lookup = (key: string, fallback: string): string => {
    const dynamicValue = dynamic(key)
    if (dynamicValue !== undefined) return dynamicValue
    if (!Object.hasOwn(values, key)) return fallback
    if (secretVars.has(key)) usesSecret = true
    return values[key]
  }
  const replace = (text: string): string => {
    let resolved = text
    for (let count = 0; count < 10; count++) {
      const next = resolved.replace(/\{\{\s*([^{}]+?)\s*\}\}/g, (match, key: string) => lookup(key, match))
      if (next === resolved) break
      resolved = next
    }
    return resolved
  }
  const auth = request.auth.type === 'inherit' ? inheritedAuth(workspace, collectionId, request.id) : request.auth
  const resolved = mapStrings({ ...request, auth }, replace)
  for (const variable of resolved.pathVariables.filter(v => v.enabled)) {
    resolved.url = resolved.url.replace(new RegExp(`:${variable.key.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?=/|[?#]|$)`, 'g'), encodeURIComponent(variable.value))
  }
  const secrets = [...workspace.globals, ...(environment?.variables ?? [])].filter(v => v.type === 'secret').map(v => v.currentValue || v.sharedValue).filter(Boolean)
  const secretKeys = /^(token|password|secretKey|clientSecret|sessionToken|value)$/
  for (const [key, value] of Object.entries(resolved.auth)) if (secretKeys.test(key) && typeof value === 'string' && value) secrets.push(value)
  if (resolved.auth.type === 'basic') secrets.push(basicValue(resolved.auth.username, resolved.auth.password))
  secrets.push(...literalSecrets(resolved))
  return { request: resolved, secrets: [...new Set(secrets)], usesSecret: usesSecret || resolved.auth.type !== 'none' }
}

export function secretVariants(secrets: string[]): string[] {
  return [...new Set(secrets.filter(Boolean).flatMap(secret => {
    const encoded = [secret, JSON.stringify(secret).slice(1, -1)]
    try { encoded.push(encodeURIComponent(secret), encodeURI(secret), new URLSearchParams({ value: secret }).toString().slice('value='.length)) }
    catch { /* Lone surrogates still need masking in raw text and JSON. */ }
    return encoded.flatMap(item => [item, item.replace(/%[0-9A-F]{2}/g, code => code.toLowerCase())])
  }))].sort((a, b) => b.length - a.length)
}

const MIN_MASK_LENGTH = 6
const WORD = /[A-Za-z0-9]/

function tokenPattern(variants: string[]): RegExp | null {
  if (!variants.length) return null
  const alternatives = variants.map(variant => {
    const body = variant.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
    return `${WORD.test(variant[0]) ? '(?<![A-Za-z0-9])' : ''}${body}${WORD.test(variant[variant.length - 1]) ? '(?![A-Za-z0-9])' : ''}`
  })
  return new RegExp(alternatives.join('|'), 'g')
}

/** Returns new values; neither the original response nor its nested arrays are mutated. Only whole tokens of at least six characters are masked. */
export function maskSecrets<T>(value: T, secrets: string[]): T {
  const pattern = tokenPattern(secretVariants(secrets.filter(secret => secret.length >= MIN_MASK_LENGTH)))
  if (!pattern) return value
  return mapStrings(value, text => text.replace(pattern, '••••'))
}
