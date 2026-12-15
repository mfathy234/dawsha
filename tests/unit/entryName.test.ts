import { describe, expect, it } from 'vitest'
import { entryNameError, moveError } from '../../src/shared/entryName'

describe('entryNameError', () => {
  it('accepts ordinary names', () => {
    for (const name of ['a.ts', 'my file.md', '.env', '.gitignore', 'ünï.txt', 'a.b.c']) expect(entryNameError(name)).toBeNull()
  })

  it('refuses empty names, dots and path characters', () => {
    for (const name of ['', '.', '..', 'a/b', 'a\\b', 'a:b', 'a*b', 'a?b', 'a"b', 'a<b', 'a>b', 'a|b', 'a\u0001b']) expect(entryNameError(name), name).not.toBeNull()
  })

  it('refuses Windows reserved names, with or without an extension, and trailing dots or spaces', () => {
    for (const name of ['CON', 'nul.txt', 'Com1', 'lpt9.log', 'aux', 'a.', 'a ', ' a', '.git', '.GIT']) expect(entryNameError(name), name).not.toBeNull()
    expect(entryNameError('console.ts')).toBeNull()
    expect(entryNameError('com10.txt')).toBeNull()
  })

  it('refuses a duplicate, ignoring case, but not the entry being renamed', () => {
    expect(entryNameError('A.ts', ['a.ts', 'b.ts'])).toMatch(/already exists/)
    expect(entryNameError('a.ts', ['a.ts', 'b.ts'], 'a.ts')).toBeNull()
    expect(entryNameError('A.ts', ['a.ts'], 'a.ts')).toBeNull()
  })

  it('refuses a name that is too long', () => {
    expect(entryNameError('x'.repeat(256))).not.toBeNull()
    expect(entryNameError('x'.repeat(255))).toBeNull()
  })
})

describe('moveError', () => {
  it('refuses moving onto itself and a folder into itself', () => {
    expect(moveError({ from: 'a', to: 'a' }, 'file')).not.toBeNull()
    expect(moveError({ from: 'src', to: 'src/inner/src' }, 'folder')).toMatch(/itself/)
    expect(moveError({ from: 'src', to: 'srcx/src' }, 'folder')).toBeNull()
    expect(moveError({ from: 'a.ts', to: 'src/a.ts' }, 'file')).toBeNull()
  })
})
