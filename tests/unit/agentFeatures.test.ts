import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it, vi } from 'vitest'
import { FEATURES, featureStates, mergeFeature, parseClaudeSettings, validFeatureRequest } from '../../src/shared/agentFeatures'
import { sectionsMatching } from '../../src/shared/settingsSearch'

vi.mock('electron', () => ({ ipcMain: { handle: () => undefined } }))

const todo = FEATURES[0]
const tasks = FEATURES[1]

describe('agent feature switches', () => {
  it('keeps every other key, in order, when a switch is turned on', () => {
    const before = JSON.stringify({ model: 'opus', env: { FOO: 'bar' }, permissions: { allow: ['Bash'] } })
    const merged = mergeFeature(before, todo, true)
    if (!merged.ok) throw new Error(merged.error)
    expect(JSON.parse(merged.text)).toEqual({ model: 'opus', env: { FOO: 'bar', CLAUDE_CODE_ENABLE_TODO_TOOLS: '1' }, permissions: { allow: ['Bash'] } })
    expect(Object.keys(JSON.parse(merged.text))).toEqual(['model', 'env', 'permissions'])
  })

  it('creates env when missing and from an empty file', () => {
    for (const text of ['{"a":1}', '', '  \n']) {
      const merged = mergeFeature(text, tasks, true)
      if (!merged.ok) throw new Error(merged.error)
      expect(JSON.parse(merged.text).env).toEqual({ CLAUDE_CODE_ENABLE_TASKS: '1' })
    }
  })

  it('turning off removes only that key and leaves a file without env alone', () => {
    const off = mergeFeature('{"env":{"CLAUDE_CODE_ENABLE_TASKS":"1","FOO":"bar"},"x":2}', tasks, false)
    if (!off.ok) throw new Error(off.error)
    expect(JSON.parse(off.text)).toEqual({ env: { FOO: 'bar' }, x: 2 })
    const none = mergeFeature('{"x":2}', tasks, false)
    if (!none.ok) throw new Error(none.error)
    expect(JSON.parse(none.text)).toEqual({ x: 2 })
  })

  it('refuses text that is not a JSON object or has a bad env', () => {
    for (const text of ['{ nope', '[1]', '"x"', 'null', '{"env":[]}', '{"env":"x"}']) expect(mergeFeature(text, todo, true).ok).toBe(false)
    expect(parseClaudeSettings('{ nope')).toMatchObject({ ok: false, error: expect.stringContaining('not valid JSON') })
  })

  it('reads a leading byte order mark and reports which switches are on', () => {
    const parsed = parseClaudeSettings('﻿{"env":{"CLAUDE_CODE_ENABLE_TODO_TOOLS":"1","CLAUDE_CODE_ENABLE_TASKS":"0"}}')
    if (!parsed.ok) throw new Error(parsed.error)
    expect(featureStates(parsed.env)).toEqual([{ id: 'todo-tools', on: true }, { id: 'tasks', on: false }])
  })

  it('accepts only known ids and booleans from the page', () => {
    expect(validFeatureRequest({ id: 'tasks', on: true })).toEqual({ feature: tasks, on: true })
    expect(validFeatureRequest({ id: 'nope', on: true })).toBeNull()
    expect(validFeatureRequest({ id: 'tasks', on: 'yes' })).toBeNull()
    expect(validFeatureRequest(null)).toBeNull()
  })

  it('is found by search', () => {
    const sections = [{ id: 'features', label: 'Claude Code features', lede: '' }, { id: 'about', label: 'About', lede: '' }]
    expect(sectionsMatching(sections, 'CLAUDE_CODE_ENABLE_TASKS').map((section) => section.id)).toEqual(['features'])
  })
})

describe('agent feature file', () => {
  const temp = (): string => mkdtempSync(join(tmpdir(), 'dawsha-features-'))

  it('writes into a new folder and then into an existing file, keeping other keys', async () => {
    const { writeFeature, readFeatures } = await import('../../src/main/agentFeatures')
    const file = join(temp(), 'nested', 'settings.json')
    expect((await writeFeature(file, todo, true)).ok).toBe(true)
    writeFileSync(file, JSON.stringify({ keep: 1, env: { A: 'b', CLAUDE_CODE_ENABLE_TODO_TOOLS: '1' } }))
    const result = await writeFeature(file, tasks, true)
    expect(result).toMatchObject({ ok: true, states: [{ id: 'todo-tools', on: true }, { id: 'tasks', on: true }] })
    expect(JSON.parse(readFileSync(file, 'utf8'))).toEqual({ keep: 1, env: { A: 'b', CLAUDE_CODE_ENABLE_TODO_TOOLS: '1', CLAUDE_CODE_ENABLE_TASKS: '1' } })
    expect(existsSync(`${file}.dawsha-tmp`)).toBe(false)
    expect((await readFeatures(file)).ok).toBe(true)
  })

  it('never overwrites a file that is not valid JSON', async () => {
    const { writeFeature } = await import('../../src/main/agentFeatures')
    const file = join(temp(), 'settings.json')
    writeFileSync(file, '{ "model": "opus", ')
    const result = await writeFeature(file, todo, true)
    expect(result).toMatchObject({ ok: false, error: expect.stringContaining('not valid JSON') })
    expect(readFileSync(file, 'utf8')).toBe('{ "model": "opus", ')
  })

  it('finds the file from the test home, the config folder or the home folder', async () => {
    const { claudeSettingsPath } = await import('../../src/main/agentFeatures')
    expect(claudeSettingsPath({ DAWSHA_CLAUDE_HOME: join('x', 'h') }, 'home')).toBe(join('x', 'h', '.claude', 'settings.json'))
    expect(claudeSettingsPath({ CLAUDE_CONFIG_DIR: join('x', 'c') }, 'home')).toBe(join('x', 'c', 'settings.json'))
    expect(claudeSettingsPath({}, 'home')).toBe(join('home', '.claude', 'settings.json'))
  })
})
