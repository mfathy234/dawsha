import { describe, expect, it, vi } from 'vitest'
import { deletePrompt, emitPathsMoved, onPathsMoved } from '../../src/renderer/files/treeAction'

describe('deletePrompt', () => {
  it('names one item in the title and on the button', () => {
    const prompt = deletePrompt([{ path: 'src/foo.ts', kind: 'file' }], [], 'Recycle Bin')
    expect(prompt.title).toBe('Delete foo.ts?')
    expect(prompt.confirmLabel).toBe('Delete foo.ts')
    expect(prompt.body).toContain('src/foo.ts')
    expect(prompt.body).toContain('Recycle Bin')
  })

  it('counts several items and lists the first names', () => {
    const targets = ['a.ts', 'b.ts', 'c.ts', 'd.ts', 'e.ts', 'f.ts', 'g.ts'].map((path) => ({ path, kind: 'file' as const }))
    const prompt = deletePrompt(targets, [], 'Trash')
    expect(prompt.title).toBe('Delete 7 items?')
    expect(prompt.confirmLabel).toBe('Delete 7 items')
    expect(prompt.body).toContain('a.ts, b.ts, c.ts, d.ts, e.ts and 2 more')
  })

  it('warns about folders and unsaved files', () => {
    const prompt = deletePrompt([{ path: 'src', kind: 'folder' }], ['src/a.ts'], 'Trash')
    expect(prompt.body).toContain('everything inside')
    expect(prompt.body).toContain('Unsaved changes will be discarded in:\nsrc/a.ts')
  })
})

describe('onPathsMoved', () => {
  it('tells every listener about moves until it stops listening', () => {
    const first = vi.fn()
    const second = vi.fn()
    const stop = onPathsMoved(first)
    onPathsMoved(second)
    const moves = [{ from: 'a.ts', to: 'b.ts', kind: 'file' as const }]
    emitPathsMoved(moves)
    stop()
    emitPathsMoved(moves)
    expect(first).toHaveBeenCalledTimes(1)
    expect(second).toHaveBeenCalledTimes(2)
    emitPathsMoved([])
    expect(second).toHaveBeenCalledTimes(2)
  })
})
