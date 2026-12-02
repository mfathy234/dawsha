import { describe, expect, it } from 'vitest'
import type { FileTouch } from '../../src/shared/chatInventory'
import { OUTSIDE_LABEL, OUTSIDE_PATH, buildTouchTree, relativeTo, shortOutside, touchCounts, type TouchNode } from '../../src/shared/inventoryTree'

const touch = (path: string, change: Partial<FileTouch> = {}): FileTouch => ({ path, reads: 1, edits: 0, created: false, added: 0, removed: 0, lastAt: 0, byHelper: false, viaShell: false, seenByGit: false, ...change })

/** The tree as indented lines, so a test reads like the panel. */
const draw = (nodes: TouchNode[], depth = 0): string[] =>
  nodes.flatMap((node) => [`${'  '.repeat(depth)}${node.name}${node.kind === 'folder' ? ` (${node.files})` : ''}`, ...draw(node.children, depth + 1)])

describe('relativeTo', () => {
  it('cuts the folder off a path inside it, ignoring case and slashes on Windows', () => {
    expect(relativeTo('E:\\app', 'e:/App/src/main.ts')).toBe('src/main.ts')
    expect(relativeTo('/home/me/app/', '/home/me/app/a.ts')).toBe('a.ts')
  })

  it('is null outside the folder, also for a folder that only starts the same', () => {
    expect(relativeTo('E:\\app', 'E:\\app2\\a.ts')).toBeNull()
    expect(relativeTo('/home/me/app', '/home/me/App/a.ts')).toBeNull()
  })

  it('keeps a relative path, as Codex logs them', () => {
    expect(relativeTo('E:\\app', './src/a.ts')).toBe('src/a.ts')
  })
})

describe('shortOutside', () => {
  it('shows the home folder as ~', () => {
    expect(shortOutside('C:\\Users\\me\\.claude\\CLAUDE.md', 'C:\\Users\\me')).toBe('~/.claude/CLAUDE.md')
    expect(shortOutside('D:\\other\\a.md', 'C:\\Users\\me')).toBe('D:/other/a.md')
  })
})

describe('buildTouchTree', () => {
  const files = [
    touch('E:\\app\\src\\renderer\\inventory\\panel.ts', { edits: 1, created: true }),
    touch('E:\\app\\src\\main.ts', { edits: 2 }),
    touch('E:\\app\\README.md'),
    touch('C:\\Users\\me\\.claude\\CLAUDE.md')
  ]

  it('builds folders first, folds single-folder chains, and groups outside files last', () => {
    expect(draw(buildTouchTree(files, 'E:\\app', 'all', 'C:\\Users\\me'))).toEqual([
      'src (2)',
      '  renderer/inventory (1)',
      '    panel.ts',
      '  main.ts',
      'README.md',
      `${OUTSIDE_LABEL} (1)`,
      '  ~/.claude (1)',
      '    CLAUDE.md'
    ])
  })

  it('carries each file touch and counts changed files per folder', () => {
    const [src] = buildTouchTree(files, 'E:\\app')
    expect(src.changed).toBe(2)
    expect(src.children[1].touch?.edits).toBe(2)
  })

  it('keeps outside paths apart from inside ones with the same name', () => {
    const tree = buildTouchTree([touch('E:\\app\\a.md'), touch('D:\\a.md')], 'E:\\app')
    expect(tree.map((node) => node.path)).toEqual(['a.md', OUTSIDE_PATH])
    expect(tree[1].children[0].path.startsWith(`${OUTSIDE_PATH}/`)).toBe(true)
  })

  it('filters to changed or read-only files', () => {
    expect(draw(buildTouchTree(files, 'E:\\app', 'changed'))).toEqual(['src (2)', '  renderer/inventory (1)', '    panel.ts', '  main.ts'])
    expect(draw(buildTouchTree(files, 'E:\\app', 'read', 'C:\\Users\\me'))).toEqual(['README.md', `${OUTSIDE_LABEL} (1)`, '  ~/.claude (1)', '    CLAUDE.md'])
  })

  it('counts files for each filter', () => {
    expect(touchCounts(files)).toEqual({ all: 4, changed: 2, read: 2 })
  })
})
