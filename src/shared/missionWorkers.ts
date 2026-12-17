import type { AgentKind } from './types'

export type WorkerRole = 'implement' | 'review'

export interface MissionWorkerPreset {
  id: string
  name: string
  role: WorkerRole
  provider: AgentKind
  model: string
  instructions: string
}

const IMPLEMENT =
  'Make the smallest change that meets every criterion. Touch only the files the task owns, keep existing behavior elsewhere, and say plainly what you changed.'
const REVIEW =
  'Check each acceptance criterion against the files. Reject anything outside the task, and list every problem you find with the file it is in.'

export const MISSION_WORKERS: readonly MissionWorkerPreset[] = [
  { id: 'claude-implementer', name: 'Claude implementer', role: 'implement', provider: 'claude', model: 'sonnet', instructions: IMPLEMENT },
  { id: 'claude-reviewer', name: 'Claude reviewer', role: 'review', provider: 'claude', model: 'sonnet', instructions: REVIEW },
  { id: 'codex-implementer', name: 'Codex implementer', role: 'implement', provider: 'codex', model: '', instructions: IMPLEMENT },
  { id: 'codex-reviewer', name: 'Codex reviewer', role: 'review', provider: 'codex', model: '', instructions: REVIEW },
  { id: 'agy-implementer', name: 'Antigravity implementer', role: 'implement', provider: 'agy', model: '', instructions: IMPLEMENT },
  { id: 'agy-reviewer', name: 'Antigravity reviewer', role: 'review', provider: 'agy', model: '', instructions: REVIEW }
]

export function workerPreset(id: string, provider?: AgentKind): MissionWorkerPreset | undefined {
  return MISSION_WORKERS.find(p => p.id === id && (provider === undefined || p.provider === provider))
}

export const CLAUDE_MODELS = ['fable', 'opus', 'sonnet', 'haiku'] as const

const MODEL_NAME = /^[A-Za-z0-9][\w.:-]{0,59}$/

export function modelFits(provider: AgentKind, model: string): boolean {
  if (model === '') return provider !== 'claude'
  if (!MODEL_NAME.test(model)) return false
  if (provider === 'claude') return (CLAUDE_MODELS as readonly string[]).includes(model) || /^claude-[\w.-]{1,60}$/.test(model)
  return true
}

export interface WorkerChoice {
  id: string
  provider: AgentKind
  model?: string
}

/** The plan's workers as the presets define them. Throws a plain message when the choice cannot run. */
export function resolveWorkers(workers: readonly WorkerChoice[], allowSwitch: boolean): WorkerChoice[] {
  const chosen = workers.map(w => {
    const preset = workerPreset(w.id, w.provider)
    if (!preset) throw new Error('Choose workers from the list.')
    return preset
  })
  if (!chosen.some(p => p.role === 'implement' && (allowSwitch || p.provider === chosen[0].provider))) {
    throw new Error('Choose a worker who can make the changes on the primary provider.')
  }
  return chosen.map(p => ({ id: p.id, provider: p.provider, model: p.model }))
}
