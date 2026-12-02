import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, describe, expect, it } from 'vitest'
import type { CleanupCandidate } from '../../src/shared/worktreeCleanup'
import { isRisky, isSafe } from '../../src/shared/worktreeHealth'
import { listCleanup, runCleanup } from '../../src/main/worktreeCleanup'

const roots: string[] = []
const IDENTITY = ['-c', 'user.name=T', '-c', 'user.email=t@example.invalid', '-c', 'core.autocrlf=false']
const linkType = process.platform === 'win32' ? 'junction' : 'dir'

afterAll(() => {
  for (const root of roots) rmSync(root, { recursive: true, force: true })
})

const git = (cwd: string, ...args: string[]): string => execFileSync('git', [...IDENTITY, ...args], { cwd, encoding: 'utf8' }).trim()

function commitFile(cwd: string, name: string, text: string): void {
  writeFileSync(join(cwd, name), text)
  git(cwd, 'add', '.')
  git(cwd, 'commit', '-q', '-m', `add ${name}`)
}

interface Fixture {
  root: string
  repo: string
  tree: (name: string) => string
  shared: string
}

function fixture(): Fixture {
  const root = mkdtempSync(join(tmpdir(), 'dawsha-health-'))
  roots.push(root)
  const origin = join(root, 'origin.git')
  const repo = join(root, 'repo')
  mkdirSync(origin)
  mkdirSync(repo)
  git(origin, 'init', '-q', '--bare', '-b', 'main')
  git(repo, 'init', '-q', '-b', 'main')
  writeFileSync(join(repo, '.gitignore'), 'node_modules\n')
  commitFile(repo, 'a.txt', 'one\n')
  git(repo, 'remote', 'add', 'origin', origin)
  git(repo, 'push', '-q', '-u', 'origin', 'main')
  git(repo, 'remote', 'set-head', 'origin', 'main')
  const shared = join(root, 'shared')
  mkdirSync(join(shared, 'pkg'), { recursive: true })
  writeFileSync(join(shared, 'pkg', 'index.js'), 'keep me\n')
  return { root, repo, shared, tree: (name) => join(root, `repo-${name}`) }
}

const add = (f: Fixture, name: string): string => {
  git(f.repo, 'worktree', 'add', '-q', '-b', `feature/${name}`, f.tree(name), 'HEAD')
  return f.tree(name)
}

async function listed(f: Fixture, openPaths: string[] = [], options: unknown = undefined): Promise<Map<string, CleanupCandidate>> {
  const result = await listCleanup(f.repo, openPaths, options)
  if (!result.ok) throw new Error(result.error)
  return new Map(result.candidates.map((candidate) => [candidate.branch, candidate]))
}

