import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { installSkill, removeInstalledSkill, skillFile, skillStatus, type SkillHomes } from '../../src/main/dawshaSkillFiles'
import { skillCurrent, skillInstalled, skillSummary } from '../../src/shared/agentSkill'
import { DAWSHA_SKILL } from '../../src/shared/dawshaSkill'

let root: string
let homes: SkillHomes

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'dwrun-skill-'))
  homes = { claude: join(root, '.claude'), codex: join(root, '.codex'), gemini: join(root, '.gemini') }
})
afterEach(() => rmSync(root, { recursive: true, force: true }))

describe('the Dawsha skill text', () => {
  it('is gated on DAWSHA_ENV=1 and teaches the commands and the rules', () => {
    expect(DAWSHA_SKILL).toMatch(/^---\nname: dawsha\n/)
    expect(DAWSHA_SKILL).toContain('Only use this skill if the environment variable DAWSHA_ENV=1')
    expect(DAWSHA_SKILL).toContain('## Diagrams')
    expect(DAWSHA_SKILL).toContain('tagged exactly `mermaid`')
    for (const word of ['agent list', 'agent start', 'prompt <id> "text" --wait', 'agent wait', 'agent read', '--no-focus']) expect(DAWSHA_SKILL).toContain(word)
    expect(DAWSHA_SKILL).toContain('Never close a pane you did not open')
    expect(DAWSHA_SKILL).toContain('read the session with `dawsha agent read <id>` before you send anything again')
    expect(DAWSHA_SKILL).toContain('may ask the person to approve')
    expect(DAWSHA_SKILL).toContain('cannot answer another agent')
  })
})

describe('skill files', () => {
  it('starts with nothing installed', () => {
    const status = skillStatus(homes)
    expect(status).toEqual({ claude: 'missing', codex: 'missing', gemini: 'missing' })
    expect(skillInstalled(status)).toBe(false)
  })

  it('writes SKILL.md under skills/dawsha for every agent', () => {
    const result = installSkill(homes)
    expect(result).toMatchObject({ ok: true })
    for (const home of Object.values(homes)) expect(readFileSync(skillFile(home), 'utf8')).toBe(DAWSHA_SKILL)
    expect(skillFile(homes.claude)).toBe(join(root, '.claude', 'skills', 'dawsha', 'SKILL.md'))
    const status = skillStatus(homes)
    expect(skillCurrent(status)).toBe(true)
    expect(skillSummary(status)).toBe('Claude: installed. Codex: installed. Gemini: installed.')
  })

  it('installs for the agents asked for only', () => {
    installSkill(homes, ['claude'])
    expect(skillStatus(homes)).toEqual({ claude: 'installed', codex: 'missing', gemini: 'missing' })
    expect(existsSync(join(root, '.codex'))).toBe(false)
  })

  it('notices an older copy and replaces it', () => {
    mkdirSync(join(homes.claude, 'skills', 'dawsha'), { recursive: true })
    writeFileSync(skillFile(homes.claude), 'old text')
    expect(skillStatus(homes).claude).toBe('outdated')
    installSkill(homes, ['claude'])
    expect(skillStatus(homes).claude).toBe('installed')
  })

  it('removes the skill and its empty folder, and nothing else', () => {
    installSkill(homes)
    writeFileSync(join(homes.codex, 'skills', 'dawsha', 'notes.md'), 'mine')
    mkdirSync(join(homes.claude, 'skills', 'other'), { recursive: true })
    writeFileSync(join(homes.claude, 'skills', 'other', 'SKILL.md'), 'keep')
    const result = removeInstalledSkill(homes)
    expect(result).toMatchObject({ ok: true })
    expect(existsSync(join(homes.claude, 'skills', 'dawsha'))).toBe(false)
    expect(existsSync(join(homes.codex, 'skills', 'dawsha', 'notes.md'))).toBe(true)
    expect(existsSync(skillFile(homes.codex))).toBe(false)
    expect(readFileSync(join(homes.claude, 'skills', 'other', 'SKILL.md'), 'utf8')).toBe('keep')
    expect(skillStatus(homes)).toEqual({ claude: 'missing', codex: 'missing', gemini: 'missing' })
  })

  it('removing when nothing is installed is not an error', () => {
    expect(removeInstalledSkill(homes)).toMatchObject({ ok: true })
  })

  it('does not write through a link', () => {
    const target = join(root, 'elsewhere')
    mkdirSync(target)
    mkdirSync(join(homes.claude, 'skills'), { recursive: true })
    try { symlinkSync(target, join(homes.claude, 'skills', 'dawsha'), 'junction') } catch { return }
    const result = installSkill(homes, ['claude'])
    expect(result).toMatchObject({ ok: false })
    expect(existsSync(join(target, 'SKILL.md'))).toBe(false)
  })

  it('leaves no temp file behind', () => {
    installSkill(homes, ['claude'])
    expect(existsSync(`${skillFile(homes.claude)}.dawsha-tmp`)).toBe(false)
  })
})
