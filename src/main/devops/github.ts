import { REQUEST_CHANGES_TEXT, type AccountStatus, type Deployment, type LineAnchor, type Pipeline, type PipelineStatus, type PullRequest, type PullRequestDetail, type ReviewerVote, type ReviewThread, type ReviewVote, type BoardScope, type WorkItem } from '../../shared/devops'
import { closingIssueNumbers } from '../../shared/boardLinks'
import { runGh } from '../ghRunner'
import { criteriaFromBody, DevopsError, summaryStatus, type DevopsProvider } from './provider'
import type { GithubRemote } from './remote'

type Connection<T> = { nodes: T[]; pageInfo?: { hasNextPage: boolean; endCursor: string } }
type GithubComment = { databaseId: number; author: { login: string } | null; body: string; createdAt: string }
type GithubThread = { id: string; path: string; line: number | null; originalLine: number | null; diffSide: LineAnchor['side']; isResolved: boolean; comments: Connection<GithubComment> }
type GithubPr = {
  number: number; title: string; url: string; body: string; author: { login: string } | null
  headRefName: string; baseRefName: string; headRefOid: string
  reviewRequests?: Connection<{ requestedReviewer: { login?: string; name?: string } | null }>
  latestReviews?: Connection<{ author: { login: string } | null; state: string }>
  comments?: Connection<GithubComment> & { totalCount: number }
  reviewThreads?: Connection<{ comments: { totalCount: number; nodes: Pick<GithubComment, 'author' | 'createdAt'>[] } }> & { totalCount: number }
  reviews?: Connection<{ body: string; state: string; author: { login: string } | null; submittedAt: string }>
  commits?: Connection<{ commit: { statusCheckRollup: { state: string } | null } }>
  closingIssuesReferences?: Connection<{ number: number }>
}
type GithubIssue = { number: number; title: string; body: string | null; state: string; html_url?: string; pull_request?: unknown; assignees?: { login: string }[] }
const page = 'pageInfo { hasNextPage endCursor }'
const commentFields = 'databaseId author { login } body createdAt'
const prFields = `number title url body author { login } headRefName baseRefName headRefOid
  reviewRequests(first: 50) { nodes { requestedReviewer { ... on User { login } ... on Team { name } } } }
  latestReviews(first: 50) { nodes { author { login } state } }
  comments(last: 1) { totalCount nodes { author { login } createdAt } }
  reviewThreads(first: 30) { totalCount nodes { comments(last:20) { totalCount nodes { author { login } createdAt } } } }
  reviews(last: 30) { nodes { body state author { login } submittedAt } }
  commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }
  closingIssuesReferences(first: 10) { nodes { number } }`
const status = (value: string | undefined): PipelineStatus => {
  if (['FAILURE', 'ERROR', 'failure', 'timed_out', 'action_required', 'startup_failure'].includes(value ?? '')) return 'failed'
  if (value === 'SUCCESS' || value === 'success') return 'passed'
  return ['PENDING', 'EXPECTED', 'queued', 'in_progress', 'waiting', 'requested', 'pending'].includes(value ?? '') ? 'running' : 'unknown'
}
const eventNames: Record<ReviewVote, string> = { approve: 'APPROVE', requestChanges: 'REQUEST_CHANGES', comment: 'COMMENT' }
const encode = encodeURIComponent

export class GithubProvider implements DevopsProvider {
  private identity?: Promise<string>
  constructor(readonly remote: GithubRemote, private readonly cwd: string, private readonly run: typeof runGh = runGh, private readonly token?: string) {}

  private get repo(): string { return `repos/${encode(this.remote.owner)}/${encode(this.remote.repo)}` }

  private async api<T>(path: string, method = 'GET', json?: unknown): Promise<T> {
    const args = ['api', '--hostname', this.remote.host, '--method', method, path]
    if (json !== undefined) args.push('--input', '-')
    const result = await this.run(this.cwd, args, undefined, { json, credential: this.token ? { host: this.remote.host, token: this.token } : undefined })
    if (!result.ok) {
      if (result.missing) throw new DevopsError('cliMissing', 'Install the GitHub CLI to connect.')
      if (/HTTP 40[34]|not accessible|insufficient/i.test(result.message)) throw new DevopsError('missingPermission', 'GitHub denied access to this resource.')
      if (/HTTP 401|bad credentials|auth login|authentication|GH_TOKEN/i.test(result.message)) {
        throw new DevopsError('signedOut', this.token ? 'The saved token is invalid or expired.' : 'Sign in to GitHub and check again.')
      }
      throw new DevopsError('unavailable', 'GitHub could not complete the request.')
    }
    return result.stdout.trim() ? JSON.parse(result.stdout) as T : undefined as T
  }

