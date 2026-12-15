import { describe, expect, it } from 'vitest'
import { TreeModel } from '../../src/renderer/files/treeModel'
import { treeRowId } from '../../src/renderer/files/treeRowId'

const open = (...folders: string[]) => (path: string): boolean => folders.includes(path)
const paths = (model: TreeModel, isOpen: (path: string) => boolean, visible: ReadonlySet<string> | null = null): string[] => model.rows(isOpen, visible).map((row) => row.node.path)

describe('TreeModel', () => {
  it('lists folders before files, each sorted by name, descending only into open folders', () => {
    const model = new TreeModel()
    model.load(['b.ts', 'a/z.ts', 'a/y.ts', 'c/d/e.ts', 'A.md'], new Map())
    expect(paths(model, open())).toEqual(['a', 'c', 'A.md', 'b.ts'])
    expect(paths(model, open('a', 'c', 'c/d'))).toEqual(['a', 'a/y.ts', 'a/z.ts', 'c', 'c/d', 'c/d/e.ts', 'A.md', 'b.ts'])
  })

  it('gives rows their depth and their place among siblings', () => {
    const model = new TreeModel()
    model.load(['a/x.ts', 'a/y.ts', 'z.ts'], new Map())
    const rows = model.rows(open('a'))
    expect(rows.map((row) => [row.node.path, row.depth, row.index, row.size])).toEqual([['a', 0, 0, 2], ['a/x.ts', 1, 0, 2], ['a/y.ts', 1, 1, 2], ['z.ts', 0, 1, 2]])
  })

  it('keeps every row id unique, including foo.test.ts and foo_test.ts', () => {
    const model = new TreeModel()
    model.load(['src/foo.test.ts', 'src/foo_test.ts', 'src/foo-test.ts', 'src/foo/test.ts'], new Map())
    const ids = model.rows(open('src', 'src/foo')).map((row) => treeRowId(row.node.path))
    expect(new Set(ids).size).toBe(ids.length)
  })

  it('adds a file in sorted place and creates the folders above it', () => {
    const model = new TreeModel()
    model.load(['a.ts', 'm/b.ts'], new Map())
    expect(model.add('m/n/c.ts', 'file')).toBe(true)
    expect(model.add('m/n/c.ts', 'file')).toBe(false)
    expect(model.add('0.ts', 'file')).toBe(true)
    expect(paths(model, open('m', 'm/n'))).toEqual(['m', 'm/n', 'm/n/c.ts', 'm/b.ts', '0.ts', 'a.ts'])
  })

  it('puts a new top level folder among the folders, not at the end', () => {
    const model = new TreeModel()
    model.load(['b/x.ts', 'z/y.ts', 'a.ts'], new Map())
    model.add('c/new.ts', 'file')
    expect(paths(model, open())).toEqual(['b', 'c', 'z', 'a.ts'])
  })

  it('keeps an empty folder', () => {
    const model = new TreeModel()
    model.load(['a.ts'], new Map(), [], ['empty'])
    expect(paths(model, open())).toEqual(['empty', 'a.ts'])
    model.add('docs', 'folder')
    expect(paths(model, open())).toEqual(['docs', 'empty', 'a.ts'])
  })

  it('removes a folder with everything inside it', () => {
    const model = new TreeModel()
    model.load(['a/x.ts', 'a/b/y.ts', 'c.ts'], new Map())
    expect(model.remove('a')).toBe(true)
    expect(model.has('a/b/y.ts')).toBe(false)
    expect(paths(model, open('a'))).toEqual(['c.ts'])
    expect(model.remove('a')).toBe(false)
  })

  it('applies a watcher batch as a patch: added and removed paths, ignored ones only when shown', () => {
    const model = new TreeModel()
    model.load(['a.ts', 'old.ts'], new Map())
    const changed = model.patch([
      { path: 'new.ts', kind: 'file' },
      { path: 'old.ts', kind: null },
      { path: 'out.log', kind: 'file', ignored: true },
      { path: 'a.ts', kind: 'file' }
    ], false)
    expect(changed).toBe(true)
    expect(paths(model, open())).toEqual(['a.ts', 'new.ts'])
    model.patch([{ path: 'out.log', kind: 'file', ignored: true }], true)
    expect(model.get('out.log')?.ignored).toBe(true)
    expect(model.patch([{ path: 'a.ts', kind: 'file' }], false)).toBe(false)
  })

  it('patches a file that became a folder', () => {
    const model = new TreeModel()
    model.load(['x'], new Map())
    model.patch([{ path: 'x', kind: 'folder' }], false)
    expect(model.get('x')?.kind).toBe('folder')
  })

  it('counts changed files per folder and gives deleted files a row', () => {
    const model = new TreeModel()
    model.load(['a/x.ts', 'a/b/y.ts'], new Map([['a/x.ts', 'M']]))
    expect(model.changedIn('a')).toBe(1)
    model.setStatus(new Map([['a/x.ts', 'M'], ['a/b/y.ts', 'M'], ['a/gone.ts', 'D']]))
    expect(model.changedIn('a')).toBe(3)
    expect(model.changedIn('a/b')).toBe(1)
    expect(model.get('a/gone.ts')?.status).toBe('D')
    model.setStatus(new Map())
    expect(model.changedIn('a')).toBe(0)
  })

  it('filters by name keeping the folders above a match, and shows them unfolded', () => {
    const model = new TreeModel()
    model.load(['src/app/main.ts', 'src/app/util.ts', 'docs/readme.md', 'README.md'], new Map())
    const visible = model.visibleFor('main')
    expect(paths(model, open(), visible)).toEqual(['src', 'src/app', 'src/app/main.ts'])
    expect(model.visibleFor('  ')).toBeNull()
    expect(paths(model, open(), model.visibleFor('READ'))).toEqual(['docs', 'docs/readme.md', 'README.md'])
    expect(paths(model, open(), model.visibleFor('zzz'))).toEqual([])
  })

  it('handles thousands of entries', () => {
    const files = Array.from({ length: 20000 }, (_, at) => `d${at % 100}/f${at}.ts`)
    const model = new TreeModel()
    model.load(files, new Map())
    expect(model.rows(open()).length).toBe(100)
    expect(model.size).toBe(20100)
  })
})

