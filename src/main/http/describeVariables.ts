import type { VariableInfo, Workspace } from '../../shared/http/types'
import { secretName } from './secrets'

const BUILT_IN = new Set(['$guid', '$timestamp', '$isoTimestamp', '$randomInt'])

export function describeVariables(workspace: Workspace, collectionId: string | null, environmentId: string | null, names: string[]): VariableInfo[] {
  const environment = workspace.environments.find((entry) => entry.id === environmentId)
  const collection = workspace.collections.find((entry) => entry.id === collectionId)
  return [...new Set(names)].map((name): VariableInfo => {
    const fromEnvironment = environment?.variables.find((entry) => entry.enabled && entry.key === name)
    if (fromEnvironment) return fromVariable(name, fromEnvironment.type === 'secret', fromEnvironment.currentValue || fromEnvironment.sharedValue, 'environment')
    const fromCollection = collection?.variables.find((entry) => entry.enabled && entry.key === name)
    if (fromCollection) return fromVariable(name, secretName(name), fromCollection.value, 'collection')
    const fromGlobals = workspace.globals.find((entry) => entry.enabled && entry.key === name)
    if (fromGlobals) return fromVariable(name, fromGlobals.type === 'secret', fromGlobals.currentValue || fromGlobals.sharedValue, 'globals')
    if (BUILT_IN.has(name)) return { name, value: null, secret: false, source: 'built-in' }
    return { name, value: null, secret: false, source: 'unset' }
  })
}

function fromVariable(name: string, secret: boolean, value: string, source: VariableInfo['source']): VariableInfo {
  return { name, value: secret ? null : value, secret, source }
}
