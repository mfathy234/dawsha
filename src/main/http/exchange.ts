import type { Collection, EnvVariable, HttpRequest, Scripts, Workspace } from '../../shared/http/types'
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

export function scriptInput(workspace: Workspace, request: HttpRequest, collectionId: string | null, environmentId: string | null, variables: Record<string, string>): ScriptInput {
  const values = (rows: EnvVariable[]): Record<string, string> => Object.fromEntries(rows.filter(v => v.enabled).map(v => [v.key, v.currentValue || v.sharedValue]))
  return { request, phase: 'pre', variables, environment: values(workspace.environments.find(e => e.id === environmentId)?.variables ?? []), collection: Object.fromEntries((workspace.collections.find(c => c.id === collectionId)?.variables ?? []).filter(v => v.enabled).map(v => [v.key, v.value])), globals: values(workspace.globals) }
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
