import { addTarget, locateVariable, secretName, withCollectionValue, withCurrentValue, withNewCollectionVariable, withNewVariable, type VariableHit, type VariableTarget } from '../../shared/http/variableScope'
import { toast } from '../components/toast'
import { http } from './httpClient'
import { currentTab, httpUi } from './httpState'

export interface VariableContext { collectionId: string | null; environmentId: string | null }

export const activeVariableContext = (): VariableContext => ({ collectionId: currentTab()?.collectionId ?? null, environmentId: httpUi.state.workspace?.activeEnvironmentId ?? null })

export function scopeOf(name: string, context: VariableContext = activeVariableContext()): VariableHit {
  return locateVariable(httpUi.state.workspace, context.collectionId, context.environmentId, name)
}

export const isDefinedVariable = (name: string, context?: VariableContext): boolean => scopeOf(name, context).source !== 'unset'

export function newVariableTarget(context: VariableContext = activeVariableContext()): VariableTarget {
  return addTarget(httpUi.state.workspace, context.collectionId, context.environmentId)
}

export const isSecretHit = (hit: VariableHit, name: string): boolean => (hit.source === 'environment' || hit.source === 'globals' ? hit.variable.type === 'secret' : hit.source === 'collection' && secretName(name))

async function refresh(): Promise<void> {
  const workspace = await http().load(httpUi.state.projectDir)
  httpUi.set({ workspace }, 'side', 'page', 'chrome', 'tabs', 'request')
}

async function saved(work: Promise<unknown>, failure: string): Promise<boolean> {
  try {
    await work
    await refresh()
    return true
  } catch {
    toast(failure, 'error')
    return false
  }
}

export function saveVariableValue(name: string, value: string, context?: VariableContext): Promise<boolean> {
  const hit = scopeOf(name, context)
  const dir = httpUi.state.projectDir
  const failure = `Could not save ${name}.`
  if (hit.source === 'environment') return saved(http().saveEnvironment(dir, { ...hit.environment, variables: withCurrentValue(hit.environment.variables, name, value) }), failure)
  if (hit.source === 'collection') return saved(http().saveCollection(dir, { ...hit.collection, variables: withCollectionValue(hit.collection.variables, name, value) }), failure)
  if (hit.source === 'globals') return saved(http().saveGlobals(dir, withCurrentValue(httpUi.state.workspace?.globals ?? [], name, value)), failure)
  return Promise.resolve(false)
}

export function addVariable(name: string, value: string, context?: VariableContext): Promise<boolean> {
  const target = newVariableTarget(context)
  const dir = httpUi.state.projectDir
  const failure = `Could not add ${name}.`
  if (target.kind === 'environment') return saved(http().saveEnvironment(dir, { ...target.environment, variables: withNewVariable(target.environment.variables, name, value) }), failure)
  if (target.kind === 'collection') return saved(http().saveCollection(dir, { ...target.collection, variables: withNewCollectionVariable(target.collection.variables, name, value) }), failure)
  return saved(http().saveGlobals(dir, withNewVariable(httpUi.state.workspace?.globals ?? [], name, value)), failure)
}
