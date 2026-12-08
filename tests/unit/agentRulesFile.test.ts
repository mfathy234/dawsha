import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { agentRulesPath, ensureAgentRulesFile, inspectAgentRules, loadAgentRules, stripLineComments } from '../../src/main/agentRules'

const folder = (): string => mkdtempSync(join(tmpdir(), 'dawsha-rules-file-'))

describe('agent rules file', () => {
  it('drops full-line // comments and keeps // inside strings', () => {
    const text = '// a note\n{ "rules": [], "x": "http://a" }\n  // another'
    expect(JSON.parse(stripLineComments(text))).toEqual({ rules: [], x: 'http://a' })
  })

  it('creates a commented template once and never overwrites an edit', () => {
    const dir = folder()
    const path = ensureAgentRulesFile(dir)
    expect(path).toBe(agentRulesPath(dir))
    const template = readFileSync(path, 'utf8')
    expect(template).toContain('//')
    expect(loadAgentRules(dir, () => { throw new Error('template must load') })).toEqual([])
    writeFileSync(path, '{ "rules": [] }')
    ensureAgentRulesFile(dir)
    expect(readFileSync(path, 'utf8')).toBe('{ "rules": [] }')
  })

  it('reports counts for a good file and the errors for a bad one', () => {
    const dir = folder()
    expect(inspectAgentRules(dir)).toMatchObject({ exists: false, loaded: 0, errors: [] })
    const rule = { agent: 'claude', id: 'mine', state: 'blocked', priority: 2000, region: 'recent', matchers: [{ contains: 'Approve me' }] }
    writeFileSync(agentRulesPath(dir), JSON.stringify({ rules: [rule] }))
    const good = inspectAgentRules(dir)
    expect(good).toMatchObject({ exists: true, loaded: 1, errors: [] })
    expect(good.builtIn).toBeGreaterThan(5)
    writeFileSync(agentRulesPath(dir), JSON.stringify({ rules: [{ ...rule, matchs: [] }] }))
    const bad = inspectAgentRules(dir)
    expect(bad.loaded).toBe(0)
    expect(bad.errors[0]).toContain('unknown rule field')
  })
})
