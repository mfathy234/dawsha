import { describe, expect, it } from 'vitest'
import { treeRowId } from '../../src/renderer/files/treeRowId'

describe('treeRowId', () => {
  it('gives different ids to paths that only differ in punctuation', () => {
    const paths = ['src/foo.test.ts', 'src/foo_test.ts', 'src/foo-test.ts', 'src/foo/test.ts', 'src/foo test.ts', 'src/foo.test_ts']
    expect(new Set(paths.map(treeRowId)).size).toBe(paths.length)
  })

  it('uses only characters that are safe in an id and in an attribute selector', () => {
    expect(treeRowId('a b/ü.ts "x"')).toMatch(/^files-row-[A-Za-z0-9_-]+$/)
  })

  it('stays the same for the same path', () => {
    expect(treeRowId('src/a.ts')).toBe(treeRowId('src/a.ts'))
  })

  it('keeps plain names readable', () => {
    expect(treeRowId('readme')).toBe('files-row-readme')
  })
})
