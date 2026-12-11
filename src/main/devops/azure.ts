import type { AccountStatus, Deployment, LineAnchor, Pipeline, PipelineStatus, PullRequest, PullRequestDetail, ReviewerVote, ReviewThread, ReviewVote, WorkItem } from '../../shared/devops'
import { runAzure, TOKEN_ARGS, type AzureRunner } from './azureCli'
import { branchName, DevopsError, summaryStatus, type DevopsProvider } from './provider'
import type { AzureRemote } from './remote'
import { textPatch } from './textPatch'

type Identity = { id: string; displayName?: string; providerDisplayName?: string }
type AzurePr = {
  pullRequestId: number; title: string; description?: string; sourceRefName: string; targetRefName: string
  createdBy: Identity; reviewers: (Identity & { vote: number })[]
  lastMergeSourceCommit?: { commitId: string }; lastMergeTargetCommit?: { commitId: string }
  repository?: { id: string }; forkSource?: { repository?: { id: string } }
  status?: string
}
type AzureComment = { id: number; author?: Identity; content?: string; publishedDate: string; isDeleted?: boolean; commentType?: string }
type AzureThread = {
  id: number; status: string; isDeleted?: boolean; comments: AzureComment[]
  threadContext?: { filePath: string; rightFileStart?: { line: number }; leftFileStart?: { line: number } }
}
type Build = {
  id: number; definition: { id: number; name: string }; buildNumber: string; status: string; result?: string
  sourceBranch: string; sourceVersion: string; repository?: { id: string }; templateParameters?: unknown; parameters?: string
}
type AzureItem = { id: number; fields: Record<string, string> }
interface Page<T> { value: T[] }
const encode = encodeURIComponent
const votes: Record<ReviewVote, number> = { approve: 10, requestChanges: -10, comment: 0 }
const normalizeVote = (vote: number): ReviewerVote => vote >= 5 ? 'approve' : vote < 0 ? 'requestChanges' : 'waiting'
const buildStatus = (build: Build): PipelineStatus => {
  if (build.status !== 'completed') return build.status === 'cancelling' ? 'unknown' : 'running'
  return build.result === 'succeeded' ? 'passed' : ['failed', 'partiallySucceeded'].includes(build.result ?? '') ? 'failed' : 'unknown'
}
const plainText = (html: string): string => html.replace(/<(?:br\b[^>]*|\/(?:p|div|li))>/gi, '\n').replace(/<li\b[^>]*>/gi, '- ').replace(/<[^>]*>/g, '').replace(/&(?:nbsp|lt|gt|quot|apos|amp|#39);/g, value => ({
  '&nbsp;': ' ', '&lt;': '<', '&gt;': '>', '&quot;': '"', '&apos;': "'", '&amp;': '&', '&#39;': "'"
})[value] ?? value).trim()

export class AzureCredentials {
  private cached?: { token: string; expires: number }
  private pending?: Promise<string>
  constructor(private readonly run: AzureRunner) {}

  invalidate(): void { this.cached = undefined }

  async get(): Promise<string> {
    if (this.cached && this.cached.expires > Date.now() + 60_000) return this.cached.token
    this.pending ??= this.refresh().finally(() => { this.pending = undefined })
    return this.pending
  }

  private async refresh(): Promise<string> {
    const result = await this.run(TOKEN_ARGS)
    if (result.missing) throw new DevopsError('cliMissing', 'Install the Azure CLI to connect.')
    const token = result.stdout.trim()
    if (!result.ok || !token) throw new DevopsError('signedOut', 'Sign in to Azure DevOps and check again.')
    let expires = Date.now() + 5 * 60_000
    try {
      const claim = JSON.parse(Buffer.from(token.split('.')[1], 'base64url').toString('utf8')) as { exp?: number }
      if (typeof claim.exp === 'number') expires = claim.exp * 1000
    } catch { /* Opaque credentials can only be timed locally. */ }
    this.cached = { token, expires }
    return token
  }
}

