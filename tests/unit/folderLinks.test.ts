import { execFileSync } from 'node:child_process'
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, describe, expect, it } from 'vitest'
import { removeWorktreeFolder } from '../../src/main/compare'
import { detachLinks, scanLinks } from '../../src/main/folderLinks'

const roots: string[] = []
const IDENTITY = ['-c', 'user.name=T', '-c', 'user.email=t@example.invalid', '-c', 'core.autocrlf=false']
const linkType = process.platform === 'win32' ? 'junction' : 'dir'

afterAll(() => {
  for (const root of roots) rmSync(root, { recursive: true, force: true })
})

const git = (cwd: string, ...args: string[]): string => execFileSync('git', [...IDENTITY, ...args], { cwd, encoding: 'utf8' }).trim()

function scratch(): string {
  const root = mkdtempSync(join(tmpdir(), 'dawsha-links-'))
  roots.push(root)
  return root
}

function target(root: string): string {
  const folder = join(root, 'shared')
  mkdirSync(join(folder, 'pkg'), { recursive: true })
  writeFileSync(join(folder, 'pkg', 'index.js'), 'keep me\n')
  return folder
}

const survives = (folder: string): boolean => readFileSync(join(folder, 'pkg', 'index.js'), 'utf8') === 'keep me\n'

describe('detachLinks', () => {
  it('unlinks junctions at any depth and leaves their targets alone', async () => {
    const root = scratch()
    const shared = target(root)
    const tree = join(root, 'tree')
    mkdirSync(join(tree, 'packages', 'a', 'deep'), { recursive: true })
    symlinkSync(shared, join(tree, 'node_modules'), linkType)
    symlinkSync(shared, join(tree, 'packages', 'a', 'deep', 'node_modules'), linkType)
    expect((await scanLinks(tree)).links).toHaveLength(2)
    expect(await detachLinks(tree)).toBeNull()
    expect((await scanLinks(tree)).links).toEqual([])
    expect(existsSync(join(tree, 'node_modules'))).toBe(false)
    expect(survives(shared)).toBe(true)
  })

  it('has nothing to do for a folder without links', async () => {
    const root = scratch()
    const tree = join(root, 'tree')
    mkdirSync(tree)
    expect(await detachLinks(tree)).toBeNull()
  })
})

describe('removeWorktreeFolder', () => {
  function fixture(): { repo: string; tree: string; shared: string } {
    const root = scratch()
    const repo = join(root, 'repo')
    mkdirSync(repo)
    git(repo, 'init', '-q', '-b', 'main')
    writeFileSync(join(repo, 'a.txt'), 'one\n')
    git(repo, 'add', '.')
    git(repo, 'commit', '-q', '-m', 'first')
    const tree = join(root, 'repo-wt')
    git(repo, 'worktree', 'add', '-q', '-b', 'feature/x', tree, 'HEAD')
    return { repo, tree, shared: target(root) }
  }

  it('keeps a junction target when the junction is deep in the tree', async () => {
    const { repo, tree, shared } = fixture()
    mkdirSync(join(tree, 'apps', 'web', 'src'), { recursive: true })
    symlinkSync(shared, join(tree, 'apps', 'web', 'src', 'node_modules'), linkType)
    expect(await removeWorktreeFolder(repo, tree, true)).toBeNull()
    expect(existsSync(tree)).toBe(false)
    expect(survives(shared)).toBe(true)
  })

  it('keeps a top-level node_modules junction target even when the removal is forced over changes', async () => {
    const { repo, tree, shared } = fixture()
    symlinkSync(shared, join(tree, 'node_modules'), linkType)
    writeFileSync(join(tree, 'draft.txt'), 'x\n')
    expect(await removeWorktreeFolder(repo, tree, true)).toBeNull()
    expect(existsSync(tree)).toBe(false)
    expect(survives(shared)).toBe(true)
  })
})

describe('removeWorktreeFolder with a link as the root', () => {
  it('refuses a junction root and changes nothing in its target, nor the junction inside it', async () => {
    const root = scratch()
    const repo = join(root, 'repo')
    mkdirSync(repo)
    git(repo, 'init', '-q', '-b', 'main')
    const outside = target(root)
    const inner = join(root, 'inner')
    mkdirSync(inner)
    writeFileSync(join(inner, 'x.txt'), 'inner\n')
    symlinkSync(inner, join(outside, 'inner-link'), linkType)
    const rootLink = join(root, 'repo-wt')
    symlinkSync(outside, rootLink, linkType)
    const result = await removeWorktreeFolder(repo, rootLink, true)
    expect(result).toMatch(/left alone/)
    expect(lstatSync(rootLink).isSymbolicLink()).toBe(true)
    expect(survives(outside)).toBe(true)
    expect(lstatSync(join(outside, 'inner-link')).isSymbolicLink()).toBe(true)
    expect(readFileSync(join(inner, 'x.txt'), 'utf8')).toBe('inner\n')
  })

  it('refuses a plain file', async () => {
    const root = scratch()
    const repo = join(root, 'repo')
    mkdirSync(repo)
    git(repo, 'init', '-q', '-b', 'main')
    writeFileSync(join(root, 'file'), 'x')
    expect(await removeWorktreeFolder(repo, join(root, 'file'), true)).toMatch(/left alone/)
    expect(existsSync(join(root, 'file'))).toBe(true)
  })
})
