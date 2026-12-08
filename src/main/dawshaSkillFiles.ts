import { existsSync, lstatSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, rmdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { SKILL_AGENTS, type SkillChange, type SkillInstallState, type SkillStatus } from '../shared/agentSkill'
import { DAWSHA_SKILL, SKILL_NAME } from '../shared/dawshaSkill'
import type { AgentKind } from '../shared/types'

/** Each agent's home folder: ~/.claude, ~/.codex and ~/.gemini, the same skill roots the skills page reads. */
export type SkillHomes = Record<AgentKind, string>

export const skillFolder = (home: string): string => join(home, 'skills', SKILL_NAME)
export const skillFile = (home: string): string => join(skillFolder(home), 'SKILL.md')

function stateOf(home: string): SkillInstallState {
  try {
    return readFileSync(skillFile(home), 'utf8') === DAWSHA_SKILL ? 'installed' : 'outdated'
  } catch {
    return 'missing'
  }
}

export function skillStatus(homes: SkillHomes): SkillStatus {
  return { claude: stateOf(homes.claude), codex: stateOf(homes.codex), gemini: stateOf(homes.gemini) }
}

const isLink = (path: string): boolean => {
  try {
    return lstatSync(path).isSymbolicLink()
  } catch {
    return false
  }
}

function writeSkill(home: string): void {
  const folder = skillFolder(home)
  if (isLink(folder) || isLink(skillFile(home))) throw new Error(`${folder} is a link; Dawsha will not write through it.`)
  mkdirSync(folder, { recursive: true })
  const temp = `${skillFile(home)}.dawsha-tmp`
  try {
    writeFileSync(temp, DAWSHA_SKILL, 'utf8')
    renameSync(temp, skillFile(home))
  } catch (error) {
    rmSync(temp, { force: true })
    throw error
  }
}

function removeSkill(home: string): void {
  const folder = skillFolder(home)
  if (isLink(folder)) throw new Error(`${folder} is a link; Dawsha will not remove through it.`)
  if (!existsSync(skillFile(home))) return
  rmSync(skillFile(home), { force: true })
  if (readdirSync(folder).length === 0) rmdirSync(folder)
}

function apply(homes: SkillHomes, agents: readonly AgentKind[], change: (home: string) => void): SkillChange {
  const wanted = SKILL_AGENTS.filter((agent) => agents.includes(agent))
  try {
    for (const agent of wanted) change(homes[agent])
    return { ok: true, status: skillStatus(homes) }
  } catch (error) {
    return { ok: false, error: (error as Error).message }
  }
}

export const installSkill = (homes: SkillHomes, agents: readonly AgentKind[] = SKILL_AGENTS): SkillChange => apply(homes, agents, writeSkill)
export const removeInstalledSkill = (homes: SkillHomes, agents: readonly AgentKind[] = SKILL_AGENTS): SkillChange => apply(homes, agents, removeSkill)
