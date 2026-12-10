import { SAFE_METHODS, type HttpSettings } from './types'

export interface RequestRisk {
  saved: boolean
  secret: boolean
  file: boolean
  newHost: boolean
}

/** Trust bypasses write prompts only; asking for every request still asks for every request. */
export function approvalPolicy(settings: HttpSettings, method: string, environmentId: string | null, risk?: RequestRisk): 'allow' | 'ask' | 'deny' {
  if (settings.agentAccess === 'off') return 'deny'
  if (settings.agentAccess === 'never-ask') return 'allow'
  if (settings.agentAccess === 'ask-all') return 'ask'
  if (risk && (risk.secret || risk.file || risk.newHost)) return 'ask'
  if (SAFE_METHODS.some(safe => safe === method.toUpperCase())) return 'allow'
  return environmentId && settings.trustedWriteEnvironments.includes(environmentId) && (!risk || risk.saved) ? 'allow' : 'ask'
}
