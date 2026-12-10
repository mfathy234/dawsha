import { randomUUID } from 'node:crypto'
import type { EnvVariable, Workspace } from '../../shared/http/types'
import { sanitizeRequest } from '../../shared/http/formatHelpers'

const sensitive = /(?:token|secret|password|api[-_]?key|authorization|cookie)/i
export const secretName = (name: string): boolean => sensitive.test(name)
const reference = (value: string): boolean => /^\{\{[^{}]+\}\}$/.test(value)

/** Credentials become references before any project write, including direct UI saves. */
export function protectWorkspace(input: Workspace): Workspace {
  const workspace = structuredClone(input)
  const secrets = new Map<string, string>()
  const add = (value: string, key = `secret_${randomUUID().replace(/-/g, '')}`): string => {
    if (!value || reference(value)) return value
    secrets.set(value, key)
    const old = workspace.globals.find(v => v.key === key)
    if (old) { old.currentValue = value; old.sharedValue = ''; old.type = 'secret' }
    else workspace.globals.push({ key, currentValue: value, sharedValue: '', type: 'secret', enabled: true })
    return `{{${key}}}`
  }
  for (const variable of [...workspace.globals, ...workspace.environments.flatMap(e => e.variables)]) {
    if (variable.type === 'secret' || secretName(variable.key)) {
      variable.type = 'secret'
      variable.currentValue ||= variable.sharedValue
      if (variable.currentValue) secrets.set(variable.currentValue, variable.key)
      if (variable.sharedValue) secrets.set(variable.sharedValue, variable.key)
      variable.sharedValue = ''
    }
  }
  for (const collection of workspace.collections) {
    for (const request of Object.values(collection.requests)) {
      const extracted: Record<string, string> = {}
      sanitizeRequest(request, extracted)
      let serialized = JSON.stringify(request)
      for (const [key, value] of Object.entries(extracted)) {
        const unique = `credential_${randomUUID().replace(/-/g, '')}_${key}`
        serialized = serialized.split(`{{${key}}}`).join(add(value, unique))
      }
      collection.requests[request.id] = JSON.parse(serialized) as typeof request
    }
  }
  const structural = new Set(['id', 'name', 'dir', 'kind', 'method', 'key', 'type', 'language', 'order', 'preRequest', 'postResponse'])
  const clean = (value: unknown, field = ''): unknown => {
    if (structural.has(field)) return value
    if (typeof value === 'string') {
      return value.split(/(\{\{[^{}]*\}\})/g).map(part => {
        if (reference(part)) return part
        const pattern = [...secrets.keys()].sort((a, b) => b.length - a.length).map(secret => secret.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')
        return pattern ? part.replace(new RegExp(pattern, 'g'), secret => `{{${secrets.get(secret)}}}`) : part
      }).join('')
    }
    if (Array.isArray(value)) return value.map(item => clean(item))
    if (!value || typeof value !== 'object') return value
    const obj = value as Record<string, unknown>
    const next = { ...obj }
    if (typeof obj.key === 'string' && secretName(obj.key) && typeof obj.value === 'string') {
      next.value = obj.key.toLowerCase() === 'authorization' && /^Bearer /i.test(obj.value)
        ? `Bearer ${add(obj.value.slice(7))}` : add(obj.value)
    }
    for (const key of ['token', 'password', 'clientSecret', 'secretKey', 'sessionToken', 'accessKey']) {
      if (typeof obj[key] === 'string') next[key] = add(obj[key] as string)
    }
    if (obj.type === 'apikey' && typeof obj.value === 'string') next.value = add(obj.value)
    for (const key of Object.keys(next)) next[key] = clean(next[key], key)
    return next
  }
  workspace.collections = clean(workspace.collections) as Workspace['collections']
  // A second pass masks occurrences in siblings visited before a credential was found.
  workspace.collections = clean(workspace.collections) as Workspace['collections']
  for (const variable of [...workspace.globals, ...workspace.environments.flatMap(e => e.variables)]) {
    if (variable.type === 'default') variable.sharedValue = clean(variable.sharedValue) as string
  }
  return workspace
}

export function sharedVariables(variables: EnvVariable[]): Omit<EnvVariable, 'currentValue'>[] {
  return variables.map(({ currentValue: _current, ...v }) => ({ ...v, sharedValue: v.type === 'secret' ? '' : v.sharedValue }))
}

export function workspaceSecrets(workspace: Workspace): string[] {
  return [...workspace.globals, ...workspace.environments.flatMap(e => e.variables)]
    .filter(v => v.type === 'secret').map(v => v.currentValue || v.sharedValue).filter(Boolean)
}
