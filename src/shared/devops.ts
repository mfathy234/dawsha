export type ProviderKind = 'github' | 'azure'
export const DEVOPS_REFRESH_MINUTES = [1, 5, 10, 15] as const
export interface DevopsSettings {
  refreshMinutes: typeof DEVOPS_REFRESH_MINUTES[number]
  hiddenProjectIds: string[]
}
export const providerLabel = (kind: ProviderKind): string => kind === 'github' ? 'GitHub' : 'Azure DevOps'
export type PipelineStatus = 'failed' | 'passed' | 'running' | 'unknown'
export const pipelineLabel: Record<PipelineStatus, string> = { failed: 'Failed', passed: 'Passed', running: 'Running', unknown: 'No status' }
export type ReviewVote = 'approve' | 'requestChanges' | 'comment'
export type ReviewerVote = ReviewVote | 'waiting'
export const voteLabel: Record<ReviewerVote, string> = { approve: 'Approved', requestChanges: 'Changes requested', comment: 'Commented', waiting: 'Waiting' }

export interface AccountStatus {
  provider: ProviderKind
  host: string
  state: 'connected' | 'signedOut' | 'cliMissing' | 'missingPermission' | 'unavailable'
  account?: string
  via?: 'cli' | 'token'
  command?: string
}

export interface PullRequest {
  id: number
  title: string
  url: string
  description: string
  author: string
  branch: string
  target: string
  headSha: string
  pipeline: PipelineStatus
  reviewers: { name: string; vote: ReviewerVote }[]
  waitingOnMe: boolean
  newComments: number
}

export interface ReviewComment { id: string; author: string; text: string; date: string }
export interface LineAnchor { path: string; line: number; side: 'LEFT' | 'RIGHT' }
export interface ReviewThread {
  id: string
  anchor: LineAnchor | null
  resolved: boolean
  comments: ReviewComment[]
}
export interface ReviewFile { path: string; patch: string }
export interface Pipeline { id: string; name: string; status: PipelineStatus; rerunnable: boolean }
export interface PullRequestDetail extends PullRequest {
  files: ReviewFile[]
  threads: ReviewThread[]
  pipelines: Pipeline[]
}
export interface WorkItem { id: number; title: string; state: string; description: string; criteria: string; iteration?: string }
export interface Deployment { environment: string; branch: string; status: string }
export interface DevopsProject { id: string; name: string; provider: ProviderKind | null; host?: string }
export interface ProjectDelivery extends DevopsProject {
  prs: PullRequest[]
  items: WorkItem[]
  environments: Deployment[]
  unavailable: boolean
}
export interface DevopsSnapshot { accounts: AccountStatus[]; projects: ProjectDelivery[] }
export interface PrRef { projectId: string; id: number }
export type DevopsAction =
  | { type: 'reply'; threadId: string; text: string }
  | { type: 'resolve'; threadId: string }
  | { type: 'review'; vote: ReviewVote; text: string; comments: (LineAnchor & { text: string })[]; headSha?: string }
  | { type: 'rerun'; pipelineId: string }
export type DevopsResult<T> = { ok: true; value: T } | { ok: false; error: string }
export interface DevopsApi {
  snapshot(refresh?: boolean): Promise<DevopsResult<DevopsSnapshot>>
  projects(): Promise<DevopsResult<DevopsProject[]>>
  accounts(): Promise<DevopsResult<AccountStatus[]>>
  saveToken(provider: ProviderKind, host: string, token: string): Promise<DevopsResult<AccountStatus>>
  pullRequest(ref: PrRef): Promise<DevopsResult<PullRequestDetail>>
  workItem(projectId: string, id: number): Promise<DevopsResult<WorkItem>>
  act(ref: PrRef, action: DevopsAction): Promise<DevopsResult<void>>
  worktree(projectId: string, source: DevopsWorktreeSource, short: string): Promise<DevopsResult<import('./mergeBack').SessionWorktreeResult>>
}

export type DevopsWorktreeSource = { pr: number } | { item: number }

export function workItemBranchLabel(id: number, title: string): string {
  const slug = title.normalize('NFKD').replace(/\p{Mark}/gu, '').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 48).replace(/-$/, '')
  return `item-${id}${slug ? `-${slug}` : ''}`
}

export const DEVOPS_IPC = {
  snapshot: 'devops:snapshot', projects: 'devops:projects', accounts: 'devops:accounts',
  saveToken: 'devops:save-token', pullRequest: 'devops:pull-request', workItem: 'devops:work-item', act: 'devops:act', worktree: 'devops:worktree'
} as const
