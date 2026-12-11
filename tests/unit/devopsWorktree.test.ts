import { expect, it, vi } from 'vitest'
import { isOwnBranch, isOwnWorktree, presetWorktreeNames } from '../../src/shared/mergeBack'
import { workItemBranchLabel } from '../../src/shared/devops'
import { deliveryWorktree } from '../../src/main/devops/worktrees'
import type { DevopsProvider } from '../../src/main/devops/provider'
import { git } from '../../src/main/gitCommit'
import { createSessionWorktree } from '../../src/main/sessionWorktree'

vi.mock('../../src/main/gitCommit', () => ({ git: vi.fn() }))
vi.mock('../../src/main/sessionWorktree', () => ({ createSessionWorktree: vi.fn() }))

it('gives item branches a readable label while preserving worktree ownership', () => {
  const label = workItemBranchLabel(19, 'Fix purchase / retry: crédit')
  const names = presetWorktreeNames('C:/repo', 'abcd12', label)
  expect(names).toEqual({ path: 'C:/repo-preset-abcd12', branch: 'preset/item-19-fix-purchase-retry-credit-abcd12' })
  expect(isOwnBranch(names.branch)).toBe(true)
  expect(isOwnWorktree(names.path)).toBe(true)
})

const provider = { getWorkItem: async () => ({ id: 19, title: 'Retry behavior', state: 'Active', description: '', criteria: '' }) } as unknown as DevopsProvider
const ok = (stdout = '') => ({ ok: true, stdout, message: '' })
const fail = { ok: false, stdout: '', message: 'offline' }
const commit = 'a'.repeat(40)
const created = { ok: true, path: 'repo-preset-abcd12', branch: 'preset/item-19-retry-behavior-abcd12' } as const

it('fetches the remote default branch before creating a work item worktree', async () => {
  vi.mocked(git).mockReset().mockResolvedValueOnce(ok('ref: refs/heads/trunk\tHEAD\n'))
    .mockResolvedValueOnce(ok()).mockResolvedValueOnce(ok()).mockResolvedValueOnce(ok(commit))
  vi.mocked(createSessionWorktree).mockReset().mockResolvedValue(created)
  expect(await deliveryWorktree('repo', 'upstream', provider, { item: 19 }, 'abcd12')).toMatchObject({ ok: true })
  expect(git).toHaveBeenNthCalledWith(3, 'repo', expect.arrayContaining([
    'fetch', 'upstream', '+refs/heads/trunk:refs/remotes/upstream/trunk'
  ]), 60_000)
  expect(createSessionWorktree).toHaveBeenCalledWith('repo', 'abcd12', { commit, branchLabel: 'item-19-retry-behavior' })
})

it('warns when using the cached remote HEAD and stops if the ref is missing', async () => {
  vi.mocked(git).mockReset().mockResolvedValueOnce(fail).mockResolvedValueOnce(ok(commit))
  vi.mocked(createSessionWorktree).mockReset().mockResolvedValue(created)
  expect(await deliveryWorktree('repo', 'origin', provider, { item: 19 }, 'abcd12')).toMatchObject({
    ok: true, warning: expect.stringContaining('local copy of the remote default branch')
  })
  expect(git).toHaveBeenNthCalledWith(2, 'repo', ['rev-parse', '--verify', 'refs/remotes/origin/HEAD^{commit}'])
  vi.mocked(git).mockResolvedValue(fail)
  vi.mocked(createSessionWorktree).mockClear()
  expect(await deliveryWorktree('repo', 'origin', provider, { item: 19 }, 'abcd12')).toMatchObject({ ok: false })
  expect(createSessionWorktree).not.toHaveBeenCalled()
})
