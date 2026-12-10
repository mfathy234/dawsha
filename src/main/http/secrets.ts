import { randomUUID } from 'node:crypto'
import type { EnvVariable, Workspace } from '../../shared/http/types'
import { sanitizeRequest } from '../../shared/http/formatHelpers'

const sensitive = /(?:token|secret|password|api[-_]?key|authorization|cookie)/i
export const secretName = (name: string): boolean => sensitive.test(name)
const reference = (value: string): boolean => /^\{\{[^{}]+\}\}$/.test(value)

const structural = new Set(['id', 'name', 'dir', 'kind', 'method', 'key', 'type', 'language', 'order', 'preRequest', 'postResponse'])

class SecretProtector {
  readonly workspace: Workspace
  private readonly secrets = new Map<string, string>()
  constructor(input: Workspace) { this.workspace = structuredClone(input) }

  private add(value: string, key = `secret_${randomUUID().replace(/-/g, '')}`): string {
    if (!value || reference(value)) return value
    this.secrets.set(value, key)
    const old = this.workspace.globals.find(v => v.key === key)
    if (old) { old.currentValue = value; old.sharedValue = ''; old.type = 'secret' }
    else this.workspace.globals.push({ key, currentValue: value, sharedValue: '', type: 'secret', enabled: true })
    return `{{${key}}}`
  }

  private collectVariables(): void {
    for (const variable of [...this.workspace.globals, ...this.workspace.environments.flatMap(e => e.variables)]) {
      if (variable.type === 'secret' || secretName(variable.key)) {
        variable.type = 'secret'
        variable.currentValue ||= variable.sharedValue
        if (variable.currentValue) this.secrets.set(variable.currentValue, variable.key)
        if (variable.sharedValue) this.secrets.set(variable.sharedValue, variable.key)
        variable.sharedValue = ''
      }
    }
  }

  private collectRequests(): void {
    for (const collection of this.workspace.collections) {
      for (const request of Object.values(collection.requests)) {
        const extracted: Record<string, string> = {}
        sanitizeRequest(request, extracted)
        for (const example of request.examples) {
          const preview = { ...request, headers: example.headers, body: { type: 'raw' as const, language: 'json' as const, text: example.body } }
          sanitizeRequest(preview, extracted)
          example.body = preview.body.text
        }
        let serialized = JSON.stringify(request)
        for (const [key, value] of Object.entries(extracted)) {
          const unique = `credential_${randomUUID().replace(/-/g, '')}_${key}`
          serialized = serialized.split(`{{${key}}}`).join(this.add(value, unique))
        }
        collection.requests[request.id] = JSON.parse(serialized) as typeof request
      }
    }
  }

  private cleanText(value: string): string {
    const pattern = [...this.secrets.keys()].sort((a, b) => b.length - a.length).map(secret => secret.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')
    return value.split(/(\{\{[^{}]*\}\})/g).map(part => reference(part) || !pattern ? part : part.replace(new RegExp(pattern, 'g'), secret => `{{${this.secrets.get(secret)}}}`)).join('')
  }

  private clean(value: unknown, field = ''): unknown {
    if (structural.has(field)) return value
    if (typeof value === 'string') return this.cleanText(value)
    if (Array.isArray(value)) return value.map(item => this.clean(item))
    if (!value || typeof value !== 'object') return value
    const obj = value as Record<string, unknown>
    const next = { ...obj }
    if (typeof obj.key === 'string' && secretName(obj.key) && typeof obj.value === 'string') {
      next.value = obj.key.toLowerCase() === 'authorization' && /^Bearer /i.test(obj.value)
        ? `Bearer ${this.add(obj.value.slice(7))}` : this.add(obj.value)
    }
    for (const key of ['token', 'password', 'clientSecret', 'secretKey', 'sessionToken', 'accessKey']) {
      if (typeof obj[key] === 'string') next[key] = this.add(obj[key] as string)
    }
    if (obj.type === 'apikey' && typeof obj.value === 'string') next.value = this.add(obj.value)
    for (const key of Object.keys(next)) next[key] = this.clean(next[key], key)
    return next
  }

  protect(): Workspace {
    this.collectVariables(); this.collectRequests()
    this.workspace.collections = this.clean(this.workspace.collections) as Workspace['collections']
    // Revisit siblings that preceded a newly extracted credential.
    this.workspace.collections = this.clean(this.workspace.collections) as Workspace['collections']
    for (const variable of [...this.workspace.globals, ...this.workspace.environments.flatMap(e => e.variables)]) {
      if (variable.type === 'default') variable.sharedValue = this.cleanText(variable.sharedValue)
    }
    return this.workspace
  }
}

/** Credentials become references before any project write, including direct UI saves. */
export function protectWorkspace(input: Workspace): Workspace { return new SecretProtector(input).protect() }

export function sharedVariables(variables: EnvVariable[]): Omit<EnvVariable, 'currentValue'>[] {
  return variables.map(({ currentValue: _current, ...v }) => ({ ...v, sharedValue: v.type === 'secret' ? '' : v.sharedValue }))
}

export function workspaceSecrets(workspace: Workspace): string[] {
  return [...workspace.globals, ...workspace.environments.flatMap(e => e.variables)]
    .filter(v => v.type === 'secret').map(v => v.currentValue || v.sharedValue).filter(Boolean)
}
