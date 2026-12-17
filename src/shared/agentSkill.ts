import type { AgentKind } from './types'

export type SkillInstallState = 'installed' | 'outdated' | 'missing'
export type SkillAgent = Extract<AgentKind, 'claude' | 'codex'>
export type SkillStatus = Record<SkillAgent, SkillInstallState>
export type SkillChange = { ok: true; status: SkillStatus } | { ok: false; error: string }

export const SKILL_AGENTS: readonly SkillAgent[] = ['claude', 'codex']

const WORDS: Record<SkillInstallState, string> = { installed: 'Installed', outdated: 'Installed, an older copy', missing: 'Not installed' }
const LABELS: Record<SkillAgent, string> = { claude: 'Claude', codex: 'Codex' }

export const skillSummary = (status: SkillStatus): string => SKILL_AGENTS.map((agent) => `${LABELS[agent]}: ${WORDS[status[agent]].toLowerCase()}`).join('. ') + '.'
export const skillInstalled = (status: SkillStatus): boolean => SKILL_AGENTS.some((agent) => status[agent] !== 'missing')
export const skillCurrent = (status: SkillStatus): boolean => SKILL_AGENTS.every((agent) => status[agent] === 'installed')
