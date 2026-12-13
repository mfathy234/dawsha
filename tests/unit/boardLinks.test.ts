import { describe, expect, it } from 'vitest'
import { closingIssueNumbers, linkedItemLabel, linkedPullRequestText, mergePullRequestLinks, pullRequestIdsFromRelations } from '../../src/shared/boardLinks'
import { countPullRequests, countWorkItems, DEFAULT_ITEM_FILTER, DEFAULT_PR_FILTER, filterPullRequests, filterWorkItems } from '../../src/shared/boardFilter'
import type { PullRequest, WorkItem } from '../../src/shared/devops'

const pr = (patch: Partial<PullRequest>): PullRequest => ({
  id: 1, title: 'Make retries safe', description: '', url: '', author: 'Alex', isMine: false, branch: 'feature/retry', target: 'main',
  headSha: '', pipeline: 'passed', reviewers: [], waitingOnMe: false, newComments: 0, ...patch
})
const item = (patch: Partial<WorkItem>): WorkItem => ({ id: 1, title: 'Cover retries', state: 'New', description: '', criteria: '', ...patch })

describe('pullRequestIdsFromRelations', () => {
  const link = (url: string, rel = 'ArtifactLink') => ({ rel, url, attributes: { name: 'Pull Request' } })
  it('reads the pull request id out of a vstfs artifact link', () => {
    expect(pullRequestIdsFromRelations([
      link('vstfs:///Git/PullRequestId/6f1c%2Fabc-def%2F42'),
      link('vstfs:///Git/PullRequestId/6f1c/abc-def/43'),
      link('vstfs:///Git/PullRequestId/6f1c%2Fabc-def%2F42'),
      link('vstfs:///Git/Commit/6f1c%2Fabc%2Fdeadbeef'),
      link('vstfs:///Git/PullRequestId/6f1c%2Fabc-def%2F44', 'Hyperlink'),
      link('vstfs:///Git/PullRequestId/6f1c%2Fabc-def%2Fnope')
    ])).toEqual([42, 43])
    expect(pullRequestIdsFromRelations(undefined)).toEqual([])
  })
})

describe('closingIssueNumbers', () => {
  it('finds closing keywords and ignores other mentions', () => {
    expect(closingIssueNumbers('Closes #12, fixes #13.\nResolved #14 and see #99')).toEqual([12, 13, 14])
    expect(closingIssueNumbers('fix: #5 resolves: #6 closes #6')).toEqual([5, 6])
    expect(closingIssueNumbers('Closes org/repo#7 and prefixes #8')).toEqual([])
    expect(closingIssueNumbers('')).toEqual([])
  })
})

describe('mergePullRequestLinks', () => {
  it('adds the pull requests that name the item and keeps the ones the item already knows', () => {
    const prs = [pr({ id: 42, workItems: [{ id: 19 }] }), pr({ id: 43, workItems: [{ id: 20 }] }), pr({ id: 44, workItems: [{ id: 19 }] })]
    expect(mergePullRequestLinks(item({ id: 19, pullRequests: [{ id: 41 }, { id: 42 }] }), prs).pullRequests).toEqual([{ id: 41 }, { id: 42 }, { id: 44 }])
    expect(mergePullRequestLinks(item({ id: 21 }), prs).pullRequests).toBeUndefined()
  })
})

describe('link text', () => {
  it('names the linked item with its type when it is known', () => {
    expect(linkedItemLabel({ id: 19 }, undefined)).toBe('#19')
    expect(linkedItemLabel({ id: 19 }, item({ id: 19, type: 'User Story' }))).toBe('User Story #19')
  })
  it('names the linked pull request with its pipeline', () => {
    expect(linkedPullRequestText({ id: 42 }, pr({ id: 42, pipeline: 'failed' }))).toBe('PR #42 Failed')
    expect(linkedPullRequestText({ id: 42 }, undefined)).toBe('PR #42')
  })
})

describe('search and counts follow links', () => {
  const prs = [pr({ id: 42, workItems: [{ id: 19 }] }), pr({ id: 43 })]
  it('finds a pull request by the id of its story, and a story by the id of its pull request', () => {
    expect(filterPullRequests(prs, { ...DEFAULT_PR_FILTER, query: '19' }).map(p => p.id)).toEqual([42])
    const items = [item({ id: 19, pullRequests: [{ id: 42 }] }), item({ id: 20 })]
    expect(filterWorkItems(items, { ...DEFAULT_ITEM_FILTER, person: 'everyone', query: '#42' }).map(i => i.id)).toEqual([19])
  })
  it('counts the rows the filters keep', () => {
    expect(countPullRequests(prs, { ...DEFAULT_PR_FILTER, query: '19' })).toBe(1)
    expect(countPullRequests(prs, DEFAULT_PR_FILTER)).toBe(2)
    expect(countWorkItems([item({ id: 1, mine: true }), item({ id: 2 })], DEFAULT_ITEM_FILTER)).toBe(1)
  })
})
