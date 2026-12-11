import type { PullRequest } from '../../shared/devops'

const keyOf = (pr: PullRequest): string => `dawsha.devops.reviewed:${pr.url}`

export function markCommentsReviewed(pr: PullRequest): void {
  try { localStorage.setItem(keyOf(pr), String(pr.newComments)) } catch { /* Browsing stays available if local storage is disabled. */ }
}

export function unreadReviewComments(pr: PullRequest): number {
  try {
    const seen = Number(localStorage.getItem(keyOf(pr)))
    return Math.max(0, pr.newComments - (Number.isFinite(seen) ? seen : 0))
  } catch { return pr.newComments }
}
