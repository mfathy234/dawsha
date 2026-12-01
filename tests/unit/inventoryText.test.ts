import { describe, expect, it } from 'vitest'
import { todoEmptyText } from '../../src/renderer/inventory/inventoryText'

describe('todoEmptyText', () => {
  it('tells Claude users the to-do tools must be on, and how to turn them on', () => {
    const text = todoEmptyText('claude')
    expect(text).toContain('CLAUDE_CODE_ENABLE_TODO_TOOLS')
    expect(text).toContain('CLAUDE_CODE_ENABLE_TASKS')
    expect(text).toContain('~/.claude/settings.json')
    expect(text).toContain('new session')
  })

  it('keeps the plain line for Codex, which always has update_plan', () => {
    expect(todoEmptyText('codex')).toBe('No to-do list yet. The agent writes one for jobs with a few steps.')
  })
})
