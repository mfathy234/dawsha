import type { AgentRule, DetectionOptions } from '../shared/agentRules/types'
import { configurePermissionDetection } from '../shared/permissionPrompt'
import { store } from './state'

let overrides: readonly AgentRule[] = []

export const detectionOptions = (): DetectionOptions => ({
  enhanced: store.state.settings.agentStatus.enhancedDetection,
  titleSpinner: store.state.settings.agentStatus.titleSpinner,
  overrides
})

export function setAgentRuleOverrides(rules: readonly AgentRule[]): void {
  overrides = rules
  configurePermissionDetection(detectionOptions())
}

export function installAgentDetection(rules: readonly AgentRule[] = []): void {
  overrides = rules
  configurePermissionDetection(detectionOptions())
  store.subscribe(() => configurePermissionDetection(detectionOptions()))
}
