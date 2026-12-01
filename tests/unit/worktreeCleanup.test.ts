import { describe, expect, it } from 'vitest'
import {
  branchOptionLabel,
  candidateDetail,
  cleanupPlan,
  cleanupTitle,
  confirmRemovalBody,
  confirmRemovalTitle,
  confirmRisksBody,
  confirmRisksLabel,
  RISKY_REMOVAL_NOTE,
  SAFE_REMOVAL_NOTE,
  formatAge,
  formatSize,
  leftoverWorktrees,
  parseWorktreeList,
  removeLabel,
  shouldOfferCleanup,
  type CleanupCandidate
} from '../../src/shared/worktreeCleanup'

const candidate = (over: Partial<CleanupCandidate> = {}): CleanupCandidate => ({
  path: 'C:/work/api-preset-abc123',
  branch: 'preset/abc123',
  merged: true,
  sizeBytes: 214 * 1024 * 1024,
  sizeCapped: false,
  createdAt: 0,
  dirtyFiles: 0,
  ignoredFiles: 0,
  ignoredNames: [],
  statusKnown: true,
  locked: false,
  missing: false,
  ahead: 0,
  hasUpstream: true,
  inUse: false,
  ...over
})

const porcelain = (...entries: string[][]): string => entries.map((fields) => `${fields.join('\0')}\0`).join('\0')

describe('parseWorktreeList', () => {
  it('reads paths and branches, null for a detached head', () => {
    const text = porcelain(
      ['worktree C:/work/api', 'HEAD aaa', 'branch refs/heads/main'],
      ['worktree C:/work/api-preset-abc123', 'HEAD bbb', 'branch refs/heads/preset/abc123'],
      ['worktree C:/work/other', 'HEAD ccc', 'detached']
    )
    expect(parseWorktreeList(text)).toEqual([
      { path: 'C:/work/api', branch: 'main', locked: false },
      { path: 'C:/work/api-preset-abc123', branch: 'preset/abc123', locked: false },
      { path: 'C:/work/other', branch: null, locked: false }
    ])
  })

  it('reads the lock, with or without a reason', () => {
    const text = porcelain(
      ['worktree C:/work/api', 'branch refs/heads/main'],
      ['worktree C:/work/a', 'branch refs/heads/a', 'locked'],
      ['worktree C:/work/b', 'branch refs/heads/b', 'locked on a usb stick'],
      ['worktree C:/work/c', 'branch refs/heads/c']
    )
    expect(parseWorktreeList(text).map((tree) => tree.locked)).toEqual([false, true, true, false])
  })
})

describe('leftoverWorktrees', () => {
  const listed = parseWorktreeList(
    porcelain(
      ['worktree C:/work/api', 'branch refs/heads/main'],
      ['worktree C:/work/api-preset-abc123', 'branch refs/heads/preset/abc123'],
      ['worktree C:/work/api-compare-xyz789-a', 'branch refs/heads/compare/xyz789-a'],
      ['worktree C:/work/api-preset-open111', 'branch refs/heads/preset/open111'],
      ['worktree C:/work/my-own-tree', 'branch refs/heads/feature/x'],
      ['worktree C:/work/api-preset-wrong1', 'branch refs/heads/feature/y'],
      ['worktree C:/work/api-preset-detach', 'detached']
    )
  )

  it('keeps only Dawsha worktrees whose session is closed', () => {
    const open = ['c:\\work\\api-preset-open111\\']
    expect(leftoverWorktrees(listed, open).map((tree) => tree.path)).toEqual(['C:/work/api-preset-abc123', 'C:/work/api-compare-xyz789-a'])
  })

  it('never lists the main checkout, even when it looks like a session folder', () => {
    const main = [{ path: 'C:/work/api-preset-abc123', branch: 'preset/abc123', locked: false }]
    expect(leftoverWorktrees(main, [])).toEqual([])
  })
})

