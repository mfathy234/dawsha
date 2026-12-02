import { describe, expect, it } from 'vitest'
import { EMPTY_COMMANDS, EMPTY_PLAN, INVENTORY_MAX_CALLS, type ConnectorCall, type InventoryPlan } from '../../src/shared/chatInventory'
import { addCommand, addConnectorCall, applyPlanCall, callSummary, failCommand, failConnectorCall, touchFile, useSkill } from '../../src/shared/inventoryReduce'

const call = (id: string, at = 1, failed = false): ConnectorCall => ({ id, tool: 'search threads', summary: '', at, failed, byHelper: false })

describe('applyPlanCall', () => {
  it('replaces the list on TodoWrite and keeps the active form', () => {
    const plan = applyPlanCall(EMPTY_PLAN, 'TodoWrite', { todos: [{ content: 'Run tests', activeForm: 'Running tests', status: 'in_progress' }, { content: 'Ship', status: 'nope' }] }, undefined, 5)
    expect(plan).toEqual({ title: '', steps: [{ text: 'Run tests', status: 'in_progress', active: 'Running tests' }, { text: 'Ship', status: 'pending' }], updatedAt: 5 })
  })

  it('reads an MCP plan tool with its title', () => {
    const plan = applyPlanCall(EMPTY_PLAN, 'mcp__helper-desk__plan', { title: 'Build it', steps: [{ text: 'One', status: 'completed' }] }, undefined, 1)
    expect(plan?.title).toBe('Build it')
    expect(plan?.steps).toEqual([{ text: 'One', status: 'completed' }])
  })

  it('ignores an MCP tool named plan that has no steps', () => {
    expect(applyPlanCall(EMPTY_PLAN, 'mcp__calendar__plan', { day: 'monday' }, undefined, 1)).toBeNull()
  })

  it('reads Codex update_plan', () => {
    const plan = applyPlanCall(EMPTY_PLAN, 'update_plan', { explanation: 'Fix the bug', plan: [{ step: 'Find it', status: 'completed' }, { step: 'Fix it', status: 'in_progress' }] }, undefined, 2)
    expect(plan).toEqual({ title: 'Fix the bug', steps: [{ text: 'Find it', status: 'completed' }, { text: 'Fix it', status: 'in_progress' }], updatedAt: 2 })
  })

  it('adds a step on TaskCreate with the id from the result, and updates it by that id', () => {
    const created = applyPlanCall(EMPTY_PLAN, 'TaskCreate', { subject: 'Write docs', activeForm: 'Writing docs' }, { task: { id: 'task-7' } }, 1) as InventoryPlan
    expect(created.steps).toEqual([{ text: 'Write docs', status: 'pending', id: 'task-7', active: 'Writing docs' }])
    const updated = applyPlanCall(created, 'TaskUpdate', { taskId: 'task-7', status: 'completed' }, undefined, 2)
    expect(updated?.steps[0]).toMatchObject({ text: 'Write docs', status: 'completed' })
  })

  it('numbers a TaskCreate without a result id, and finds it by number', () => {
    const one = applyPlanCall(EMPTY_PLAN, 'TaskCreate', { subject: 'A' }, undefined, 1) as InventoryPlan
    const two = applyPlanCall(one, 'TaskCreate', { subject: 'B' }, undefined, 2) as InventoryPlan
    expect(two.steps.map((step) => step.id)).toEqual(['1', '2'])
    expect(applyPlanCall(two, 'TaskUpdate', { taskId: 2, status: 'in_progress' }, undefined, 3)?.steps[1].status).toBe('in_progress')
  })

  it('removes a deleted task and ignores an unknown one', () => {
    const one = applyPlanCall(EMPTY_PLAN, 'TaskCreate', { subject: 'A' }, undefined, 1) as InventoryPlan
    expect(applyPlanCall(one, 'TaskUpdate', { taskId: '1', status: 'deleted' }, undefined, 2)?.steps).toEqual([])
    expect(applyPlanCall(one, 'TaskUpdate', { taskId: '9', status: 'completed' }, undefined, 2)).toBeNull()
  })

  it('never moves the change time backwards', () => {
    const plan = { ...EMPTY_PLAN, updatedAt: 50 }
    expect(applyPlanCall(plan, 'TodoWrite', { todos: [] }, undefined, 0)?.updatedAt).toBe(50)
  })

  it('is null for a tool that is not a plan tool', () => {
    expect(applyPlanCall(EMPTY_PLAN, 'Read', { file_path: '/a' }, undefined, 1)).toBeNull()
  })
})

