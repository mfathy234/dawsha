import type { PullRequest } from './devops'

export function pullRequestRank(pr: Pick<PullRequest, 'isMine' | 'pipeline' | 'reviewers' | 'waitingOnMe'>): 3 | 4 | null {
  if (pr.isMine && (pr.pipeline === 'failed' || pr.reviewers.some(reviewer => !reviewer.isMe && reviewer.vote === 'requestChanges'))) return 3
  return pr.waitingOnMe ? 4 : null
}