describe('cleanupPlan', () => {
  const clean = candidate()
  const dirty = candidate({ path: 'C:/work/api-preset-dirty1', branch: 'preset/dirty1', dirtyFiles: 4, merged: false })
  const busy = candidate({ path: 'C:/work/api-preset-busy1', branch: 'preset/busy1', inUse: true })

  it('forces only risky rows and deletes only merged branches', () => {
    const plan = cleanupPlan([clean, dirty], new Set([clean.path, dirty.path]), true)
    expect(plan.items).toEqual([
      { path: clean.path, branch: clean.branch, force: false, deleteBranch: true },
      { path: dirty.path, branch: dirty.branch, force: true, deleteBranch: false }
    ])
    expect(plan.mergedBranches).toEqual([clean.branch])
    expect(plan.risky).toEqual([dirty])
    expect(plan.folders).toEqual([clean.path, dirty.path])
  })

  it('keeps every branch unless the box is ticked', () => {
    const plan = cleanupPlan([clean], new Set([clean.path]), false)
    expect(plan.items[0].deleteBranch).toBe(false)
    expect(plan.mergedBranches).toEqual([clean.branch])
  })

  it('leaves out unticked rows and rows a session uses, even when ticked', () => {
    expect(cleanupPlan([clean], new Set(), true).items).toEqual([])
    expect(cleanupPlan([busy], new Set([busy.path]), true).items).toEqual([])
  })

  it('never deletes the branch of a detached head', () => {
    const detached = candidate({ branch: '' })
    expect(cleanupPlan([detached], new Set([detached.path]), true).items[0].deleteBranch).toBe(false)
  })
})

describe('copy', () => {
  it('counts worktrees in the button and the title', () => {
    expect(removeLabel(1)).toBe('Remove 1 worktree')
    expect(removeLabel(3)).toBe('Remove 3 worktrees')
    expect(cleanupTitle('api-gateway')).toBe('Clean up worktrees in api-gateway')
    expect(confirmRemovalTitle(3)).toBe('Remove 3 worktrees?')
  })

  it('says the safe removal note word for word, and warns when something is risky', () => {
    const safe = cleanupPlan([candidate()], new Set([candidate().path]), false)
    expect(confirmRemovalBody(safe)).toBe(SAFE_REMOVAL_NOTE)
    expect(SAFE_REMOVAL_NOTE).toContain('The folders are deleted, including ignored files such as .env')
    const risky = candidate({ dirtyFiles: 2, merged: false })
    expect(confirmRemovalBody(cleanupPlan([risky], new Set([risky.path]), false))).toBe(RISKY_REMOVAL_NOTE)
  })

  it('names what a risky removal loses, in the message and on the button', () => {
    const one = candidate({ branch: 'feature/x', dirtyFiles: 2, ahead: 1, merged: false })
    expect(confirmRisksBody([one])).toBe('This work will be lost for good: feature/x (2 uncommitted files, 1 unpushed commit).')
    expect(confirmRisksLabel([one])).toBe('Remove feature/x and lose its work')
    expect(confirmRisksLabel([one, one])).toBe('Remove 2 worktrees and lose their work')
  })

  it('names the merged branches', () => {
    expect(branchOptionLabel(['a', 'b'])).toBe('Also delete the merged branches (a, b)')
    expect(branchOptionLabel([])).toBe('Also delete the merged branches')
  })

  it('formats size and age', () => {
    expect(formatSize(214 * 1024 * 1024)).toBe('214 MB')
    expect(formatSize(1.5 * 1024 * 1024 * 1024)).toBe('1.5 GB')
    expect(formatSize(512)).toBe('512 B')
    expect(formatSize(5 * 1024 * 1024, true)).toBe('5.0 MB+')
    const day = 86_400_000
    expect(formatAge(0, 3 * day + 5)).toBe('3 days')
    expect(formatAge(0, day)).toBe('1 day')
    expect(formatAge(0, 100)).toBe('today')
    expect(formatAge(0, 90 * day)).toBe('3 months')
    expect(candidateDetail(candidate({ createdAt: 0 }), 3 * day)).toBe('214 MB · 3 days')
    expect(candidateDetail(candidate({ missing: true }), 3 * day)).toBe('folder missing')
  })

  it('offers the cleanup above three, and again only for more', () => {
    expect(shouldOfferCleanup(3, 0)).toBe(false)
    expect(shouldOfferCleanup(4, 0)).toBe(true)
    expect(shouldOfferCleanup(4, 4)).toBe(false)
    expect(shouldOfferCleanup(6, 4)).toBe(true)
  })
})
