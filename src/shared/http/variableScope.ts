import type { Collection, EnvVariable, Environment, KeyValue, Workspace } from './types'

const sensitive = /(?:token|secret|password|api[-_]?key|authorization|cookie)/i
const timing = /expires|token[-_]?type/i
export const secretName = (name: string): boolean => sensitive.test(name) && !timing.test(name)

export const BUILT_IN_VARIABLES: ReadonlySet<string> = new Set(['$guid', '$timestamp', '$isoTimestamp', '$randomInt'])

export type VariableHit =
  | { source: 'environment'; environment: Environment; variable: EnvVariable }
  | { source: 'collection'; collection: Collection; variable: KeyValue }
  | { source: 'globals'; variable: EnvVariable }
  | { source: 'built-in' }
  | { source: 'unset' }

export type VariableTarget = { kind: 'environment'; environment: Environment } | { kind: 'collection'; collection: Collection } | { kind: 'globals' }

export function locateVariable(workspace: Workspace | null, collectionId: string | null, environmentId: string | null, name: string): VariableHit {
  const environment = workspace?.environments.find((entry) => entry.id === environmentId)
  const fromEnvironment = environment?.variables.find((entry) => entry.enabled && entry.key === name)
  if (environment && fromEnvironment) return { source: 'environment', environment, variable: fromEnvironment }
  const collection = workspace?.collections.find((entry) => entry.id === collectionId)
  const fromCollection = collection?.variables.find((entry) => entry.enabled && entry.key === name)
  if (collection && fromCollection) return { source: 'collection', collection, variable: fromCollection }
  const fromGlobals = workspace?.globals.find((entry) => entry.enabled && entry.key === name)
  if (fromGlobals) return { source: 'globals', variable: fromGlobals }
  return BUILT_IN_VARIABLES.has(name) ? { source: 'built-in' } : { source: 'unset' }
}

export function hitValue(hit: VariableHit): string | null {
  if (hit.source === 'environment' || hit.source === 'globals') return hit.variable.currentValue || hit.variable.sharedValue
  if (hit.source === 'collection') return hit.variable.value
  return null
}

export function addTarget(workspace: Workspace | null, collectionId: string | null, environmentId: string | null): VariableTarget {
  const environment = workspace?.environments.find((entry) => entry.id === environmentId)
  if (environment) return { kind: 'environment', environment }
  const collection = workspace?.collections.find((entry) => entry.id === collectionId)
  if (collection) return { kind: 'collection', collection }
  return { kind: 'globals' }
}

export function withCurrentValue(variables: readonly EnvVariable[], key: string, value: string): EnvVariable[] {
  const at = variables.findIndex((entry) => entry.enabled && entry.key === key)
  return variables.map((entry, index) => (index === at ? { ...entry, currentValue: value } : entry))
}

export function withCollectionValue(variables: readonly KeyValue[], key: string, value: string): KeyValue[] {
  const at = variables.findIndex((entry) => entry.enabled && entry.key === key)
  return variables.map((entry, index) => (index === at ? { ...entry, value } : entry))
}

export function withNewVariable(variables: readonly EnvVariable[], key: string, value: string): EnvVariable[] {
  const at = variables.findIndex((entry) => entry.key === key)
  if (at >= 0) return variables.map((entry, index) => (index === at ? { ...entry, enabled: true, currentValue: value, sharedValue: entry.type === 'secret' ? '' : value } : entry))
  return [...variables, { key, type: 'default', sharedValue: value, currentValue: value, enabled: true }]
}

export function withNewCollectionVariable(variables: readonly KeyValue[], key: string, value: string): KeyValue[] {
  const at = variables.findIndex((entry) => entry.key === key)
  if (at >= 0) return variables.map((entry, index) => (index === at ? { ...entry, enabled: true, value } : entry))
  return [...variables, { key, value, enabled: true }]
}
