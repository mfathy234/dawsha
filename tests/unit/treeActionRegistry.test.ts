import { describe, expect, it, vi } from 'vitest'
import { registerTreeAction, registeredTreeActionIds, treeActionsFor, type TreeActionContext } from '../../src/renderer/files/treeActionRegistry'

const ctx: TreeActionContext = { folder: 'proj', prefix: '', projectId: 'p1', open: () => undefined, say: () => undefined }

describe('tree action registry', () => {
  it('lists the actions that apply to a row, lowest order first', () => {
    registerTreeAction({ id: 'test.b', order: 20, appliesTo: () => true, label: (target) => `B ${target.path}`, run: () => undefined })
    registerTreeAction({ id: 'test.a', order: 10, appliesTo: (target) => target.kind === 'folder', label: () => 'A', run: () => undefined })
    registerTreeAction({ id: 'test.c', order: 10, appliesTo: (target) => target.kind === 'file', label: () => 'C', run: () => undefined })
    expect(treeActionsFor({ path: 'src', kind: 'folder' }, ctx).map((action) => action.id).filter((id) => id.startsWith('test.'))).toEqual(['test.a', 'test.b'])
    expect(treeActionsFor({ path: 'a.ts', kind: 'file' }, ctx).map((action) => action.id).filter((id) => id.startsWith('test.'))).toEqual(['test.c', 'test.b'])
    expect(registeredTreeActionIds()).toContain('test.a')
  })

  it('replaces an action registered again under the same id', () => {
    const run = vi.fn()
    registerTreeAction({ id: 'test.same', order: 1, appliesTo: () => true, label: () => 'one', run: () => undefined })
    registerTreeAction({ id: 'test.same', order: 1, appliesTo: () => true, label: () => 'two', run })
    const found = treeActionsFor({ path: 'x', kind: 'file' }, ctx).filter((action) => action.id === 'test.same')
    expect(found).toHaveLength(1)
    expect(found[0].label({ path: 'x', kind: 'file' })).toBe('two')
  })

  it('passes the target and the context to run', async () => {
    const run = vi.fn()
    registerTreeAction({ id: 'test.run', order: 5, appliesTo: () => true, label: () => 'Run', run })
    const [action] = treeActionsFor({ path: 'p', kind: 'folder' }, ctx).filter((entry) => entry.id === 'test.run')
    await action.run({ path: 'p', kind: 'folder' }, ctx)
    expect(run).toHaveBeenCalledWith({ path: 'p', kind: 'folder' }, ctx)
  })
})