describe('listCleanup', () => {
  it('classifies merged, dirty, never pushed, pushed and rebase-merged worktrees', async () => {
    const f = fixture()
    add(f, 'merged')
    const dirty = add(f, 'dirty')
    writeFileSync(join(dirty, 'draft.txt'), 'x\n')
    const unpushed = add(f, 'unpushed')
    commitFile(unpushed, 'work.txt', 'work\n')
    const pushed = add(f, 'pushed')
    commitFile(pushed, 'pushed.txt', 'pushed\n')
    git(pushed, 'push', '-q', '-u', 'origin', 'feature/pushed')
    const rebased = add(f, 'rebased')
    commitFile(rebased, 'same.txt', 'same\n')
    // main moves first, so the cherry-pick gets a new parent and a new sha every time, as a real rebase merge does.
    // Without it a cherry-pick in the same second as the commit made the same sha, and the test passed only then.
    commitFile(f.repo, 'other.txt', 'other\n')
    git(f.repo, 'cherry-pick', 'feature/rebased')
    expect(git(f.repo, 'rev-parse', 'HEAD')).not.toBe(git(rebased, 'rev-parse', 'HEAD'))
    git(f.repo, 'push', '-q', 'origin', 'main')

    const found = await listed(f)
    expect([...found.keys()].sort()).toEqual(['feature/dirty', 'feature/merged', 'feature/pushed', 'feature/rebased', 'feature/unpushed'])
    expect(isSafe(found.get('feature/merged') as CleanupCandidate)).toBe(true)
    expect(found.get('feature/merged')?.merged).toBe(true)
    expect(found.get('feature/dirty')).toMatchObject({ merged: true, dirtyFiles: 1 })
    expect(isRisky(found.get('feature/dirty') as CleanupCandidate)).toBe(true)
    expect(found.get('feature/unpushed')).toMatchObject({ merged: false, ahead: 1, hasUpstream: false })
    expect(isRisky(found.get('feature/unpushed') as CleanupCandidate)).toBe(true)
    expect(found.get('feature/pushed')).toMatchObject({ merged: false, ahead: 0, hasUpstream: true })
    const pushedRow = found.get('feature/pushed') as CleanupCandidate
    expect(isSafe(pushedRow) || isRisky(pushedRow)).toBe(false)
    expect(found.get('feature/rebased')).toMatchObject({ merged: true, ahead: 0 })
    expect(isSafe(found.get('feature/rebased') as CleanupCandidate)).toBe(true)
  })

  it('marks a worktree a session uses, matching by real path, a missing folder and a lock', async () => {
    const f = fixture()
    const busy = add(f, 'busy')
    const gone = add(f, 'gone')
    const locked = add(f, 'locked')
    git(f.repo, 'worktree', 'lock', locked)
    rmSync(gone, { recursive: true, force: true })
    // A session's folder as the pane reports it: a trailing separator, and backslashes on Windows only.
    const open = process.platform === 'win32' ? `${busy}/`.replace(/\//g, '\\') : `${busy}/`
    const found = await listed(f, [open])
    expect(found.get('feature/busy')?.inUse).toBe(true)
    expect(found.get('feature/gone')).toMatchObject({ missing: true, inUse: false })
    expect(isSafe(found.get('feature/gone') as CleanupCandidate)).toBe(true)
    expect(found.get('feature/locked')?.locked).toBe(true)
    expect(isSafe(found.get('feature/locked') as CleanupCandidate)).toBe(false)
  })

  it('counts a branch as merged when a merged pull request ends on its head commit', async () => {
    const f = fixture()
    const squashed = add(f, 'squashed')
    commitFile(squashed, 'big.txt', 'big\n')
    const sha = git(squashed, 'rev-parse', 'HEAD')
    const without = await listed(f)
    expect(without.get('feature/squashed')).toMatchObject({ merged: false, ahead: 1 })
    const withHint = await listed(f, [], { mergedHeads: { 'feature/squashed': sha } })
    expect(withHint.get('feature/squashed')).toMatchObject({ merged: true, ahead: 0 })
    expect(isSafe(withHint.get('feature/squashed') as CleanupCandidate)).toBe(true)
  })

  it('measures against the local main when there is no remote', async () => {
    const root = mkdtempSync(join(tmpdir(), 'dawsha-health-'))
    roots.push(root)
    const repo = join(root, 'repo')
    mkdirSync(repo)
    git(repo, 'init', '-q', '-b', 'main')
    commitFile(repo, 'a.txt', 'one\n')
    git(repo, 'worktree', 'add', '-q', '-b', 'feature/x', join(root, 'repo-x'), 'HEAD')
    const result = await listCleanup(repo, [])
    expect(result.ok && result.candidates[0]).toMatchObject({ branch: 'feature/x', merged: true, ahead: 0, hasUpstream: false })
  })

  it('does not fetch unless asked', async () => {
    const f = fixture()
    const result = await listCleanup(f.repo, [])
    expect(result).toMatchObject({ ok: true, fetchError: null })
    const refreshed = await listCleanup(f.repo, [], { refresh: true })
    expect(refreshed).toMatchObject({ ok: true, fetchError: null })
  })
})

describe('a project reached through a symlinked folder', () => {
  it('matches a missing worktree and a session folder by real path, as /var and /private/var do on macOS', async () => {
    const f = fixture()
    const gone = add(f, 'gone')
    const busy = add(f, 'busy')
    const alias = join(f.root, 'alias')
    symlinkSync(f.root, alias, linkType)
    const viaAlias = (path: string): string => join(alias, path.slice(f.root.length))
    rmSync(gone, { recursive: true, force: true })
    const found = await listed(f, [viaAlias(busy)])
    expect(found.get('feature/busy')?.inUse).toBe(true)
    const result = await runCleanup({ repo: f.repo, openPaths: [], items: [{ path: viaAlias(gone), branch: 'feature/gone', force: false, deleteBranch: false }] })
    expect(result).toMatchObject({ ok: true, removed: [viaAlias(gone)], failed: [] })
    expect(git(f.repo, 'worktree', 'list', '--porcelain')).not.toContain('repo-gone')
  })
})

describe('runCleanup', () => {
  const request = (f: Fixture, items: Array<{ path: string; branch: string; force?: boolean; deleteBranch?: boolean }>, openPaths: string[] = []) => ({
    repo: f.repo,
    openPaths,
    items: items.map((item) => ({ force: false, deleteBranch: false, ...item }))
  })

  it('removes a merged worktree whose node_modules is a junction and leaves the junction target alone', async () => {
    const f = fixture()
    const tree = add(f, 'linked')
    symlinkSync(f.shared, join(tree, 'node_modules'), linkType)
    mkdirSync(join(tree, 'packages', 'web'), { recursive: true })
    symlinkSync(f.shared, join(tree, 'packages', 'web', 'node_modules'), linkType)
    const result = await runCleanup(request(f, [{ path: tree, branch: 'feature/linked', deleteBranch: true }]))
    expect(result).toEqual({ ok: true, removed: [tree], branchesDeleted: ['feature/linked'], failed: [] })
    expect(existsSync(tree)).toBe(false)
    expect(readFileSync(join(f.shared, 'pkg', 'index.js'), 'utf8')).toBe('keep me\n')
    expect(git(f.repo, 'branch', '--format=%(refname:short)')).not.toContain('feature/linked')
  })

  it('keeps a worktree a session uses, even when it is asked for', async () => {
    const f = fixture()
    const tree = add(f, 'busy')
    const result = await runCleanup(request(f, [{ path: tree, branch: 'feature/busy' }], [tree]))
    expect(result).toMatchObject({ ok: true, removed: [], failed: [{ path: tree }] })
    expect(existsSync(tree)).toBe(true)
  })

  it('lists ignored local data such as .env as risky, not the usual build folders, and keeps it unless forced', async () => {
    const f = fixture()
    const tree = add(f, 'envful')
    const plain = add(f, 'plain')
    for (const folder of [tree, plain]) {
      mkdirSync(join(folder, 'node_modules'), { recursive: true })
      writeFileSync(join(folder, 'node_modules', 'a.js'), 'x\n')
    }
    writeFileSync(join(f.root, 'exclude'), '.env\n')
    git(tree, 'config', 'core.excludesFile', join(f.root, 'exclude'))
    writeFileSync(join(tree, '.env'), 'SECRET=1\n')
    const found = await listed(f)
    expect(found.get('feature/plain')).toMatchObject({ ignoredFiles: 0 })
    const envful = found.get('feature/envful') as CleanupCandidate
    expect(envful.ignoredFiles).toBe(1)
    expect(envful.ignoredNames).toEqual(['.env'])
    expect(isRisky(envful)).toBe(true)
    expect(isSafe(envful)).toBe(false)
    const refused = await runCleanup(request(f, [{ path: tree, branch: 'feature/envful' }]))
    expect(refused).toMatchObject({ ok: true, removed: [], failed: [{ path: tree }] })
    expect(existsSync(join(tree, '.env'))).toBe(true)
  })

  it('keeps a risky worktree unless the item forces it, and keeps its branch', async () => {
    const f = fixture()
    const tree = add(f, 'dirty')
    writeFileSync(join(tree, 'draft.txt'), 'x\n')
    const refused = await runCleanup(request(f, [{ path: tree, branch: 'feature/dirty' }]))
    expect(refused).toMatchObject({ ok: true, removed: [], failed: [{ path: tree }] })
    expect(existsSync(join(tree, 'draft.txt'))).toBe(true)
    const forced = await runCleanup(request(f, [{ path: tree, branch: 'feature/dirty', force: true }]))
    expect(forced).toMatchObject({ ok: true, removed: [tree], failed: [] })
    expect(git(f.repo, 'branch', '--format=%(refname:short)')).toContain('feature/dirty')
  })

  it('never deletes the branch of an unmerged worktree', async () => {
    const f = fixture()
    const tree = add(f, 'work')
    commitFile(tree, 'w.txt', 'w\n')
    const result = await runCleanup(request(f, [{ path: tree, branch: 'feature/work', force: true, deleteBranch: true }]))
    expect(result).toMatchObject({ ok: true, removed: [tree], branchesDeleted: [] })
    expect(git(f.repo, 'branch', '--format=%(refname:short)')).toContain('feature/work')
  })

  it('forgets a worktree whose folder is gone and removes a locked one', async () => {
    const f = fixture()
    const gone = add(f, 'gone')
    const locked = add(f, 'locked')
    git(f.repo, 'worktree', 'lock', locked)
    rmSync(gone, { recursive: true, force: true })
    const result = await runCleanup(request(f, [{ path: gone, branch: 'feature/gone' }, { path: locked, branch: 'feature/locked', force: true }]))
    expect(result).toMatchObject({ ok: true, removed: [gone, locked], failed: [] })
    expect(git(f.repo, 'worktree', 'list', '--porcelain')).not.toContain('repo-gone')
    expect(existsSync(locked)).toBe(false)
  })

  it('refuses the main checkout and anything git does not list', async () => {
    const f = fixture()
    const result = await runCleanup(request(f, [{ path: f.repo, branch: 'main', force: true }, { path: join(f.root, 'elsewhere'), branch: '' }]))
    expect(result).toMatchObject({ ok: true, removed: [], failed: [{ path: f.repo }, { path: join(f.root, 'elsewhere') }] })
    expect(existsSync(join(f.repo, 'a.txt'))).toBe(true)
  })

  it('needs at least one valid item', async () => {
    const f = fixture()
    expect(await runCleanup({ repo: f.repo, items: [] })).toEqual({ ok: false, error: 'Choose at least one worktree to remove.' })
    expect(await runCleanup(null)).toEqual({ ok: false, error: 'Choose at least one worktree to remove.' })
  })
})
