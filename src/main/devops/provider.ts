import type { AccountStatus, Deployment, LineAnchor, Pipeline, PipelineStatus, PullRequest, PullRequestDetail, ReviewThread, ReviewVote, BoardScope, WorkItem } from '../../shared/devops'
import type { DevopsRemote } from './remote'

export interface DevopsProvider {
  readonly remote: DevopsRemote
  status(): Promise<AccountStatus>
  listMyPullRequests(): Promise<PullRequest[]>
  findBranch(branch: string): Promise<PullRequest | null>
  getPullRequest(id: number, includeFiles?: boolean): Promise<PullRequestDetail>
  listThreads(id: number): Promise<ReviewThread[]>
  getThread(id: number, thread: string): Promise<ReviewThread | undefined>
  replyToThread(id: number, thread: string, text: string, validated?: ReviewThread): Promise<void>
  createThread(id: number, anchor: LineAnchor, text: string): Promise<void>
  resolveThread(id: number, thread: string): Promise<void>
  submitReview(id: number, vote: ReviewVote, text: string, comments: (LineAnchor & { text: string })[], headSha?: string): Promise<void>
  listPipelinesForPr(id: number): Promise<Pipeline[]>
  rerunPipeline(id: number, pipeline: string): Promise<void>
  myWorkItems(): Promise<WorkItem[]>
  /** Everyone's open stories and tasks, without descriptions, for the Board to filter. */
  boardWorkItems(scope: BoardScope): Promise<WorkItem[]>
  getWorkItem(id: number): Promise<WorkItem>
  deployments(): Promise<Deployment[]>
}

export class DevopsError extends Error {
  constructor(readonly state: AccountStatus['state'], message: string) { super(message) }
}

export function unavailableNote(error: unknown, section: string, permission: string): string {
  return error instanceof DevopsError && error.state === 'missingPermission'
    ? `${section} unavailable. Missing ${permission} permission.`
    : `${section} unavailable. Check Connected accounts and try again.`
}

export const branchName = (ref: string): string => ref.replace(/^refs\/heads\//, '')
export function summaryStatus(statuses: PipelineStatus[]): PipelineStatus {
  return statuses.includes('failed') ? 'failed' : statuses.includes('running') ? 'running' : statuses.includes('passed') ? 'passed' : 'unknown'
}
export function criteriaFromBody(body: string): string {
  return /(?:^|\n)#{0,6}\s*Acceptance criteria\s*:?\s*\n([\s\S]*?)(?=\n#{1,6}\s|$)/i.exec(body)?.[1].trim() ?? ''
}
