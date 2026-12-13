import { describe, expect, it } from 'vitest'
import type { PullRequest } from '../../src/shared/devops'
import { groupPullRequests, prLane } from '../../src/shared/prBoard'

const pr = (patch: Partial<PullRequest> = {}): PullRequest => ({ id: 1, title: 'PR', url: '', description: '', author: 'Sam', isMine: false,
  branch: 'topic', target: 'main', headSha: '', pipeline: 'unknown', reviewers: [], waitingOnMe: false, newComments: 0, ...patch })

describe('PR board lanes', () => {
  it('puts a requested review in Inbox even without other activity', () => {
    expect(prLane(pr({ waitingOnMe: true }))).toBe('Inbox')
  })

  it('puts my failed pipeline and requested changes in Inbox', () => {
    expect(prLane(pr({ isMine: true, pipeline: 'failed' }))).toBe('Inbox')
    expect(prLane(pr({ isMine: true, reviewers: [{ name: 'Maya', vote: 'requestChanges' }] }))).toBe('Inbox')
  })

  it('puts new comments on PRs I authored or review in Inbox', () => {
    expect(prLane(pr({ isMine: true, unreadSinceMine: 2 }))).toBe('Inbox')
    expect(prLane(pr({ reviewers: [{ name: 'Sam', vote: 'approve', isMe: true }], unreadSinceMine: 1 }))).toBe('Inbox')
    expect(prLane(pr({ reviewers: [{ name: 'Sam', vote: 'approve', isMe: true }], unreadSinceMine: 0 }))).toBe('Replied')
  })

  it('puts answered PRs in Replied and approved healthy authored PRs in Ready', () => {
    expect(prLane(pr({ lastCommentByMe: true }))).toBe('Replied')
    expect(prLane(pr({ isMine: true, pipeline: 'passed', reviewers: [{ name: 'Maya', vote: 'approve' }] }))).toBe('Ready')
    expect(prLane(pr({ isMine: true, pipeline: 'unknown' }))).toBe('Ready')
  })

  it('does not show unrelated or still-running work', () => {
    expect(prLane(pr())).toBeNull()
    expect(prLane(pr({ isMine: true, pipeline: 'running' }))).toBeNull()
  })

  it('groups visible PRs in stable input order and excludes unrelated PRs', () => {
    const inbox = pr({ id: 1, waitingOnMe: true })
    const ready = pr({ id: 2, isMine: true, pipeline: 'passed' })
    const replied = pr({ id: 3, lastCommentByMe: true })
    expect(groupPullRequests([inbox, ready, replied])).toEqual({ Inbox: [inbox], Replied: [replied], Ready: [ready] })
  })
})
