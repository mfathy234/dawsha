import { expect, it } from 'vitest'
import { pullRequestRank } from '../../src/shared/briefQueue'

it('prioritizes failed and changes-requested PRs before mine to review', () => {
  expect(pullRequestRank({ pipeline: 'failed', reviewers: [], waitingOnMe: true })).toBe(3)
  expect(pullRequestRank({ pipeline: 'passed', reviewers: [{ name: 'Sam', vote: 'requestChanges' }], waitingOnMe: false })).toBe(3)
  expect(pullRequestRank({ pipeline: 'passed', reviewers: [], waitingOnMe: true })).toBe(4)
  expect(pullRequestRank({ pipeline: 'running', reviewers: [], waitingOnMe: false })).toBeNull()
})