describe('TreeModel.move', () => {
  it('moves a file and a folder with its contents, keeping sorted place', () => {
    const model = new TreeModel()
    model.load(['a/x.ts', 'a/b/y.ts', 'c/z.ts'], new Map())
    expect(model.move('a', 'c/a')).toBe(true)
    expect(model.has('a')).toBe(false)
    expect(paths(model, open('c', 'c/a', 'c/a/b'))).toEqual(['c', 'c/a', 'c/a/b', 'c/a/b/y.ts', 'c/a/x.ts', 'c/z.ts'])
    expect(model.move('c/z.ts', 'top.ts')).toBe(true)
    expect(paths(model, open())).toEqual(['c', 'top.ts'])
  })

  it('refuses an unknown source or a taken destination', () => {
    const model = new TreeModel()
    model.load(['a.ts', 'b.ts'], new Map())
    expect(model.move('nope', 'x')).toBe(false)
    expect(model.move('a.ts', 'b.ts')).toBe(false)
  })

  it('does not bring the old path back, and takes the new status from the next refresh', () => {
    const model = new TreeModel()
    model.load(['a.ts'], new Map([['a.ts', 'M']]))
    model.move('a.ts', 'b.ts')
    expect(model.has('a.ts')).toBe(false)
    expect(model.get('b.ts')?.status).toBeNull()
    model.setStatus(new Map([['b.ts', 'A']]))
    expect(model.get('b.ts')?.status).toBe('A')
  })
})