  private async graph<T>(query: string, variables: Record<string, unknown> = {}): Promise<T> {
    const result = await this.api<{ data: T; errors?: { type?: string }[] }>('graphql', 'POST', { query, variables })
    if (result.errors?.length) {
      const missing = result.errors.some(error => ['FORBIDDEN', 'NOT_FOUND', 'INSUFFICIENT_SCOPES'].includes(error.type ?? ''))
      throw new DevopsError(missing ? 'missingPermission' : 'unavailable', missing ? 'GitHub denied access to this resource.' : 'GitHub could not complete the request.')
    }
    return result.data
  }

  private login(): Promise<string> {
    this.identity ??= this.api<{ login: string }>('user').then(user => user.login).catch(error => {
      this.identity = undefined
      throw error
    })
    return this.identity
  }

  async status(): Promise<AccountStatus> {
    const base = { provider: 'github' as const, host: this.remote.host, hasToken: !!this.token }
    try {
      const account = await this.login()
      if (this.remote.owner) await this.api(`${this.repo}/pulls?state=open&per_page=1`)
      return { ...base, state: 'connected', account, via: this.token ? 'token' : 'cli' }
    } catch (error) {
      const state = error instanceof DevopsError ? error.state : 'unavailable'
      return { ...base, state, ...(state === 'signedOut' ? this.token ? { invalidToken: true } : { command: `gh auth login --hostname ${this.remote.host}` } : {}) }
    }
  }

  private async repoGraph<T>(fields: string, declarations = '', variables: Record<string, unknown> = {}): Promise<T> {
    const { owner, repo } = this.remote
    return (await this.graph<{ repository: T }>(`query($owner:String!,$repo:String!${declarations}) { repository(owner:$owner,name:$repo) { ${fields} } }`, { owner, repo, ...variables })).repository
  }

  private normalize(pr: GithubPr, user: string): PullRequest {
    const reviewers = new Map<string, ReviewerVote>()
    for (const review of pr.latestReviews?.nodes ?? []) {
      if (review.author) reviewers.set(review.author.login, review.state === 'APPROVED' ? 'approve' : review.state === 'CHANGES_REQUESTED' ? 'requestChanges' : 'comment')
    }
    for (const { requestedReviewer } of pr.reviewRequests?.nodes ?? []) {
      const name = requestedReviewer?.login ?? requestedReviewer?.name
      if (name) reviewers.set(name, 'waiting')
    }
    const threads = pr.reviewThreads?.nodes ?? []
    const replies = threads.reduce((count, thread) => count + Math.max(0, thread.comments.totalCount - 1), 0)
    const reviews = pr.reviews?.nodes.filter(review => review.state !== 'PENDING' && review.body.trim()).length ?? 0
    const activities = [
      ...(pr.comments?.nodes ?? []).map(comment => ({ date: comment.createdAt, mine: comment.author?.login === user })),
      ...(pr.reviewThreads?.nodes ?? []).flatMap(thread => thread.comments.nodes.map(comment => ({ date: comment.createdAt, mine: comment.author?.login === user }))),
      ...(pr.reviews?.nodes ?? []).map(review => ({ date: review.submittedAt, mine: review.author?.login === user }))
    ].sort((a, b) => a.date.localeCompare(b.date))
    const lastMine = activities.reduce((date, activity) => activity.mine ? activity.date : date, '')
    const unreadSinceMine = activities.filter(activity => !activity.mine && activity.date > lastMine).length
    const latestInParticipatedThreadsIsMine = threads.every(thread => {
      const comments = thread.comments.nodes
      return !comments.some(comment => comment.author?.login === user) || comments.at(-1)?.author?.login === user
    })
    return {
      id: pr.number, title: pr.title, url: pr.url, description: pr.body ?? '', author: pr.author?.login ?? '',
      isMine: pr.author?.login === user, branch: pr.headRefName, target: pr.baseRefName, headSha: pr.headRefOid,
      pipeline: status(pr.commits?.nodes[0]?.commit.statusCheckRollup?.state),
      reviewers: [...reviewers].map(([name, vote]) => ({ name, vote, isMe: name === user })), waitingOnMe: reviewers.get(user) === 'waiting',
      newComments: (pr.comments?.totalCount ?? 0) + (pr.reviewThreads?.totalCount ?? 0) + replies + reviews,
      lastCommentByMe: (activities.at(-1)?.mine ?? false) && latestInParticipatedThreadsIsMine, unreadSinceMine,
      workItems: [...new Set([...(pr.closingIssuesReferences?.nodes ?? []).map(issue => issue.number), ...closingIssueNumbers(pr.body ?? '')])].map(id => ({ id }))
    }
  }