describe('callSummary', () => {
  it('prefers the query, then other well-known keys', () => {
    expect(callSummary({ limit: 5, query: 'from:boss' })).toBe('from:boss')
    expect(callSummary({ owner: 'acme', repo: 'app' })).toBe('acme')
  })

  it('shows the last part of a path, but a whole URL', () => {
    expect(callSummary({ path: 'C:\\work\\app\\notes.md' })).toBe('notes.md')
    expect(callSummary({ url: 'https://example.com/a/b' })).toBe('https://example.com/a/b')
  })

  it('falls back to any text or number, and is empty for nothing', () => {
    expect(callSummary({ flag: true, count: 3 })).toBe('3')
    expect(callSummary({})).toBe('')
    expect(callSummary('raw')).toBe('')
  })
})

describe('connector calls', () => {
  it('counts calls and failures and names the connector', () => {
    const one = addConnectorCall(undefined, 'claude_ai_Gmail', call('a', 10))
    const two = addConnectorCall(one, 'claude_ai_Gmail', call('b', 5, true))
    expect(two).toMatchObject({ key: 'gmail', name: 'Gmail', count: 2, failed: 1, lastAt: 10 })
    expect(two.calls.map((c) => c.id)).toEqual(['a', 'b'])
  })

  it('keeps only the newest calls but counts them all', () => {
    let entry = addConnectorCall(undefined, 'github', call('0'))
    for (let index = 1; index <= INVENTORY_MAX_CALLS; index += 1) entry = addConnectorCall(entry, 'github', call(String(index)))
    expect(entry.count).toBe(INVENTORY_MAX_CALLS + 1)
    expect(entry.calls).toHaveLength(INVENTORY_MAX_CALLS)
    expect(entry.calls[0].id).toBe('1')
  })

  it('marks a call failed once, when its result says so', () => {
    const entry = addConnectorCall(undefined, 'github', call('a'))
    const failed = failConnectorCall(entry, 'a')
    expect(failed.failed).toBe(1)
    expect(failConnectorCall(failed, 'a')).toBe(failed)
    expect(failConnectorCall(entry, 'missing')).toBe(entry)
  })
})

describe('touchFile', () => {
  it('adds reads, edits and line counts and remembers a create', () => {
    const read = touchFile(undefined, { path: '/a.ts', kind: 'read', at: 1, byHelper: false })
    const made = touchFile(read, { path: '/a.ts', kind: 'create', added: 10, at: 3, byHelper: false })
    const edited = touchFile(made, { path: '/a.ts', kind: 'edit', added: 2, removed: 1, at: 2, byHelper: false })
    expect(edited).toEqual({ path: '/a.ts', reads: 1, edits: 2, created: true, added: 12, removed: 1, lastAt: 3, byHelper: false, viaShell: false, seenByGit: false })
  })

  it('is a helper file only while every touch came from a helper', () => {
    const helper = touchFile(undefined, { path: '/a', kind: 'read', at: 1, byHelper: true })
    expect(helper.byHelper).toBe(true)
    expect(touchFile(helper, { path: '/a', kind: 'read', at: 2, byHelper: false }).byHelper).toBe(false)
  })
})

describe('useSkill', () => {
  it('counts uses and keeps the latest way it was used', () => {
    const once = useSkill(undefined, 'pdf', 'tool', 4)
    expect(useSkill(once, 'pdf', 'command', 2)).toEqual({ name: 'pdf', uses: 2, lastAt: 4, via: 'command' })
  })
})

describe('commands', () => {
  const run = (id: string, failed = false) => ({ id, text: id, description: '', at: 0, failed, byHelper: false })

  it('keeps the newest runs first, counts every run and every failure', () => {
    let summary = EMPTY_COMMANDS
    for (let index = 0; index < 5; index += 1) summary = addCommand(summary, run(String(index), index === 1), 3)
    expect(summary.count).toBe(5)
    expect(summary.failed).toBe(1)
    expect(summary.recent.map((entry) => entry.id)).toEqual(['4', '3', '2'])
  })

  it('marks a run failed once, when its result says so', () => {
    const summary = addCommand(EMPTY_COMMANDS, run('a'))
    const failed = failCommand(summary, 'a')
    expect(failed).toMatchObject({ failed: 1, recent: [{ id: 'a', failed: true }] })
    expect(failCommand(failed, 'a')).toBe(failed)
    expect(failCommand(summary, 'missing')).toBe(summary)
  })

  it('marks a file via shell only while every touch came from a shell command', () => {
    const shell = touchFile(undefined, { path: '/a', kind: 'read', at: 1, byHelper: false, viaShell: true })
    expect(shell.viaShell).toBe(true)
    expect(touchFile(shell, { path: '/a', kind: 'read', at: 2, byHelper: false }).viaShell).toBe(false)
  })
})
