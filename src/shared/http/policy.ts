import { SAFE_METHODS, type HttpSettings } from './types'

/** Trust bypasses write prompts only; asking for every request still asks for every request. */
export function approvalPolicy(settings: HttpSettings, method: string, environmentId: string | null): 'allow' | 'ask' | 'deny' {
  if (settings.agentAccess === 'off') return 'deny'
  if (settings.agentAccess === 'never-ask') return 'allow'
  if (settings.agentAccess === 'ask-all') return 'ask'
  if (SAFE_METHODS.some(safe => safe === method.toUpperCase())) return 'allow'
  return environmentId && settings.trustedWriteEnvironments.includes(environmentId) ? 'allow' : 'ask'
}