export class AzureProvider implements DevopsProvider {
  private identity?: Promise<Identity>
  private readonly credentials: AzureCredentials
  constructor(readonly remote: AzureRemote, run: AzureRunner = runAzure, private readonly request: (url: URL, init: RequestInit) => Promise<Response> = fetch, private readonly token?: string, credentials?: AzureCredentials) {
    this.credentials = credentials ?? new AzureCredentials(run)
  }

  private get repo(): string { return `git/repositories/${encode(this.remote.repo)}` }
  private pr(id: number): string { return `${this.repo}/pullRequests/${id}` }

  private async api<T>(path: string, method = 'GET', body?: unknown, organization = false, version = '7.1', team?: string): Promise<T> {
    const { org, project } = this.remote
    const scope = organization ? '' : `/${encode(project)}${team ? `/${encode(team)}` : ''}`
    const url = new URL(`https://dev.azure.com/${encode(org)}${scope}/_apis/${path}`)
    url.searchParams.set('api-version', version)
    for (let attempt = 0; ; attempt++) {
      const authorization = this.token ? `Basic ${Buffer.from(`:${this.token}`).toString('base64')}` : `Bearer ${await this.credentials.get()}`
      const response = await this.request(url, { method, headers: { Authorization: authorization, Accept: 'application/json', 'Content-Type': 'application/json' },
        body: body === undefined ? undefined : JSON.stringify(body), redirect: 'manual', signal: AbortSignal.timeout(30_000) })
      if ((response.status === 401 || response.status === 203) && !this.token && attempt === 0) {
        this.credentials.invalidate()
        continue
      }
      if ([203, 301, 302, 401].includes(response.status)) throw new DevopsError('signedOut', 'Sign in to Azure DevOps and check again.')
      if (response.status === 403 || response.status === 404) throw new DevopsError('missingPermission', 'Azure DevOps denied access to this resource.')
      if (!response.ok) throw new DevopsError('unavailable', 'Azure DevOps could not complete the request.')
      if (response.status === 204) return undefined as T
      const text = await response.text()
      return text ? JSON.parse(text) as T : undefined as T
    }
  }

  private user(): Promise<Identity> {
    this.identity ??= this.api<{ authenticatedUser: Identity }>('connectionData', 'GET', undefined, true).then(data => data.authenticatedUser).catch(error => {
      this.identity = undefined
      throw error
    })
    return this.identity
  }

  async status(): Promise<AccountStatus> {
    const base = { provider: 'azure' as const, host: this.remote.host }
    try {
      if (!this.remote.org) {
        const token = await this.credentials.get()
        let account: string | undefined
        try {
          const claims = JSON.parse(Buffer.from(token.split('.')[1], 'base64url').toString('utf8')) as Record<string, unknown>
          account = [claims.preferred_username, claims.upn, claims.name].find((value): value is string => typeof value === 'string')
        } catch { /* Account names are available when Azure provides a readable identity claim. */ }
        return { ...base, state: 'connected', via: 'cli', account }
      }
      const user = await this.user()
      await this.api(this.repo)
      return { ...base, state: 'connected', account: user.providerDisplayName ?? user.displayName, via: this.token ? 'token' : 'cli' }
    } catch (error) {
      const state = error instanceof DevopsError ? error.state : 'unavailable'
      return { ...base, state, ...(state === 'signedOut' ? { command: 'az login' } : {}) }
    }
  }

  private normalize(pr: AzurePr, user: Identity, pipeline: PipelineStatus, newComments = 0): PullRequest {
    const { org, project, repo } = this.remote
    return {
      id: pr.pullRequestId, title: pr.title, description: pr.description ?? '',
      url: `https://dev.azure.com/${encode(org)}/${encode(project)}/_git/${encode(repo)}/pullrequest/${pr.pullRequestId}`,
      author: pr.createdBy.displayName ?? '', branch: branchName(pr.sourceRefName), target: branchName(pr.targetRefName),
      headSha: pr.lastMergeSourceCommit?.commitId ?? '', pipeline,
      reviewers: (pr.reviewers ?? []).map(reviewer => ({ name: reviewer.displayName ?? '', vote: normalizeVote(reviewer.vote) })),
      waitingOnMe: (pr.reviewers ?? []).some(reviewer => reviewer.id === user.id && reviewer.vote === 0), newComments
    }
  }

