import type { VariableInfo, Workspace } from '../../shared/http/types'
import { hitValue, locateVariable } from '../../shared/http/variableScope'
import { secretName } from './secrets'

export function describeVariables(workspace: Workspace, collectionId: string | null, environmentId: string | null, names: string[]): VariableInfo[] {
  return [...new Set(names)].map((name): VariableInfo => {
    const hit = locateVariable(workspace, collectionId, environmentId, name)
    if (hit.source === 'built-in' || hit.source === 'unset') return { name, value: null, secret: false, source: hit.source }
    const secret = hit.source === 'collection' ? secretName(name) : hit.variable.type === 'secret'
    return { name, value: secret ? null : hitValue(hit), secret, source: hit.source }
  })
}