  private async pulls(branch: string | null): Promise<PullRequest[]> {
    const user = await this.login()
    const pulls: PullRequest[] = []
    let cursor: string | null = null
    do {
      const result: { pullRequests: Connection<GithubPr> } = await this.repoGraph(
        `pullRequests(first:30,after:$cursor,states:OPEN,headRefName:$branch,orderBy:{field:UPDATED_AT,direction:DESC}) { nodes { ${prFields} } ${page} }`,
        ',$cursor:String,$branch:String', { cursor, branch })
      for (const pr of result.pullRequests.nodes) {
        const item = this.normalize(pr, user)
        if (branch || item.isMine || item.reviewers.some(reviewer => reviewer.isMe)) pulls.push(item)
      }
      cursor = result.pullRequests.pageInfo?.hasNextPage ? result.pullRequests.pageInfo.endCursor : null
    } while (cursor)
    return pulls
  }

  listMyPullRequests(): Promise<PullRequest[]> { return this.pulls(null) }
  async findBranch(branch: string): Promise<PullRequest | null> { return (await this.pulls(branch))[0] ?? null }

  private async pages<T>(path: string): Promise<T[]> {
    const items: T[] = []
    for (let pageNumber = 1; ; pageNumber++) {
      const batch = await this.api<T[]>(`${path}${path.includes('?') ? '&' : '?'}per_page=100&page=${pageNumber}`)
      items.push(...batch)
      if (batch.length < 100) return items
    }
  }

  async getPullRequest(id: number, includeFiles = true): Promise<PullRequestDetail> {
    const prPath = `${this.repo}/pulls/${id}`
    const [user, files, threads, first, pipelines] = await Promise.all([
      this.login(), includeFiles ? this.pages<{ filename: string; patch?: string }>(`${prPath}/files`) : [],
      this.listThreads(id),
      this.repoGraph<{ pullRequest: GithubPr }>(`pullRequest(number:$id) { ${prFields} }`, ',$id:Int!', { id }),
      this.listPipelinesForPr(id).catch(() => [])
    ])
    const pr = this.normalize(first.pullRequest, user)
    return { ...pr, pipeline: pr.pipeline === 'unknown' ? summaryStatus(pipelines.map(pipeline => pipeline.status)) : pr.pipeline,
      files: files.map(file => ({ path: file.filename, patch: file.patch ?? '' })), threads, pipelines }
  }

  async listThreads(id: number): Promise<ReviewThread[]> {
    const [overall, reviews, inline] = await Promise.all([
      this.pages<{ id: number; user: { login: string } | null; body: string; created_at: string }>(`${this.repo}/issues/${id}/comments`),
      this.pages<{ id: number; user: { login: string } | null; body: string; submitted_at: string; state?: string }>(`${this.repo}/pulls/${id}/reviews`),
      this.inlineThreads(id)
    ])
    const threads: ReviewThread[] = [
      ...overall.map(comment => ({ ...comment, key: `issue-${comment.id}`, date: comment.created_at })),
      ...reviews.filter(review => review.state !== 'PENDING' && review.body?.trim()).map(review => ({ ...review, key: `review-${review.id}`, date: review.submitted_at }))
    ].sort((a, b) => a.date.localeCompare(b.date)).map(comment => ({
      id: comment.key, anchor: null, resolved: false,
      comments: [{ id: String(comment.id), author: comment.user?.login ?? '', text: comment.body, date: comment.date }]
    }))
    return [...threads, ...inline]
  }