  private async pulls(filter: string): Promise<AzurePr[]> {
    const results: AzurePr[] = []
    for (let offset = 0; ; offset += 100) {
      const batch = await this.api<Page<AzurePr>>(`${this.repo}/pullRequests?searchCriteria.status=active&${filter}&$top=100&$skip=${offset}`)
      results.push(...batch.value)
      if (batch.value.length < 100) return results
    }
  }

  async listMyPullRequests(): Promise<PullRequest[]> {
    const user = await this.user()
    const id = encode(user.id)
    const [authored, requested] = await Promise.all([this.pulls(`searchCriteria.creatorId=${id}`), this.pulls(`searchCriteria.reviewerId=${id}`)])
    const prs = [...new Map([...authored, ...requested].map(pr => [pr.pullRequestId, pr])).values()]
    const results: PullRequest[] = []
    for (const pr of prs) {
      const [pipelines, threads] = await Promise.all([this.listPipelinesForPr(pr.pullRequestId), this.threads(pr.pullRequestId).catch(() => [])])
      results.push(this.normalize(pr, user, summaryStatus(pipelines.map(build => build.status)), threads.reduce((count, thread) => count + thread.comments.length, 0)))
    }
    return results
  }

  async findBranch(branch: string): Promise<PullRequest | null> {
    const pr = (await this.pulls(`searchCriteria.sourceRefName=${encode(`refs/heads/${branch}`)}`))[0]
    if (!pr) return null
    const [user, pipelines] = await Promise.all([this.user(), this.listPipelinesForPr(pr.pullRequestId)])
    return this.normalize(pr, user, summaryStatus(pipelines.map(build => build.status)))
  }

  async findActivePullRequest(id: number): Promise<PullRequest | null> {
    const pr = await this.api<AzurePr>(this.pr(id))
    if (pr.status !== 'active') return null
    const [user, pipelines] = await Promise.all([this.user(), this.listPipelinesForPr(id)])
    return this.normalize(pr, user, summaryStatus(pipelines.map(build => build.status)))
  }

