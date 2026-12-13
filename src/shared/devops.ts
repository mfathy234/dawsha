export type ProviderKind = 'github' | 'azure'
export const DEVOPS_REFRESH_MINUTES = [1, 5, 10, 15] as const
export const DEVOPS_REOPEN_MS = 30_000
export const deliverySnapshotTtl = (mode: unknown, minutes: number): number => mode === 'open' ? DEVOPS_REOPEN_MS : minutes * 60_000 - 5000
export interface DevopsSettings {
  refreshMinutes: typeof DEVOPS_REFRESH_MINUTES[number]
  hiddenProjectIds: string[]
}
export const providerLabel = (kind: ProviderKind): string => kind === 'github' ? 'GitHub' : 'Azure DevOps'
export type PipelineStatus = 'failed' | 'passed' | 'running' | 'unknown'
export const pipelineLabel: Record<PipelineStatus, string> = { failed: 'Failed', passed: 'Passed', running: 'Running', unknown: 'No status' }
export type ReviewVote = 'approve' | 'requestChanges' | 'comment'
export type ReviewerVote = ReviewVote | 'waiting' | 'waitingForAuthor'
export const voteLabel: Record<ReviewerVote, string> = { approve: 'Approved', requestChanges: 'Changes requested', comment: 'Commented', waiting: 'Waiting', waitingForAuthor: 'Waiting for author' }
export const REQUEST_CHANGES_TEXT = 'Add an overall comment or a line draft before requesting changes.'

export interface AccountStatus {
  provider: ProviderKind
  host: string
  org?: string
  state: 'connected' | 'signedOut' | 'cliMissing' | 'missingPermission' | 'unavailable'
  account?: string
  via?: 'cli' | 'token'
  command?: string
  hasToken?: boolean
  invalidToken?: boolean
}

export interface PullRequest {
  id: number
  title: string
  url: string
  description: string
  author: string
  isMine: boolean
  branch: string
  target: string
  headSha: string
  pipeline: PipelineStatus
  reviewers: { name: string; vote: ReviewerVote; isMe?: boolean }[]
  waitingOnMe: boolean
  newComments: number
  lastCommentByMe?: boolean
  unreadSinceMine?: number
  notices?: string[]
  /** The stories and issues this pull request is linked to. */
  workItems?: { id: number; title?: string }[]
}

export interface ReviewComment { id: string; author: string; text: string; date: string }
export interface LineAnchor { path: string; line: number; side: 'LEFT' | 'RIGHT' }
export interface ReviewThread {
  id: string
  anchor: LineAnchor | null
  outdated?: boolean
  resolved: boolean
  comments: ReviewComment[]
}
export const actionableThread = (provider: ProviderKind, id: string): boolean => !!id && (provider !== 'github' || !/^(issue|review)-\d+$/.test(id))
export interface ReviewFile { path: string; patch: string; tooLarge?: boolean }
export interface Pipeline { id: string; name: string; status: PipelineStatus; rerunnable: boolean }
export interface PullRequestDetail extends PullRequest {
  files: ReviewFile[]
  threads: ReviewThread[]
  pipelines: Pipeline[]
}
export interface WorkItem {
  id: number; title: string; state: string; description: string; criteria: string; iteration?: string; type?: string; url?: string
  /** Who it is assigned to, by display name; empty when nobody is. Only the Board's team-wide list fills these. */
  assignedTo?: string
  mine?: boolean
  /** The pull requests the service links to this item. */
  pullRequests?: { id: number }[]
}
/** Which stories and tasks the Board asks for: the team's current sprint, or everything still open. */
export type BoardScope = 'sprint' | 'open'
export interface Deployment { environment: string; branch: string; status: string }
export interface DevopsProject { id: string; name: string; provider: ProviderKind | null; host?: string; org?: string }
export interface ProjectDelivery extends DevopsProject {
  prs: PullRequest[]
  items: WorkItem[]
  environments: Deployment[]
  unavailable: boolean
  notices?: string[]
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
  readonly testFakeEnabled?: boolean
  snapshot(refresh?: boolean | 'open'): Promise<DevopsResult<DevopsSnapshot>>
  projects(): Promise<DevopsResult<DevopsProject[]>>
  accounts(): Promise<DevopsResult<AccountStatus[]>>
  saveToken(provider: ProviderKind, host: string, token: string, org?: string): Promise<DevopsResult<AccountStatus>>
  removeToken(provider: ProviderKind, host: string, org?: string): Promise<DevopsResult<AccountStatus>>
  pullRequest(ref: PrRef, includeFiles?: boolean): Promise<DevopsResult<PullRequestDetail>>
  reviewThreads(ref: PrRef): Promise<DevopsResult<ReviewThread[]>>
  workItem(projectId: string, id: number): Promise<DevopsResult<WorkItem>>
  boardItems(projectId: string, scope: BoardScope): Promise<DevopsResult<WorkItem[]>>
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
  saveToken: 'devops:save-token', removeToken: 'devops:remove-token', pullRequest: 'devops:pull-request', reviewThreads: 'devops:review-threads',
  workItem: 'devops:work-item', boardItems: 'devops:board-items', act: 'devops:act', worktree: 'devops:worktree'
} as const
