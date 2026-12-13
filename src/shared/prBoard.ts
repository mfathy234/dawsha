import type { PullRequest } from './devops'

export type PrLane = 'Inbox' | 'Replied' | 'Ready'

export function prLane(pr: PullRequest): PrLane | null {
  const requestedChanges = pr.reviewers.some(reviewer => !reviewer.isMe && reviewer.vote === 'requestChanges')
  const needsReply = (pr.unreadSinceMine ?? 0) > 0 && (pr.isMine || pr.reviewers.some(reviewer => reviewer.isMe))
  if (pr.waitingOnMe || (pr.isMine && (pr.pipeline === 'failed' || requestedChanges)) || needsReply) return 'Inbox'
  if (pr.lastCommentByMe || pr.reviewers.some(reviewer => reviewer.isMe && reviewer.vote !== 'waiting')) return 'Replied'
  if (pr.isMine && pr.pipeline !== 'failed' && pr.pipeline !== 'running' && !requestedChanges
    && pr.reviewers.every(reviewer => reviewer.isMe || reviewer.vote === 'approve')) return 'Ready'
  return null
}

export function groupPullRequests<T extends PullRequest>(prs: readonly T[]): Record<PrLane, T[]> {
  const lanes: Record<PrLane, T[]> = { Inbox: [], Replied: [], Ready: [] }
  for (const pr of prs) {
    const lane = prLane(pr)
    if (lane) lanes[lane].push(pr)
  }
  return lanes
}
