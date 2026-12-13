import type { AccountStatus, Deployment, LineAnchor, Pipeline, PipelineStatus, PullRequest, PullRequestDetail, ReviewerVote, ReviewThread, ReviewVote, BoardScope, WorkItem } from '../../shared/devops'
import { runAzure, TOKEN_ARGS, type AzureRunner } from './azureCli'
import { branchName, DevopsError, summaryStatus, unavailableNote, type DevopsProvider } from './provider'
import type { AzureRemote } from './remote'
import { textPatch } from './textPatch'
import { pullRequestIdsFromRelations } from '../../shared/boardLinks'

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
type AzureItem = { id: number; fields: Record<string, string> & { 'System.AssignedTo'?: unknown }; relations?: { rel?: string; url?: string }[] }
const BOARD_LIMIT = 200
/** At most this many pull requests are read at once, so the board fills quickly without flooding the server. */
const PR_CONCURRENCY = 6
interface Page<T> { value: T[] }
const encode = encodeURIComponent
const maxFileBytes = 500_000
const maxItemResponseBytes = maxFileBytes + 64 * 1024
const maxDiffFiles = 100
const tooLarge = Symbol('tooLarge')
const mergeRef = (id: number): string => `refs/pull/${id}/merge`
const votes: Record<ReviewVote, number> = { approve: 10, requestChanges: -10, comment: 0 }
const normalizeVote = (vote: number): ReviewerVote => vote >= 5 ? 'approve' : vote === -5 ? 'waitingForAuthor' : vote < 0 ? 'requestChanges' : 'waiting'
const buildStatus = (build: Build): PipelineStatus => {
  if (build.status !== 'completed') return build.status === 'cancelling' ? 'unknown' : 'running'
  return build.result === 'succeeded' ? 'passed' : ['failed', 'partiallySucceeded'].includes(build.result ?? '') ? 'failed' : 'unknown'
}
const plainText = (html: string): string => html
  .replace(/<(?:br\b[^>]*|\/(?:p|div|li|tr|h[1-6]))>/gi, '\n').replace(/<\/t[dh]>/gi, '  ').replace(/<li\b[^>]*>/gi, '- ').replace(/<[^>]*>/g, '')
  .replace(/&(?:nbsp|lt|gt|quot|apos|amp|#39);/g, value => ({
    '&nbsp;': ' ', '&lt;': '<', '&gt;': '>', '&quot;': '"', '&apos;': "'", '&amp;': '&', '&#39;': "'"
  })[value] ?? value)
  // Azure wraps every word of pasted text in its own block: keep one blank line between paragraphs at most.
  .split('\n').map(line => line.replace(/\s+/g, ' ').trim()).join('\n').replace(/\n{3,}/g, '\n\n').trim()

