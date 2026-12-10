import type { VariableInfo } from '../../shared/http/types'
import { http } from './httpClient'
import { currentTab, httpUi } from './httpState'

export function variableResolver(): (name: string) => Promise<VariableInfo | null> {
  return async (name) => {
    const { projectDir, workspace } = httpUi.state
    const [info] = await http().describeVariables(projectDir, currentTab()?.collectionId ?? null, workspace?.activeEnvironmentId ?? null, [name])
    return info ?? null
  }
}
