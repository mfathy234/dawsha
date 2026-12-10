import { createHash } from 'node:crypto'
import type { Auth, Collection, EnvVariable, HttpRequest, Scripts, Workspace } from '../../shared/http/types'
import type { ScriptInput, ScriptOutput } from './scripts'
import { secretName } from './secrets'

export function scriptChain(collection: Collection | undefined, request: HttpRequest): Scripts[] {
  if (!collection) return [request.scripts]
  const visit = (ids: string[], chain: Scripts[], seen: Set<string>): Scripts[] | null => {
    for (const id of ids) {
      if (id === request.id) return [...chain, request.scripts]
      const folder = collection.folders[id]
      if (!folder || seen.has(id)) continue
      seen.add(id)
      const found = visit(folder.order, [...chain, folder.scripts], seen)
      if (found) return found
    }
    return null
  }
  return visit(collection.order, [collection.scripts], new Set()) ?? [collection.scripts, request.scripts]
}

export const hasScripts = (chain: Scripts[]): boolean => chain.some(script => Boolean(script.preRequest || script.postResponse))

export function collectionScriptsHash(collection: Collection): string {
  const texts = (scripts: Scripts): string[] => [scripts.preRequest, scripts.postResponse]
  const folders = Object.keys(collection.folders).sort().map(id => [id, texts(collection.folders[id].scripts)])
  const requests = Object.keys(collection.requests).sort().map(id => [id, texts(collection.requests[id].scripts)])
  return createHash('sha256').update(JSON.stringify([texts(collection.scripts), folders, requests])).digest('hex')
}

export const trustEntry = (collection: Collection): string => `${collection.id}@${collectionScriptsHash(collection)}`

export function scriptInput(workspace: Workspace, request: HttpRequest, collectionId: string | null, environmentId: string | null, variables: Record<string, string>): ScriptInput {
  const values = (rows: EnvVariable[]): Record<string, string> => Object.fromEntries(rows.filter(v => v.enabled).map(v => [v.key, v.currentValue || v.sharedValue]))
  return { request, phase: 'pre', variables, iterationData: { ...variables }, environment: values(workspace.environments.find(e => e.id === environmentId)?.variables ?? []), collection: Object.fromEntries((workspace.collections.find(c => c.id === collectionId)?.variables ?? []).filter(v => v.enabled).map(v => [v.key, v.value])), globals: values(workspace.globals) }
}

export function applyScriptOutput(workspace: Workspace, output: ScriptOutput, collectionId: string | null, environmentId: string | null): void {
  const update = (rows: EnvVariable[], values: Record<string, string>): EnvVariable[] => Object.entries(values).map(([key, value]) => {
    const previous = rows.find(v => v.key === key)
    return { key, type: secretName(key) ? 'secret' : previous?.type ?? 'default', sharedValue: previous?.sharedValue ?? '', currentValue: value, enabled: previous?.enabled ?? true }
  })
  workspace.globals = update(workspace.globals, output.globals)
  const env = workspace.environments.find(e => e.id === environmentId)
  if (env) env.variables = update(env.variables, output.environment)
  const collection = workspace.collections.find(c => c.id === collectionId)
  if (collection) collection.variables = Object.entries(output.collection).map(([key, value]) => ({ key, value, enabled: true }))
}

export function requestFiles(request: HttpRequest): string[] {
  if (request.body.type === 'binary') return [request.body.file]
  return request.body.type === 'form' ? request.body.fields.filter(field => field.enabled && field.type === 'file').map(field => field.value) : []
}

/** Preserve other placeholders for pre-request variables while freezing approved file paths. */
export function requestForScripts(original: HttpRequest, resolved: HttpRequest): HttpRequest {
  const request = structuredClone(original)
  if (request.body.type === 'binary' && resolved.body.type === 'binary') request.body.file = resolved.body.file
  if (request.body.type === 'form' && resolved.body.type === 'form') {
    const fields = resolved.body.fields
    request.body.fields = request.body.fields.map((field, index) => field.type === 'file' ? { ...field, value: fields[index].value } : field)
  }
  return request
}

export function scriptSecrets(input: ScriptInput): string[] {
  return [input.variables, input.collection, input.environment, input.globals].flatMap(values => Object.entries(values).filter(([name]) => secretName(name)).map(([, value]) => value))
}

function changedScope(before: Record<string, string>, after: Record<string, string>): string[] {
  return [...new Set([...Object.keys(before), ...Object.keys(after)])].filter(key => before[key] !== after[key])
}