async function limitedText(response: Response, limit: number): Promise<string | undefined> {
  if (!response.body) return ''
  const reader = response.body.getReader()
  const decoder = new TextDecoder()
  let bytes = 0
  let text = ''
  for (;;) {
    const { done, value } = await reader.read()
    if (done) return text + decoder.decode()
    bytes += value.byteLength
    if (bytes > limit) {
      await reader.cancel()
      return undefined
    }
    text += decoder.decode(value, { stream: true })
  }
}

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
  private repositoryId?: Promise<string>
  private readonly credentials: AzureCredentials
  constructor(readonly remote: AzureRemote, run: AzureRunner = runAzure, private readonly request: (url: URL, init: RequestInit) => Promise<Response> = fetch, private readonly token?: string, credentials?: AzureCredentials) {
    this.credentials = credentials ?? new AzureCredentials(run)
  }

  private get repo(): string { return `git/repositories/${encode(this.remote.repo)}` }
  private pr(id: number): string { return `${this.repo}/pullRequests/${id}` }

  private async api<T>(path: string, method = 'GET', body?: unknown, organization = false, version = '7.1', maxBytes?: number): Promise<T> {
    const { org, project } = this.remote
    const scope = organization ? '' : `/${encode(project)}`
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
      if ([203, 301, 302, 401].includes(response.status)) throw new DevopsError('signedOut',
        this.token ? 'The saved token is invalid or expired.' : 'Sign in to Azure DevOps and check again.')
      if (response.status === 403 || response.status === 404) throw new DevopsError('missingPermission', 'Azure DevOps denied access to this resource.')
      if (!response.ok) throw new DevopsError('unavailable', 'Azure DevOps could not complete the request.')
      if (response.status === 204) return undefined as T
      const text = maxBytes === undefined ? await response.text() : await limitedText(response, maxBytes)
      if (text === undefined) throw tooLarge
      return text ? JSON.parse(text) as T : undefined as T
    }
  }

  private repoId(): Promise<string> {
    this.repositoryId ??= this.api<{ id: string }>(this.repo).then(repo => {
      if (!repo?.id) throw new DevopsError('unavailable', 'The Azure repository ID is unavailable.')
      return repo.id
    }).catch(error => {
      this.repositoryId = undefined
      throw error
    })
    return this.repositoryId
  }

  private user(): Promise<Identity> {
    this.identity ??= this.api<{ authenticatedUser: Identity }>('connectionData', 'GET', undefined, true, '7.1-preview').then(data => data.authenticatedUser).catch(error => {
      this.identity = undefined
      throw error
    })
    return this.identity
  }

  async status(): Promise<AccountStatus> {
    const base = { provider: 'azure' as const, host: this.remote.host, org: this.remote.org || undefined, hasToken: !!this.token }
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
      await this.repoId()
      return { ...base, state: 'connected', account: user.providerDisplayName ?? user.displayName, via: this.token ? 'token' : 'cli' }
    } catch (error) {
      const state = error instanceof DevopsError ? error.state : 'unavailable'
      return { ...base, state, ...(state === 'signedOut' ? this.token ? { invalidToken: true } : { command: 'az login' } : {}) }
    }
  }

  private normalize(pr: AzurePr, user: Identity, pipeline: PipelineStatus, newComments = 0, threads: ReviewThread[] = []): PullRequest {
    const { org, project, repo } = this.remote
    return {
      id: pr.pullRequestId, title: pr.title, description: pr.description ?? '',
      url: `https://dev.azure.com/${encode(org)}/${encode(project)}/_git/${encode(repo)}/pullrequest/${pr.pullRequestId}`,
      author: pr.createdBy.displayName ?? pr.createdBy.providerDisplayName ?? '', isMine: pr.createdBy.id === user.id, branch: branchName(pr.sourceRefName), target: branchName(pr.targetRefName),
      headSha: pr.lastMergeSourceCommit?.commitId ?? '', pipeline,
      reviewers: (pr.reviewers ?? []).map(reviewer => ({ name: reviewer.displayName ?? '', vote: normalizeVote(reviewer.vote), isMe: reviewer.id === user.id })),
      // Azure lists the author as a reviewer on some policies: your own pull request never waits on your review.
      waitingOnMe: pr.createdBy.id !== user.id && (pr.reviewers ?? []).some(reviewer => reviewer.id === user.id && reviewer.vote === 0), newComments,
      lastCommentByMe: lastWordIsMine(threads, user.displayName ?? user.providerDisplayName ?? ''),
      unreadSinceMine: threads.filter(thread => !thread.resolved).reduce((count, thread) => {
        const userName = user.displayName ?? user.providerDisplayName
        const own = thread.comments.map((comment, index) => comment.author === userName ? index : -1).reduce((last, index) => Math.max(last, index), -1)
        return count + thread.comments.slice(own + 1).filter(comment => comment.author !== userName).length
      }, 0)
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
    return mapLimit(prs, PR_CONCURRENCY, async pr => {
      const [{ pipelines, threads, notices }, linked] = await Promise.all([this.reviewStatus(pr.pullRequestId), this.linkedWorkItems(pr.pullRequestId)])
      return { ...this.normalize(pr, user, summaryStatus(pipelines.map(build => build.status)), threads.reduce((count, thread) => count + thread.comments.length, 0), threads), notices: [...notices, ...linked.notices], workItems: linked.items }
    })
  }

  /** The stories a pull request links to; a failed lookup hides the links and adds a notice (the same words for every pull request, so a refresh shows it once). */
  private async linkedWorkItems(id: number): Promise<{ items: { id: number }[]; notices: string[] }> {
    try {
      const linked = await this.api<Page<{ id: string }>>(`${this.pr(id)}/workitems`)
      return { items: linked.value.map(item => ({ id: Number(item.id) })).filter(item => item.id > 0), notices: [] }
    } catch (error) {
      return { items: [], notices: [unavailableNote(error, 'Linked work items', 'Work Items read')] }
    }
  }

  async findBranch(branch: string): Promise<PullRequest | null> {
    const pr = (await this.pulls(`searchCriteria.sourceRefName=${encode(`refs/heads/${branch}`)}`))[0]
    if (!pr) return null
    const [user, { pipelines, notices }] = await Promise.all([this.user(), this.pipelineStatus(pr.pullRequestId)])
    return { ...this.normalize(pr, user, summaryStatus(pipelines.map(build => build.status))), notices }
  }

  async findActivePullRequest(id: number): Promise<PullRequest | null> {
    const pr = await this.api<AzurePr>(this.pr(id))
    if (pr.status !== 'active') return null
    const [user, { pipelines, notices }] = await Promise.all([this.user(), this.pipelineStatus(id)])
    return { ...this.normalize(pr, user, summaryStatus(pipelines.map(build => build.status))), notices }
  }

  async listThreads(id: number): Promise<ReviewThread[]> {
    const response = await this.api<Page<AzureThread>>(`${this.pr(id)}/threads`)
    return response.value.map(thread => this.thread(thread)).filter(thread => thread !== undefined)
  }

  async getThread(id: number, threadId: string): Promise<ReviewThread | undefined> {
    if (!/^\d+$/.test(threadId)) return undefined
    return this.thread(await this.api<AzureThread>(`${this.pr(id)}/threads/${encode(threadId)}`))
  }

  private thread(thread: AzureThread): ReviewThread | undefined {
    const comments = (thread.comments ?? []).filter(comment => !comment.isDeleted && comment.commentType !== 'system')
    if (thread.isDeleted || !comments.length) return undefined
    const context = thread.threadContext
    const line = context?.rightFileStart?.line ?? context?.leftFileStart?.line
    return { id: String(thread.id), resolved: ['fixed', 'closed', 'wontFix', 'byDesign'].includes(thread.status),
      anchor: context?.filePath && line ? { path: context.filePath.replace(/^\//, ''), line, side: context.rightFileStart ? 'RIGHT' : 'LEFT' } : null,
      comments: comments.map(comment => ({ id: String(comment.id), text: comment.content ?? '', author: comment.author?.displayName ?? comment.author?.providerDisplayName ?? '', date: comment.publishedDate }))
    }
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
    const content = async (repo: string, file: string, commit: string | undefined): Promise<string | typeof tooLarge | null> => {
      if (!commit) return null
      try {
        // Allow room for JSON metadata and escapes without buffering arbitrarily large files.
        const blob = await this.api<{ content?: string; contentMetadata?: { isBinary?: boolean } }>(
          `${repo}/items?path=${encode(file)}&includeContent=true&includeContentMetadata=true&versionDescriptor.versionType=commit&versionDescriptor.version=${encode(commit)}`,
          'GET', undefined, false, '7.1', maxItemResponseBytes)
        if (blob?.contentMetadata?.isBinary || blob?.content === undefined) return null
        return Buffer.byteLength(blob.content) > maxFileBytes ? tooLarge : blob.content
      } catch (error) {
        return error === tooLarge ? tooLarge : null
      }
    }
    for (let skip = 0; ; ) {
      const changes = await this.api<{ changeEntries: { item: { path: string }; originalPath?: string; changeType: string }[]; nextSkip?: number }>(
        `${path}/iterations/${latest.id}/changes?$compareTo=0&$top=100&$skip=${skip}`)
      // Two files at a time, with at most two content requests per file.
      for (let start = 0; start < changes.changeEntries.length; start += 2) {
        const offset = files.length
        const batch = await Promise.all(changes.changeEntries.slice(start, start + 2).map(async (change, index) => {
          const file = change.item.path
          const path = file.replace(/^\//, '')
          if (offset + index >= maxDiffFiles) return { path, patch: '', tooLarge: true }
          const types = change.changeType.toLowerCase().split(/,\s*/)
          const [before, after] = await Promise.all([
            types.includes('add') ? '' : content(this.repo, change.originalPath ?? file, base),
            types.includes('delete') ? '' : content(source, file, head)
          ])
          if (before === tooLarge || after === tooLarge) return { path, patch: '', tooLarge: true }
          return { path, patch: before === null || after === null ? '' : textPatch(before, after) }
        }))
        files.push(...batch)
      }
      if (!changes.nextSkip || changes.nextSkip <= skip) return files
      skip = changes.nextSkip
    }
  }

  async getPullRequest(id: number, includeFiles = true): Promise<PullRequestDetail> {
    const [pr, user, { threads, pipelines, notices }] = await Promise.all([
      this.api<AzurePr>(this.pr(id)), this.user(), this.reviewStatus(id)
    ])
    return { ...this.normalize(pr, user, summaryStatus(pipelines.map(build => build.status)), threads.reduce((count, thread) => count + thread.comments.length, 0), threads),
      threads, pipelines, notices, files: includeFiles ? await this.files(pr) : [] }
  }

  private async reviewStatus(id: number) {
    const [pipeline, threads] = await Promise.all([
      this.pipelineStatus(id),
      this.listThreads(id).then(threads => ({ threads, notices: [] as string[] }),
        error => ({ threads: [], notices: [unavailableNote(error, 'Review threads', 'Code read')] }))
    ])
    return { pipelines: pipeline.pipelines, threads: threads.threads, notices: [...pipeline.notices, ...threads.notices] }
  }

  async replyToThread(id: number, thread: string, text: string, validated?: ReviewThread): Promise<void> {
    const path = `${this.pr(id)}/threads/${encode(thread)}`
    const record = validated ?? await this.getThread(id, thread)
    const parent = Number(record?.comments[0]?.id)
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
    const result = await this.api<Page<Build>>(`build/builds?branchName=${encode(mergeRef(id))}&repositoryId=${encode(await this.repoId())}&repositoryType=TfsGit&queryOrder=queueTimeDescending&$top=50`)
    const definitions = new Set<number>()
    return result.value.filter(build => {
      if (definitions.has(build.definition.id)) return false
      definitions.add(build.definition.id)
      return true
    })
  }

  private async pipelineStatus(id: number): Promise<{ pipelines: Pipeline[]; notices: string[] }> {
    const [builds, statuses] = await Promise.all([
      this.prBuilds(id).then(value => ({ value, notices: [] as string[] }),
        error => ({ value: [], notices: [unavailableNote(error, 'Builds', 'Build read')] })),
      this.api<Page<{ id: number; state: string; context: { name: string } }>>(`${this.pr(id)}/statuses`).then(
        response => ({ value: response.value, notices: [] as string[] }),
        error => ({ value: [], notices: [unavailableNote(error, 'PR statuses', 'Code read')] }))
    ])
    const names = new Set<string>()
    const pipelines = [
      ...builds.value.map(build => ({ id: String(build.id), name: `${build.definition.name} #${build.buildNumber}`, status: buildStatus(build), rerunnable: build.status === 'completed' })),
      ...statuses.value.filter(entry => {
        if (names.has(entry.context.name)) return false
        names.add(entry.context.name)
        return true
      }).map(entry => ({ id: `status-${entry.id}`, name: entry.context.name, rerunnable: false,
        status: ({ succeeded: 'passed', failed: 'failed', error: 'failed', pending: 'running' } as Record<string, PipelineStatus>)[entry.state] ?? 'unknown' }))
    ]
    return { pipelines, notices: [...builds.notices, ...statuses.notices] }
  }

  async listPipelinesForPr(id: number): Promise<Pipeline[]> { return (await this.pipelineStatus(id)).pipelines }

  async rerunPipeline(id: number, pipeline: string): Promise<void> {
    const [builds, pr] = await Promise.all([this.prBuilds(id), this.api<AzurePr>(this.pr(id))])
    const build = builds.find(candidate => String(candidate.id) === pipeline && candidate.status === 'completed')
    if (!build) throw new DevopsError('unavailable', 'This pipeline run is no longer available.')
    const sourceVersion = pr.lastMergeSourceCommit?.commitId
    if (!sourceVersion) throw new DevopsError('unavailable', 'The current pull request commit is unavailable.')
    await this.api('build/builds', 'POST', { definition: { id: build.definition.id }, sourceBranch: mergeRef(id),
      sourceVersion, templateParameters: build.templateParameters, parameters: build.parameters })
  }

  async myWorkItems(): Promise<WorkItem[]> {
    const base = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @Project AND [System.AssignedTo] = @Me AND [System.State] NOT IN ('Closed','Done','Removed')"
    const query = (statement: string): Promise<{ workItems: { id: number }[] }> => this.api('wit/wiql?$top=100', 'POST', { query: statement })
    const result = await query(`${base} AND [System.IterationPath] = @CurrentIteration ORDER BY [System.ChangedDate] DESC`)
      .catch(error => {
        if (error instanceof DevopsError && error.state === 'unavailable') return query(`${base} ORDER BY [System.ChangedDate] DESC`)
        throw error
      })
    if (!result.workItems.length) return []
    const batch = await this.api<Page<AzureItem>>('wit/workitemsbatch', 'POST', { ids: result.workItems.map(item => item.id) })
    const byId = new Map(batch.value.map(item => [item.id, this.item(item)]))
    return result.workItems.flatMap(({ id }) => byId.get(id) ?? [])
  }

  private item(item: AzureItem, withText = true): WorkItem {
    const { org, project } = this.remote
    const text = (field: string): string => withText ? plainText(item.fields[field] ?? '') : ''
    return { id: item.id, title: item.fields['System.Title'] ?? '', state: item.fields['System.State'] ?? '', iteration: item.fields['System.IterationPath'],
      type: item.fields['System.WorkItemType'], url: `https://dev.azure.com/${encode(org)}/${encode(project)}/_workitems/edit/${item.id}`,
      description: text('System.Description'), criteria: text('Microsoft.VSTS.Common.AcceptanceCriteria') }
  }

  async boardWorkItems(scope: BoardScope): Promise<WorkItem[]> {
    const base = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @Project AND [System.State] NOT IN ('Closed','Done','Removed')"
      + " AND [System.WorkItemType] NOT IN ('Epic','Feature','Test Case','Test Plan','Test Suite','Shared Steps')"
    const sprint = scope === 'sprint' ? ' AND [System.IterationPath] = @CurrentIteration' : ''
    const [user, result] = await Promise.all([this.user(),
      this.api<{ workItems: { id: number }[] }>(`wit/wiql?$top=${BOARD_LIMIT}`, 'POST', { query: `${base}${sprint} ORDER BY [System.ChangedDate] DESC` })])
    if (!result.workItems.length) return []
    // workitemsbatch refuses `fields` together with `$expand`, so the board asks for relations and every field, then drops the long text.
    const batch = await this.api<Page<AzureItem>>('wit/workitemsbatch', 'POST', { ids: result.workItems.map(item => item.id), $expand: 'relations' })
    return batch.value.map(item => {
      const assigned = item.fields['System.AssignedTo'] as Identity | string | undefined
      const person = typeof assigned === 'object' && assigned ? assigned : undefined
      const pullRequests = pullRequestIdsFromRelations(item.relations).map(id => ({ id }))
      return { ...this.item(item, false), pullRequests, assignedTo: person?.displayName ?? (typeof assigned === 'string' ? assigned.replace(/\s*<[^>]*>$/, '') : ''), mine: !!person && person.id === user.id }
    })
  }

  async getWorkItem(id: number): Promise<WorkItem> { return this.item(await this.api<AzureItem>(`wit/workitems/${id}`)) }

  async deployments(): Promise<Deployment[]> {
    const withNotice = (section: string, permission: string) => (error: unknown): never => {
      throw new DevopsError(error instanceof DevopsError ? error.state : 'unavailable', unavailableNote(error, section, permission))
    }
    const [environments, repoId] = await Promise.all([
      this.api<Page<{ id: number; name: string }>>('distributedtask/environments?$top=30', 'GET', undefined, false, '7.1-preview.1')
        .catch(withNotice('Environments', 'Environment read')),
      this.repoId().catch(withNotice('Deployment repositories', 'Code read'))
    ])
    const deployments: Deployment[] = []
    for (const environment of environments.value) {
      type Record = { owner?: { id: number }; result?: string }
      const history = await this.api<Page<Record> | Record[]>(
        `distributedtask/environments/${environment.id}/environmentdeploymentrecords?top=10`).catch(withNotice('Deployment history', 'Environment read'))
      const records = (Array.isArray(history) ? history : history.value).filter(record => record.owner?.id && record.result === 'succeeded')
      if (records.length === 0) continue
      // One request per environment; a build that is gone or in another project is simply absent from the answer.
      const ids = [...new Set(records.map(record => record.owner!.id))].join(',')
      const builds = await this.api<Page<Build>>(`build/builds?buildIds=${ids}`).catch(withNotice('Deployment build details', 'Build read'))
      const byId = new Map(builds.value.map(build => [build.id, build]))
      const latest = records.map(record => ({ record, build: byId.get(record.owner!.id) })).find(({ build }) => build?.repository?.id === repoId)
      if (latest?.build) deployments.push({ environment: environment.name, branch: branchName(latest.build.sourceBranch), status: latest.record.result ?? 'Unknown' })
    }
    return deployments
  }
}

/** True when I commented somewhere and every thread I took part in ends with my comment. */
/** Runs `run` over `items` with at most `limit` in flight, keeping their order. */
async function mapLimit<T, R>(items: readonly T[], limit: number, run: (item: T) => Promise<R>): Promise<R[]> {
  const results: R[] = new Array(items.length)
  let next = 0
  const worker = async (): Promise<void> => {
    while (next < items.length) {
      const index = next++
      results[index] = await run(items[index])
    }
  }
  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, worker))
  return results
}

function lastWordIsMine(threads: ReviewThread[], me: string): boolean {
  const mine = threads.filter(thread => !!me && thread.comments.some(comment => comment.author === me))
  return mine.length > 0 && mine.every(thread => thread.comments.at(-1)?.author === me)
}
