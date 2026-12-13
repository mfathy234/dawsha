import { describe, expect, it } from 'vitest'
import { choices, filterPullRequests, filterWorkItems, matchesQuery } from '../../src/shared/boardFilter'
import type { PullRequest, WorkItem } from '../../src/shared/devops'

const pr = (patch: Partial<PullRequest>): PullRequest => ({
  id: 1, title: 'Make retries safe', description: '', url: '', author: 'Alex', isMine: false, branch: 'feature/retry', target: 'main',
  headSha: '', pipeline: 'passed', reviewers: [], waitingOnMe: false, newComments: 0, ...patch
})
const item = (patch: Partial<WorkItem>): WorkItem => ({ id: 1, title: 'Cover retries', state: 'New', description: '', criteria: '', ...patch })

describe('matchesQuery', () => {
  it('matches every word, ignoring case, accents and a leading #', () => {
    expect(matchesQuery('retry SAFE', 4, ['Make retries safe'])).toBe(false)
    expect(matchesQuery('retries SAFE', 4, ['Make retries safe'])).toBe(true)
    expect(matchesQuery('#14', 14, ['x'])).toBe(true)
    expect(matchesQuery('cafe', 1, ['Café menu'])).toBe(true)
    expect(matchesQuery('الباركود', 1, ['المشتريات - الباركود'])).toBe(true)
    expect(matchesQuery('  ', 1, [])).toBe(true)
  })
})

describe('filterPullRequests', () => {
  const prs = [pr({ id: 1, isMine: true, author: 'Me' }), pr({ id: 2, waitingOnMe: true }), pr({ id: 3, author: 'Maya', reviewers: [{ name: 'Me', vote: 'approve', isMe: true }] }), pr({ id: 4, author: 'Maya' })]
  it('keeps mine, review requests, or one author', () => {
    expect(filterPullRequests(prs, { query: '', show: 'all', author: '' }).map(p => p.id)).toEqual([1, 2, 3, 4])
    expect(filterPullRequests(prs, { query: '', show: 'mine', author: '' }).map(p => p.id)).toEqual([1])
    expect(filterPullRequests(prs, { query: '', show: 'review', author: '' }).map(p => p.id)).toEqual([2, 3])
    expect(filterPullRequests(prs, { query: '', show: 'all', author: 'Maya' }).map(p => p.id)).toEqual([3, 4])
    expect(filterPullRequests(prs, { query: 'feature/retry #2', show: 'all', author: '' }).map(p => p.id)).toEqual([2])
  })
})

describe('filterWorkItems', () => {
  const items = [item({ id: 1, mine: true, assignedTo: 'Sam', type: 'Task' }), item({ id: 2, assignedTo: 'Maya', type: 'Bug' }), item({ id: 3, assignedTo: '' })]
  it('filters by me, everyone, unassigned, a person and a type', () => {
    expect(filterWorkItems(items, { query: '', person: 'me', type: '' }).map(i => i.id)).toEqual([1])
    expect(filterWorkItems(items, { query: '', person: 'everyone', type: '' }).map(i => i.id)).toEqual([1, 2, 3])
    expect(filterWorkItems(items, { query: '', person: 'unassigned', type: '' }).map(i => i.id)).toEqual([3])
    expect(filterWorkItems(items, { query: '', person: 'Maya', type: '' }).map(i => i.id)).toEqual([2])
    expect(filterWorkItems(items, { query: '', person: 'everyone', type: 'Bug' }).map(i => i.id)).toEqual([2])
    expect(filterWorkItems(items, { query: 'maya', person: 'everyone', type: '' }).map(i => i.id)).toEqual([2])
  })
  it('lists distinct sorted choices', () => expect(choices(['b', '', undefined, 'a', 'b'])).toEqual(['a', 'b']))
})