  async getThread(id: number, threadId: string): Promise<ReviewThread | undefined> {
    return (await this.inlineThreads(id, threadId))[0]
  }

  private async inlineThreads(id: number, threadId?: string): Promise<ReviewThread[]> {
    const threads: ReviewThread[] = []
    let cursor: string | null = null
    do {
      const result: { pullRequest: { reviewThreads: Connection<GithubThread> } } = await this.repoGraph(
        `pullRequest(number:$id) { reviewThreads(first:50,after:$cursor) { ${page} nodes {
          id path line originalLine diffSide isResolved comments(first:${threadId ? 1 : 100}) { nodes { ${commentFields} } }
        } } }`, ',$id:Int!,$cursor:String', { id, cursor })
      const connection: Connection<GithubThread> = result.pullRequest.reviewThreads
      for (const thread of connection.nodes) {
        if (threadId && thread.id !== threadId) continue
        const line = thread.line ?? thread.originalLine
        threads.push({
          id: thread.id, outdated: thread.line === null,
          anchor: line === null ? null : { path: thread.path, line, side: thread.diffSide },
          resolved: thread.isResolved,
          comments: thread.comments.nodes.map(comment => ({ id: String(comment.databaseId), author: comment.author?.login ?? '', text: comment.body, date: comment.createdAt }))
        })
        if (threadId) return threads
      }
      cursor = connection.pageInfo?.hasNextPage ? connection.pageInfo.endCursor : null
    } while (cursor)
    return threads
  }

  async replyToThread(_id: number, thread: string, text: string): Promise<void> {
    await this.graph('mutation($id:ID!,$body:String!) { addPullRequestReviewThreadReply(input:{pullRequestReviewThreadId:$id,body:$body}) { comment { id } } }', { id: thread, body: text })
  }

  async createThread(id: number, anchor: LineAnchor, text: string): Promise<void> {
    const pr = await this.api<{ head: { sha: string } }>(`${this.repo}/pulls/${id}`)
    await this.api(`${this.repo}/pulls/${id}/comments`, 'POST', { path: anchor.path, line: anchor.line, side: anchor.side, body: text, commit_id: pr.head.sha })
  }

  async resolveThread(_id: number, thread: string): Promise<void> {
    await this.graph('mutation($id:ID!) { resolveReviewThread(input:{threadId:$id}) { thread { id } } }', { id: thread })
  }

  async submitReview(id: number, vote: ReviewVote, text: string, comments: (LineAnchor & { text: string })[], headSha?: string): Promise<void> {
    if (vote === 'requestChanges' && !text.trim() && !comments.length) throw new DevopsError('unavailable', REQUEST_CHANGES_TEXT)
    if (!comments.length) {
      await this.api(`${this.repo}/pulls/${id}/reviews`, 'POST', { event: eventNames[vote], ...(text ? { body: text } : {}) })
      return
    }
    const { pullRequest } = await this.repoGraph<{ pullRequest: { id: string; headRefOid: string } }>('pullRequest(number:$id) { id headRefOid }', ',$id:Int!', { id })
    if (headSha && pullRequest.headRefOid !== headSha) throw new DevopsError('unavailable', 'The PR changed. Check the new diff before submitting line comments.')
    await this.graph('mutation($input:AddPullRequestReviewInput!) { addPullRequestReview(input:$input) { pullRequestReview { id } } }', {
      input: { pullRequestId: pullRequest.id, commitOID: pullRequest.headRefOid, event: eventNames[vote],
        body: text.trim() || (vote === 'requestChanges' ? 'See the inline review comments.' : undefined),
        threads: comments.map(comment => ({ path: comment.path, line: comment.line, side: comment.side, body: comment.text })) }
    })
  }

