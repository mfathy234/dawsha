import { describe, expect, it } from 'vitest'
import { choices, filterPullRequests, filterWorkItems, matchesQuery, readItemFilter, readPrFilter } from '../../src/shared/boardFilter'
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

describe('linked ids in a search', () => {
  it('match exactly, so 5 does not find a story linked to #15', () => {
    const items = [item({ id: 100, pullRequests: [{ id: 15 }] }), item({ id: 101, pullRequests: [{ id: 5 }] })]
    const all = { person: 'everyone', type: '', project: '' }
    expect(filterWorkItems(items, { ...all, query: '5' }).map(i => i.id)).toEqual([101])
    expect(filterWorkItems(items, { ...all, query: '#15' }).map(i => i.id)).toEqual([100])
    const prs = [pr({ id: 7, workItems: [{ id: 12 }] }), pr({ id: 8, workItems: [{ id: 1 }] })]
    expect(filterPullRequests(prs, { query: '1', show: 'all', author: '', project: '', build: '' }).map(p => p.id)).toEqual([8])
  })
})

describe('filterPullRequests', () => {
  const prs = [pr({ id: 1, isMine: true, author: 'Me' }), pr({ id: 2, waitingOnMe: true }), pr({ id: 3, author: 'Maya', reviewers: [{ name: 'Me', vote: 'approve', isMe: true }] }), pr({ id: 4, author: 'Maya' })]
  it('keeps mine, review requests, or one author', () => {
    expect(filterPullRequests(prs, { query: '', show: 'all', author: '', project: '', build: '' }).map(p => p.id)).toEqual([1, 2, 3, 4])
    expect(filterPullRequests(prs, { query: '', show: 'mine', author: '', project: '', build: '' }).map(p => p.id)).toEqual([1])
    expect(filterPullRequests(prs, { query: '', show: 'review', author: '', project: '', build: '' }).map(p => p.id)).toEqual([2, 3])
    expect(filterPullRequests(prs, { query: '', show: 'all', author: 'Maya', project: '', build: '' }).map(p => p.id)).toEqual([3, 4])
    expect(filterPullRequests(prs, { query: 'feature/retry #2', show: 'all', author: '', project: '', build: '' }).map(p => p.id)).toEqual([2])
  })
})

describe('filterWorkItems', () => {
  const items = [item({ id: 1, mine: true, assignedTo: 'Sam', type: 'Task' }), item({ id: 2, assignedTo: 'Maya', type: 'Bug' }), item({ id: 3, assignedTo: '' })]
  it('filters by me, everyone, unassigned, a person and a type', () => {
    expect(filterWorkItems(items, { query: '', person: 'me', type: '', project: '' }).map(i => i.id)).toEqual([1])
    expect(filterWorkItems(items, { query: '', person: 'everyone', type: '', project: '' }).map(i => i.id)).toEqual([1, 2, 3])
    expect(filterWorkItems(items, { query: '', person: 'unassigned', type: '', project: '' }).map(i => i.id)).toEqual([3])
    expect(filterWorkItems(items, { query: '', person: 'Maya', type: '', project: '' }).map(i => i.id)).toEqual([2])
    expect(filterWorkItems(items, { query: '', person: 'everyone', type: 'Bug', project: '' }).map(i => i.id)).toEqual([2])
    expect(filterWorkItems(items, { query: 'maya', person: 'everyone', type: '', project: '' }).map(i => i.id)).toEqual([2])
  })
  it('lists distinct sorted choices', () => expect(choices(['b', '', undefined, 'a', 'b'])).toEqual(['a', 'b']))
})

describe('project filter', () => {
  it('keeps only pull requests from the chosen project', () => {
    const prs = [{ ...pr({ id: 1 }), projectId: 'a' }, { ...pr({ id: 2 }), projectId: 'b' }]
    const byProject = (p: { projectId: string }): string => p.projectId
    expect(filterPullRequests(prs, { query: '', show: 'all', author: '', project: 'b', build: '' }, () => '', byProject).map(p => p.id)).toEqual([2])
    expect(filterPullRequests(prs, { query: '', show: 'all', author: '', project: '', build: '' }, () => '', byProject).map(p => p.id)).toEqual([1, 2])
  })
  it('keeps only stories and tasks from the chosen project', () => {
    const items = [{ ...item({ id: 1 }), projectId: 'a' }, { ...item({ id: 2 }), projectId: 'b' }]
    const byProject = (i: { projectId: string }): string => i.projectId
    expect(filterWorkItems(items, { query: '', person: 'everyone', type: '', project: 'a' }, byProject).map(i => i.id)).toEqual([1])
    expect(filterWorkItems(items, { query: '', person: 'everyone', type: '', project: '' }, byProject).map(i => i.id)).toEqual([1, 2])
  })
})

describe('the build filter', () => {
  const prs = [pr({ id: 1, pipeline: 'passed' }), pr({ id: 2, pipeline: 'failed' }), pr({ id: 3, pipeline: 'unknown' })]
  const any = { query: '', show: 'all' as const, author: '', project: '', build: '' as const }
  it('keeps one build state, and any build when empty', () => {
    expect(filterPullRequests(prs, any).map(p => p.id)).toEqual([1, 2, 3])
    expect(filterPullRequests(prs, { ...any, build: 'failed' }).map(p => p.id)).toEqual([2])
    expect(filterPullRequests(prs, { ...any, build: 'unknown' }).map(p => p.id)).toEqual([3])
  })
})

describe('saved filters', () => {
  it('fill in what an older version never saved', () => {
    expect(readPrFilter({ show: 'review', author: 'Maya', project: 'p1' })).toEqual({ query: '', show: 'review', author: 'Maya', project: 'p1', build: '' })
  })
  it('drop values that no longer fit', () => {
    expect(readPrFilter({ show: 'nobody', build: 'exploded', author: 7 })).toEqual({ query: '', show: 'all', author: '', project: '', build: '' })
    expect(readPrFilter(null).build).toBe('')
    expect(readPrFilter({ build: 'passed', query: 'stale' })).toMatchObject({ build: 'passed', query: '' })
    expect(readItemFilter({ person: 'Maya', type: 3 })).toEqual({ query: '', person: 'Maya', type: '', project: '' })
    expect(readItemFilter('junk').person).toBe('me')
  })
})
