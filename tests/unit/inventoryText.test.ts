import { describe, expect, it } from 'vitest'
import { INVENTORY_TEXT, todoEmptyText } from '../../src/renderer/inventory/inventoryText'

describe('todoEmptyText', () => {
  it('tells Claude users the to-do tools are off only when Dawsha read them as off', () => {
    expect(todoEmptyText('claude', false)).toBe(INVENTORY_TEXT.noTodoToolsOff)
    expect(INVENTORY_TEXT.noTodoToolsOff).toContain('off')
  })

  it('keeps the plain line when the tools are on', () => {
    expect(todoEmptyText('claude', true)).toBe(INVENTORY_TEXT.noTodo)
  })

  it('keeps the plain line when Dawsha could not tell, so it never nags by mistake', () => {
    expect(todoEmptyText('claude', null)).toBe(INVENTORY_TEXT.noTodo)
  })

  it('never mentions the Claude switches for Codex, which always has update_plan', () => {
    expect(todoEmptyText('codex', false)).toBe('No to-do list yet. The agent writes one for jobs with a few steps.')
  })
})

describe('todoToolsOn', () => {
  it('is on only when every to-do switch is on', async () => {
    const { todoToolsState } = await import('../../src/shared/agentFeatures')
    expect(todoToolsState({ ok: true, file: 'f', states: [{ id: 'todo-tools', on: true }, { id: 'tasks', on: true }] })).toBe(true)
    expect(todoToolsState({ ok: true, file: 'f', states: [{ id: 'todo-tools', on: true }, { id: 'tasks', on: false }] })).toBe(false)
    expect(todoToolsState({ ok: false, file: 'f', error: 'bad json' })).toBeNull()
  })
})
