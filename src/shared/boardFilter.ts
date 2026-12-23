import type { PipelineStatus, PullRequest, WorkItem } from './devops'

/** Which pull requests the Board shows. */
export type PrShow = 'all' | 'mine' | 'review'
/** `project` is a project id; empty means every project. */
export interface PrFilter { query: string; show: PrShow; author: string; project: string; build: BuildFilter }
/** A pipeline state, or empty for any build. */
export type BuildFilter = '' | PipelineStatus
export const BUILD_FILTERS: readonly PipelineStatus[] = ['passed', 'failed', 'running', 'unknown']
/** `me`, `everyone`, `unassigned`, or one person's display name. */
export interface ItemFilter { query: string; person: string; type: string; project: string }

export const DEFAULT_PR_FILTER: PrFilter = { query: '', show: 'all', author: '', project: '', build: '' }
export const DEFAULT_ITEM_FILTER: ItemFilter = { query: '', person: 'me', type: '', project: '' }

const fold = (text: string): string => text.normalize('NFKD').replace(/\p{Mark}/gu, '').toLowerCase()

/** True when every word of the query appears in one of the fields; `#12` and `12` match the id, and a number also matches a linked id exactly. */
export function matchesQuery(query: string, id: number, fields: readonly (string | undefined)[], linkedIds: readonly number[] = []): boolean {
  const words = fold(query).split(/\s+/).filter(Boolean)
  if (!words.length) return true
  const haystack = fold([`#${id}`, ...fields].filter(Boolean).join(' '))
  return words.every(word => haystack.includes(word) || /^#?\d+$/.test(word) && linkedIds.includes(Number(word.replace('#', ''))))
}

export function filterPullRequests<T extends PullRequest>(prs: readonly T[], filter: PrFilter, projectName: (pr: T) => string = () => '', projectId: (pr: T) => string = () => ''): T[] {
  return prs.filter(pr => {
    if (filter.project && projectId(pr) !== filter.project) return false
    if (filter.show === 'mine' && !pr.isMine) return false
    if (filter.show === 'review' && !pr.reviewers.some(reviewer => reviewer.isMe) && !pr.waitingOnMe) return false
    if (filter.author && pr.author !== filter.author) return false
    if (filter.build && pr.pipeline !== filter.build) return false
    return matchesQuery(filter.query, pr.id, [pr.title, pr.author, pr.branch, projectName(pr)], (pr.workItems ?? []).map(link => link.id))
  })
}

export function filterWorkItems<T extends WorkItem>(items: readonly T[], filter: ItemFilter, projectId: (item: T) => string = () => ''): T[] {
  return items.filter(item => {
    if (filter.project && projectId(item) !== filter.project) return false
    if (filter.person === 'me' && !item.mine) return false
    if (filter.person === 'unassigned' && item.assignedTo) return false
    if (!['me', 'everyone', 'unassigned'].includes(filter.person) && item.assignedTo !== filter.person) return false
    if (filter.type && (item.type ?? '') !== filter.type) return false
    return matchesQuery(filter.query, item.id, [item.title, item.assignedTo, item.type, item.state], (item.pullRequests ?? []).map(link => link.id))
  })
}

/** Distinct non-empty values, sorted for a picker. */
export function choices(values: readonly (string | undefined)[]): string[] {
  return [...new Set(values.filter((value): value is string => !!value))].sort((a, b) => a.localeCompare(b))
}

export const countPullRequests = <T extends PullRequest>(prs: readonly T[], filter: PrFilter, projectName?: (pr: T) => string, projectId?: (pr: T) => string): number =>
  filterPullRequests(prs, filter, projectName, projectId).length

export const countWorkItems = <T extends WorkItem>(items: readonly T[], filter: ItemFilter, projectId?: (item: T) => string): number =>
  filterWorkItems(items, filter, projectId).length

const text = (value: unknown, fallback: string): string => typeof value === 'string' ? value : fallback

/** Reads a saved pull request filter, dropping anything an older version or a hand edit left that no longer fits. */
export function readPrFilter(raw: unknown): PrFilter {
  const saved = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>
  const show = saved.show === 'mine' || saved.show === 'review' ? saved.show : 'all'
  const build = BUILD_FILTERS.find(status => status === saved.build) ?? ''
  return { query: '', show, author: text(saved.author, ''), project: text(saved.project, ''), build }
}

export function readItemFilter(raw: unknown): ItemFilter {
  const saved = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>
  return { query: '', person: text(saved.person, DEFAULT_ITEM_FILTER.person) || DEFAULT_ITEM_FILTER.person, type: text(saved.type, ''), project: text(saved.project, '') }
}
