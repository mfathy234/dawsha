import { describe, expect, it } from 'vitest'
import { EMPTY_INVENTORY, type ChatInventory, type FileTouch } from '../../src/shared/chatInventory'
import { buildHandoff, HANDOFF_LIST_MAX } from '../../src/shared/inventoryHandoff'

const file = (path: string, extra: Partial<FileTouch> = {}): FileTouch => ({ path, reads: 0, edits: 0, created: false, added: 0, removed: 0, lastAt: 1, byHelper: false, viaShell: false, seenByGit: false, ...extra })
const context = { folder: 'E:\\app', agentName: 'Claude Code' }

const inventory: ChatInventory = {
  ...EMPTY_INVENTORY,
  plan: { title: 'Fix the bug', updatedAt: 1, steps: [{ text: 'Find it', status: 'completed' }, { text: 'Fix it', status: 'in_progress', active: 'Fixing it' }, { text: 'Ship', status: 'pending' }] },
  files: [file('E:\\app\\src\\a.ts', { edits: 2 }), file('E:\\app\\notes.md', { edits: 1, created: true }), file('E:\\app\\README.md', { reads: 3 }), file('C:\\other\\x.txt', { edits: 1 })],
  connectors: [{ key: 'gmail', name: 'Gmail', server: 'claude_ai_Gmail', count: 2, failed: 1, lastAt: 1, calls: [] }],
  skills: [{ name: 'frontend-design', uses: 1, lastAt: 1, via: 'tool' }],
  artifacts: [
    { key: 'u', url: 'https://claude.ai/artifact/AAAA', title: 'Bug notes', file: '', publishes: 2, lastAt: 1, failed: false, deleted: false },
    { key: 'v', url: 'https://claude.ai/artifact/BBBB', title: 'Old', file: '', publishes: 1, lastAt: 1, failed: false, deleted: true }
  ]
}

describe('buildHandoff', () => {
  it('names the folder, the numbered to-do list with statuses, and what was created, edited and used', () => {
    const text = buildHandoff(inventory, context)
    expect(text).toContain('earlier Claude Code session in this folder: E:\\app')
    expect(text).toContain('Plan: Fix the bug')
    expect(text).toContain('1. [x] Find it\n2. [~] Fix it\n3. [ ] Ship')
    expect(text).toContain('Files it created:\n- notes.md')
    expect(text).toContain('Files it edited:\n- src/a.ts\n- C:\\other\\x.txt')
    expect(text).toContain('- Gmail (2 calls, 1 failed)')
    expect(text).toContain('- frontend-design')
    expect(text).toContain('- Bug notes https://claude.ai/artifact/AAAA')
    expect(text).toContain('carry on with the first step that is not done')
  })

  it('lists the latest commands, oldest first, with failures marked and the total', () => {
    const run = (id: string, text: string, failed = false) => ({ id, text, description: id === 'c3' ? 'Run the tests' : '', at: 1, failed, byHelper: false })
    const text = buildHandoff({ ...inventory, commands: { count: 9, failed: 2, recent: [run('c3', 'npm test', true), run('c2', 'git status'), run('c1', 'ls')] } }, context)
    expect(text).toContain('Latest commands it ran:\n- ls\n- git status\n- Run the tests (failed)\n- 9 in all, 2 failed')
    expect(buildHandoff(inventory, context)).not.toContain('Latest commands')
  })

  it('leaves out files that were only read, and deleted pages', () => {
    const text = buildHandoff(inventory, context)
    expect(text).not.toContain('README.md')
    expect(text).not.toContain('Old')
  })

  it('leaves out empty groups and asks what is next when nothing is left to do', () => {
    const text = buildHandoff({ ...EMPTY_INVENTORY, plan: { title: '', updatedAt: 1, steps: [{ text: 'Done', status: 'completed' }] } }, context)
    expect(text).not.toContain('Files it')
    expect(text).not.toContain('Connectors')
    expect(text).toContain('ask me what to do next')
  })

  it('caps long lists with a count of the rest', () => {
    const many = Array.from({ length: HANDOFF_LIST_MAX + 5 }, (_, index) => file(`E:\\app\\f${index}.ts`, { edits: 1 }))
    const text = buildHandoff({ ...EMPTY_INVENTORY, files: many }, context)
    expect(text).toContain('- and 5 more')
    expect(text).not.toContain(`f${HANDOFF_LIST_MAX}.ts`)
  })
})