  private async threads(id: number): Promise<ReviewThread[]> {
    const response = await this.api<Page<AzureThread>>(`${this.pr(id)}/threads`)
    return response.value.flatMap(thread => {
      const comments = (thread.comments ?? []).filter(comment => !comment.isDeleted && comment.commentType !== 'system')
      if (thread.isDeleted || !comments.length) return []
      const context = thread.threadContext
      const line = context?.rightFileStart?.line ?? context?.leftFileStart?.line
      return [{ id: String(thread.id), resolved: ['fixed', 'closed', 'wontFix', 'byDesign'].includes(thread.status),
        anchor: context && line ? { path: context.filePath.replace(/^\//, ''), line, side: context.rightFileStart ? 'RIGHT' : 'LEFT' } : null,
        comments: comments.map(comment => ({ id: String(comment.id), text: comment.content ?? '', author: comment.author?.displayName ?? '', date: comment.publishedDate }))
      }]
    })
  }

  private async files(pr: AzurePr): Promise<PullRequestDetail['files']> {
    const path = this.pr(pr.pullRequestId)
    const iterations = await this.api<Page<{ id: number; commonRefCommit?: { commitId: string } }>>(`${path}/iterations`)
    const latest = iterations.value.at(-1)
    if (!latest) return []
    const files: PullRequestDetail['files'] = []
    const head = pr.lastMergeSourceCommit?.commitId
    const base = latest.commonRefCommit?.commitId ?? pr.lastMergeTargetCommit?.commitId
    const source = pr.forkSource?.repository?.id ? `git/repositories/${encode(pr.forkSource.repository.id)}` : this.repo
    const content = async (repo: string, file: string, commit: string | undefined): Promise<string | null> => {
      if (!commit) return null
      const blob = await this.api<{ content?: string; contentMetadata?: { isBinary?: boolean } }>(`${repo}/items?path=${encode(file)}&includeContent=true&includeContentMetadata=true&versionDescriptor.versionType=commit&versionDescriptor.version=${encode(commit)}`).catch(() => null)
      return blob?.contentMetadata?.isBinary || blob?.content === undefined ? null : blob.content
    }
    for (let skip = 0; ; ) {
      const changes = await this.api<{ changeEntries: { item: { path: string }; originalPath?: string; changeType: string }[]; nextSkip?: number }>(
        `${path}/iterations/${latest.id}/changes?$compareTo=0&$top=100&$skip=${skip}`)
      for (const change of changes.changeEntries) {
        const file = change.item.path
        const types = change.changeType.toLowerCase().split(/,\s*/)
        const [before, after] = await Promise.all([
          types.includes('add') ? '' : content(this.repo, change.originalPath ?? file, base),
          types.includes('delete') ? '' : content(source, file, head)
        ])
        files.push({ path: file.replace(/^\//, ''), patch: before === null || after === null ? '' : textPatch(before, after) })
      }
      if (!changes.nextSkip || changes.nextSkip <= skip) return files
      skip = changes.nextSkip
    }
  }

  async getPullRequest(id: number): Promise<PullRequestDetail> {
    const [pr, user, threads, pipelines] = await Promise.all([
      this.api<AzurePr>(this.pr(id)), this.user(), this.threads(id), this.listPipelinesForPr(id)
    ])
    return { ...this.normalize(pr, user, summaryStatus(pipelines.map(build => build.status)), threads.reduce((count, thread) => count + thread.comments.length, 0)),
      threads, pipelines, files: await this.files(pr) }
  }

  async replyToThread(id: number, thread: string, text: string): Promise<void> {
    const path = `${this.pr(id)}/threads/${encode(thread)}`
    const record = await this.api<AzureThread>(path)
    const parent = record.comments.find(comment => !comment.isDeleted)?.id
    if (!parent) throw new DevopsError('unavailable', 'This thread no longer has a reply target.')
    await this.api(`${path}/comments`, 'POST', { parentCommentId: parent, content: text, commentType: 1 })
  }

  async createThread(id: number, anchor: LineAnchor | null, text: string): Promise<void> {
    const position = anchor ? { line: anchor.line, offset: 1 } : null
    const threadContext = anchor ? { filePath: `/${anchor.path}`, ...(anchor.side === 'RIGHT'
      ? { rightFileStart: position, rightFileEnd: position } : { leftFileStart: position, leftFileEnd: position }) } : undefined
    await this.api(`${this.pr(id)}/threads`, 'POST', { comments: [{ parentCommentId: 0, content: text, commentType: 1 }], status: 1, threadContext })
  }

  async resolveThread(id: number, thread: string): Promise<void> {
    await this.api(`${this.pr(id)}/threads/${encode(thread)}`, 'PATCH', { status: 'fixed' })
  }

  async submitReview(id: number, vote: ReviewVote, text: string, comments: (LineAnchor & { text: string })[], headSha?: string): Promise<void> {
    if (comments.length && headSha) {
      const pull = await this.api<AzurePr>(this.pr(id))
      if (pull.lastMergeSourceCommit?.commitId !== headSha) throw new DevopsError('unavailable', 'The PR changed. Check the new diff before submitting line comments.')
    }
    if (vote !== 'comment') {
      const user = await this.user()
      await this.api(`${this.pr(id)}/reviewers/${encode(user.id)}`, 'PUT', { vote: votes[vote] })
    }
    if (text) await this.createThread(id, null, text)
    for (const comment of comments) await this.createThread(id, comment, comment.text)
  }

  private async prBuilds(id: number): Promise<Build[]> {
    const result = await this.api<Page<Build>>(`build/builds?branchName=${encode(`refs/pull/${id}/merge`)}&queryOrder=queueTimeDescending&$top=50`)
    const definitions = new Set<number>()
    return result.value.filter(build => {
      if (definitions.has(build.definition.id)) return false
      definitions.add(build.definition.id)
      return true
    })
  }

  async listPipelinesForPr(id: number): Promise<Pipeline[]> {
    const [builds, statuses] = await Promise.all([
      this.prBuilds(id).catch(() => []),
      this.api<Page<{ id: number; state: string; context: { name: string } }>>(`${this.pr(id)}/statuses`).then(response => response.value).catch(() => [])
    ])
    const names = new Set<string>()
    return [
      ...builds.map(build => ({ id: String(build.id), name: `${build.definition.name} #${build.buildNumber}`, status: buildStatus(build), rerunnable: build.status === 'completed' })),
      ...statuses.filter(entry => {
        if (names.has(entry.context.name)) return false
        names.add(entry.context.name)
        return true
      }).map(entry => ({ id: `status-${entry.id}`, name: entry.context.name, rerunnable: false,
        status: ({ succeeded: 'passed', failed: 'failed', error: 'failed', pending: 'running' } as Record<string, PipelineStatus>)[entry.state] ?? 'unknown' }))
    ]
  }

  async rerunPipeline(id: number, pipeline: string): Promise<void> {
    const build = (await this.prBuilds(id)).find(candidate => String(candidate.id) === pipeline && candidate.status === 'completed')
    if (!build) throw new DevopsError('unavailable', 'This pipeline run is no longer available.')
    await this.api('build/builds', 'POST', { definition: { id: build.definition.id }, sourceBranch: build.sourceBranch,
      sourceVersion: build.sourceVersion, templateParameters: build.templateParameters, parameters: build.parameters })
  }

  async myWorkItems(): Promise<WorkItem[]> {
    const base = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @Project AND [System.AssignedTo] = @Me AND [System.State] <> 'Closed'"
    const project = await this.api<{ defaultTeam?: { id: string } }>(`projects/${encode(this.remote.project)}`, 'GET', undefined, true).catch(() => null)
    const team = project?.defaultTeam?.id
    const query = (statement: string): Promise<{ workItems: { id: number }[] }> => this.api('wit/wiql?$top=100', 'POST', { query: statement }, false, '7.1', team)
    const result = await query(`${base} AND [System.IterationPath] = @CurrentIteration ORDER BY [System.ChangedDate] DESC`)
      .catch(error => {
        if (error instanceof DevopsError && error.state === 'unavailable') return query(`${base} ORDER BY [System.ChangedDate] DESC`)
        throw error
      })
    if (!result.workItems.length) return []
    const batch = await this.api<Page<AzureItem>>('wit/workitemsbatch', 'POST', { ids: result.workItems.map(item => item.id) })
    return batch.value.map(item => this.item(item))
  }

  private item(item: AzureItem): WorkItem {
    return { id: item.id, title: item.fields['System.Title'] ?? '', state: item.fields['System.State'] ?? '', iteration: item.fields['System.IterationPath'],
      description: plainText(item.fields['System.Description'] ?? ''), criteria: plainText(item.fields['Microsoft.VSTS.Common.AcceptanceCriteria'] ?? '') }
  }

  async getWorkItem(id: number): Promise<WorkItem> { return this.item(await this.api<AzureItem>(`wit/workitems/${id}`)) }

  async deployments(): Promise<Deployment[]> {
    const environments = await this.api<Page<{ id: number; name: string }>>('pipelines/environments?$top=30', 'GET', undefined, false, '7.2-preview.1')
    const repo = await this.api<{ id: string }>(this.repo)
    const deployments: Deployment[] = []
    for (const environment of environments.value) {
      const history = await this.api<Page<{ owner?: { id: number }; result?: string }>>(
        `pipelines/environments/${environment.id}/environmentdeploymentrecords?$top=10`, 'GET', undefined, false, '7.2-preview.1').catch(() => null)
      for (const record of history?.value ?? []) {
        if (!record.owner?.id) continue
        const build = await this.api<Build>(`build/builds/${record.owner.id}`).catch(() => null)
        if (build?.repository?.id !== repo.id || record.result !== 'succeeded') continue
        deployments.push({ environment: environment.name, branch: branchName(build.sourceBranch), status: record.result ?? 'Unknown' })
        break
      }
    }
    return deployments
  }
}
