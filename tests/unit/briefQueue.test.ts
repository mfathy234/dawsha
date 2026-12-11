import { expect, it } from 'vitest'
import { pullRequestRank } from '../../src/shared/briefQueue'

it('prioritizes failed and changes-requested PRs before mine to review', () => {
  expect(pullRequestRank({ isMine: false, pipeline: 'failed', reviewers: [{ name: 'Sam', vote: 'requestChanges' }], waitingOnMe: true })).toBe(4)
  expect(pullRequestRank({ isMine: false, pipeline: 'failed', reviewers: [], waitingOnMe: false })).toBeNull()
  expect(pullRequestRank({ isMine: true, pipeline: 'failed', reviewers: [], waitingOnMe: false })).toBe(3)
  expect(pullRequestRank({ isMine: true, pipeline: 'passed', reviewers: [{ name: 'Sam', vote: 'requestChanges' }], waitingOnMe: false })).toBe(3)
  expect(pullRequestRank({ isMine: true, pipeline: 'passed', reviewers: [{ name: 'Sam', vote: 'requestChanges', isMe: true }], waitingOnMe: false })).toBeNull()
  expect(pullRequestRank({ isMine: true, pipeline: 'running', reviewers: [], waitingOnMe: false })).toBeNull()
})
