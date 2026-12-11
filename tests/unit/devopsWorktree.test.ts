import { expect, it } from 'vitest'
import { isOwnBranch, isOwnWorktree, presetWorktreeNames } from '../../src/shared/mergeBack'
import { workItemBranchLabel } from '../../src/shared/devops'

it('gives item branches a readable label while preserving worktree ownership', () => {
  const label = workItemBranchLabel(19, 'Fix purchase / retry: crédit')
  const names = presetWorktreeNames('C:/repo', 'abcd12', label)
  expect(names).toEqual({ path: 'C:/repo-preset-abcd12', branch: 'preset/item-19-fix-purchase-retry-credit-abcd12' })
  expect(isOwnBranch(names.branch)).toBe(true)
  expect(isOwnWorktree(names.path)).toBe(true)
})