export function hasScopeChanges(before: ScriptInput, after: ScriptInput): boolean {
  return (['globals', 'environment', 'collection'] as const).some(scope => changedScope(before[scope], after[scope]).length > 0)
}

/** Compare-and-swap each changed key so user edits made during the exchange win. */
export function mergeScriptScopes(workspace: Workspace, before: ScriptInput, after: ScriptInput, collectionId: string | null, environmentId: string | null): void {
  const update = (rows: EnvVariable[], old: Record<string, string>, next: Record<string, string>): void => {
    for (const key of changedScope(old, next)) {
      const index = rows.findIndex(row => row.key === key)
      const current = rows[index]
      if ((current ? current.currentValue || current.sharedValue : undefined) !== old[key]) continue
      if (!(key in next)) { if (index >= 0) rows.splice(index, 1); continue }
      const variable: EnvVariable = { ...current, key, currentValue: next[key], sharedValue: current?.sharedValue ?? '', type: secretName(key) ? 'secret' : current?.type ?? 'default', enabled: current?.enabled ?? true }
      if (index < 0) rows.push(variable); else rows[index] = variable
    }
  }
  update(workspace.globals, before.globals, after.globals)
  const environment = workspace.environments.find(item => item.id === environmentId)
  if (environment) update(environment.variables, before.environment, after.environment)
  const collection = workspace.collections.find(item => item.id === collectionId)
  if (!collection) return
  for (const key of changedScope(before.collection, after.collection)) {
    const index = collection.variables.findIndex(row => row.key === key)
    if (collection.variables[index]?.value !== before.collection[key]) continue
    if (!(key in after.collection)) { if (index >= 0) collection.variables.splice(index, 1) }
    else if (index < 0) collection.variables.push({ key, value: after.collection[key], enabled: true })
    else collection.variables[index] = { ...collection.variables[index], value: after.collection[key] }
  }
}

export type OAuthAuth = Extract<Auth, { type: 'oauth2' }>
export interface OAuthToken { access_token: string; refresh_token?: string; expires_in?: number }

export function validOAuthToken(value: unknown): value is OAuthToken {
  if (!value || typeof value !== 'object') return false
  const token = value as Record<string, unknown>
  return typeof token.access_token === 'string' && !!token.access_token
    && (token.refresh_token === undefined || typeof token.refresh_token === 'string')
    && (token.expires_in === undefined || typeof token.expires_in === 'number' && Number.isFinite(token.expires_in) && token.expires_in > 0)
}

export function oauthFields(auth: OAuthAuth, variables: EnvVariable[]): Record<string, string> {
  const get = (key: string): string => variables.find(variable => variable.key === key)?.currentValue ?? ''
  const refresh = get(`${auth.tokenVariable}_refresh_token`)
  const fields: Record<string, string> = { grant_type: refresh ? 'refresh_token' : auth.grant, client_id: auth.clientId, client_secret: auth.clientSecret ?? '' }
  if (refresh) fields.refresh_token = refresh
  else if (auth.grant === 'password') { fields.username = auth.username ?? ''; fields.password = auth.password ?? '' }
  else if (auth.grant === 'authorization_code') {
    fields.code = get('oauth_code'); fields.redirect_uri = get('oauth_redirect_uri')
    if (!fields.code) throw new Error('Set oauth_code and oauth_redirect_uri variables after authorizing at the provider auth URL')
  } else if (auth.grant === 'refresh_token') throw new Error(`Set the secret variable ${auth.tokenVariable}_refresh_token first`)
  if (auth.scope) fields.scope = auth.scope
  return fields
}

export function saveOAuthToken(workspace: Workspace, environmentId: string | null, auth: OAuthAuth, token: OAuthToken): void {
  const rows = workspace.environments.find(environment => environment.id === environmentId)?.variables ?? workspace.globals
  const save = (key: string, value: string, secret = true): void => {
    const previous = rows.find(variable => variable.key === key)
    const next: EnvVariable = { key, currentValue: value, type: secret ? 'secret' : 'default', sharedValue: '', enabled: true }
    if (previous) Object.assign(previous, next)
    else rows.push(next)
  }
  save(auth.tokenVariable, token.access_token)
  if (token.refresh_token) save(`${auth.tokenVariable}_refresh_token`, token.refresh_token)
  if (token.expires_in) save(`${auth.tokenVariable}_expires_at`, String(Date.now() + token.expires_in * 1000 - 30_000), false)
}
