import type { PipelineStatus, PullRequest, ReviewerVote } from './devops'
import { joinNames } from './reviewText'

type Reviewer = PullRequest['reviewers'][number]

export const firstName = (name: string): string => name.trim().split(/\s+/)[0] ?? ''

/** Whose turn it is is the one chip on a row, so this decides if it shows: you were asked to review and have not yet. */
export const reviewRequestedOfMe = (pr: Pick<PullRequest, 'waitingOnMe' | 'reviewers'>): boolean =>
  pr.waitingOnMe || pr.reviewers.some(reviewer => reviewer.isMe && reviewer.vote === 'waiting')

const SHORT_VERB: Partial<Record<ReviewerVote, string>> = {
  requestChanges: 'asked for changes',
  approve: 'approved',
  waitingForAuthor: 'is waiting for the author'
}

/** The reviewer sentence as quiet row text: first names only, and your own pending review is left to the chip. */
export function reviewerBrief(reviewers: readonly Reviewer[]): string[] {
  const name = (reviewer: Reviewer): string => reviewer.isMe ? 'You' : firstName(reviewer.name) || 'Someone'
  const parts: string[] = []
  for (const vote of ['requestChanges', 'approve', 'waitingForAuthor'] as const) {
    const who = reviewers.filter(reviewer => reviewer.vote === vote).map(name)
    if (who.length) parts.push(`${joinNames(who)} ${SHORT_VERB[vote]}`)
  }
  const waiting = reviewers.filter(reviewer => reviewer.vote === 'waiting' && !reviewer.isMe).map(name)
  if (waiting.length) parts.push(`waiting on ${joinNames(waiting)}`)
  return parts
}

export type BuildTone = 'ok' | 'bad' | 'needs' | 'quiet'
/** The Board's own wording for a build; other screens keep the shared pipeline labels. */
export const BOARD_BUILD: Record<PipelineStatus, { label: string; tone: BuildTone }> = {
  passed: { label: 'Build passed', tone: 'ok' },
  failed: { label: 'Build failed', tone: 'bad' },
  running: { label: 'Build running', tone: 'needs' },
  unknown: { label: 'No build', tone: 'quiet' }
}

export type WorkTone = 'story' | 'bug' | 'task' | 'other'
export function workTone(type: string | undefined): WorkTone {
  const key = (type ?? '').toLowerCase()
  if (key.includes('bug')) return 'bug'
  if (key.includes('task')) return 'task'
  if (key.includes('story') || key.includes('issue')) return 'story'
  return 'other'
}

/** "Story 412" from "User Story"; "#412" while the type is not known yet. */
export function workShortLabel(type: string | undefined, id: number): string {
  const short = (type ?? '').trim().replace(/^user\s+/i, '')
  return short ? `${short} ${id}` : `#${id}`
}

/** What a story or task says about a pull request that points at it. */
export function linkedPrState(link: { id: number }, pr: Pick<PullRequest, 'pipeline'> | undefined): string {
  if (!pr) return `PR #${link.id}`
  return pr.pipeline === 'failed' ? `PR #${link.id}, build failed` : `PR #${link.id} in review`
}