  async listPipelinesForPr(id: number): Promise<Pipeline[]> {
    const pr = await this.api<{ head: { sha: string } }>(`${this.repo}/pulls/${id}`)
    const sha = encode(pr.head.sha)
    const [runs, checks] = await Promise.all([
      this.api<{ workflow_runs: { id: number; name: string; status: string; conclusion: string | null }[] }>(`${this.repo}/actions/runs?head_sha=${sha}&per_page=100`).catch(() => ({ workflow_runs: [] })),
      this.api<{ check_runs: { id: number; name: string; status: string; conclusion: string | null; details_url: string }[] }>(`${this.repo}/commits/${sha}/check-runs?per_page=100`).catch(() => ({ check_runs: [] }))
    ])
    return [
      ...runs.workflow_runs.map(run => ({ id: String(run.id), name: run.name, status: status(run.conclusion ?? run.status), rerunnable: run.status === 'completed' })),
      ...checks.check_runs.filter(check => !runs.workflow_runs.some(run => check.details_url?.includes(`/actions/runs/${run.id}/`))).map(check => ({
        id: `check-${check.id}`, name: check.name, status: status(check.conclusion ?? check.status), rerunnable: false
      }))
    ]
  }

  async rerunPipeline(_id: number, pipeline: string): Promise<void> {
    if (!/^\d+$/.test(pipeline)) throw new DevopsError('unavailable', 'This check cannot be rerun from Dawsha.')
    await this.api(`${this.repo}/actions/runs/${pipeline}/rerun`, 'POST')
  }

  private issue(item: GithubIssue): WorkItem {
    return { id: item.number, title: item.title, state: item.state === 'open' ? 'Open' : 'Closed', description: item.body ?? '', criteria: criteriaFromBody(item.body ?? ''), type: 'Issue', url: item.html_url }
  }

  async myWorkItems(): Promise<WorkItem[]> {
    const user = await this.login()
    const items = await this.pages<GithubIssue>(`${this.repo}/issues?state=open&assignee=${encode(user)}`)
    return Promise.all(items.filter(item => !item.pull_request).map(item => this.withIteration(this.issue(item))))
  }

  /** GitHub has no sprints here, so both scopes list the repository's open issues, newest activity first. */
  async boardWorkItems(_scope: BoardScope): Promise<WorkItem[]> {
    const [user, items] = await Promise.all([this.login(), this.api<GithubIssue[]>(`${this.repo}/issues?state=open&sort=updated&per_page=100`)])
    return items.filter(item => !item.pull_request).map(item => {
      const people = (item.assignees ?? []).map(person => person.login)
      return { ...this.issue(item), description: '', criteria: '', assignedTo: people.join(', '), mine: people.includes(user) }
    })
  }

  private async withIteration(item: WorkItem): Promise<WorkItem> {
    const result = await this.repoGraph<{ issue: { projectItems: Connection<{ fieldValues: Connection<{ title?: string; startDate?: string; duration?: number }> }> } }>(
      'issue(number:$id) { projectItems(first:10) { nodes { fieldValues(first:30) { nodes { ... on ProjectV2ItemFieldIterationValue { title startDate duration } } } } } }', ',$id:Int!', { id: item.id }).catch(() => null)
    const now = Date.now()
    const current = result?.issue.projectItems.nodes.flatMap(project => project.fieldValues.nodes).find(value => {
      const start = Date.parse(value.startDate ?? '')
      return start <= now && now < start + (value.duration ?? 0) * 86_400_000
    })
    return current?.title ? { ...item, iteration: current.title } : item
  }

  async getWorkItem(id: number): Promise<WorkItem> {
    return this.withIteration(this.issue(await this.api<GithubIssue>(`${this.repo}/issues/${id}`)))
  }

  async deployments(): Promise<Deployment[]> {
    const records = await this.api<{ id: number; environment: string; ref: string }[]>(`${this.repo}/deployments?per_page=30`)
    const environments = new Map<string, Deployment>()
    for (const deployment of records) {
      if (environments.get(deployment.environment)?.status === 'success') continue
      const states = await this.api<{ state: string }[]>(`${this.repo}/deployments/${deployment.id}/statuses?per_page=1`)
      const status = states[0]?.state
      if (status === 'success' || !environments.has(deployment.environment)) {
        environments.set(deployment.environment, { environment: deployment.environment, branch: status === 'success' ? deployment.ref : '', status: status?.replaceAll('_', ' ') ?? 'Unknown' })
      }
    }
    return [...environments.values()]
  }
}
