import { describe, expect, it, vi } from 'vitest'
import { parseDevopsRemote } from '../../src/main/devops/remote'
import { GithubProvider } from '../../src/main/devops/github'
import { AzureProvider } from '../../src/main/devops/azure'
import { applyAction } from '../../src/main/devops/runtime'
import github from './fixtures/devops/github.json'
import azure from './fixtures/devops/azure.json'

vi.mock('electron', () => ({ ipcMain: {}, safeStorage: {} }))

const gh = { kind: 'github', host: 'github.com', owner: 'team', repo: 'app' } as const
const az = { kind: 'azure', host: 'dev.azure.com', org: 'team', project: 'Project One', repo: 'App' } as const

describe('DevOps remotes', () => {
  it('parses GitHub, Enterprise, and Azure HTTPS and SSH remotes', () => {
    expect(parseDevopsRemote('git@github.com:team/app.git')).toEqual(gh)
    expect(parseDevopsRemote('https://code.example.com/team/app.git', ['code.example.com'])).toMatchObject({ kind: 'github', host: 'code.example.com' })
    expect(parseDevopsRemote('https://user@dev.azure.com/team/Project%20One/_git/App')).toEqual(az)
    expect(parseDevopsRemote('git@ssh.dev.azure.com:v3/team/Project%20One/App')).toEqual(az)
    expect(parseDevopsRemote('https://team.visualstudio.com/DefaultCollection/Project%20One/_git/App')).toEqual(az)
    expect(parseDevopsRemote('https://dev.azure.com/team/_git/App')).toEqual({ ...az, project: 'App' })
    expect(parseDevopsRemote('https://team.visualstudio.com/_git/App')).toEqual({ ...az, project: 'App' })
  })

  it('ignores unknown and malformed remotes', () => {
    for (const remote of ['C:/repo', 'https://github.com.example.com/team/app', 'https://github.com/team/%2fapp', 'https://dev.azure.com/team/project/App',
      'https://github.com/team/...git', 'https://github.com/...git/app', 'https://github.com/-team/app', 'https://github.com/team/-app.git',
      'https://github.com/ignored/../team/app', 'https://-team.visualstudio.com/_git/App']) {
      expect(parseDevopsRemote(remote)).toBeNull()
    }
  })
})

describe('DevOps providers', () => {
  it('reads GitHub PRs and submits reviews through gh api', async () => {
    const run = vi.fn(async (_cwd: string, args: readonly string[]) => ({
      ok: true, missing: false, message: '',
      stdout: JSON.stringify(args.includes('user') ? { login: 'sam' } : args.includes('graphql') ? github : {})
    }))
    const provider = new GithubProvider(gh, '.', run)
    expect(await provider.status()).toMatchObject({ state: 'connected', account: 'sam' })
    expect(await provider.listMyPullRequests()).toMatchObject([{ id: 42, title: 'Fix retry', pipeline: 'failed', waitingOnMe: true }])
    await expect(provider.submitReview(42, 'requestChanges', '   ', [])).rejects.toThrow('Add an overall comment or a line draft before requesting changes.')
    await provider.submitReview(42, 'approve', '', [])
    expect(run.mock.calls.at(-1)?.[1]).toContain('repos/team/app/pulls/42/reviews')
  })

  it('reads GitHub file hunks, review bodies, threads and Actions runs', async () => {
    const bodies: unknown[] = []
    const run = vi.fn(async (_cwd: string, args: readonly string[], _timeout?: number, options?: { json?: unknown }) => {
      const route = args[5]
      let response: unknown = {}
      if (route === 'user') response = { login: 'sam' }
      else if (route?.includes('/files?')) response = github.files
      else if (route?.includes('/reviews?')) response = github.review
      else if (route?.includes('/issues/42/comments?')) response = []
      else if (route?.includes('/actions/runs?')) response = github.actions
      else if (route?.includes('/check-runs?')) response = { check_runs: [] }
      else if (route?.endsWith('/pulls/42')) response = { head: { sha: 'a'.repeat(40) } }
      else if (route === 'graphql') {
        bodies.push(options?.json)
        const query = (options?.json as { query: string }).query
        response = { data: { repository: { pullRequest: query.includes('reviewThreads(first:50')
          ? { reviewThreads: { nodes: [github.thread, { ...github.thread, id: 'PRRT_8', line: null, originalLine: 7 }] } } : github.data.repository.pullRequests.nodes[0] } } }
      }
      return { ok: true, missing: false, stdout: JSON.stringify(response), message: '' }
    })
    const provider = new GithubProvider(gh, '.', run)
    const pull = await provider.getPullRequest(42)
    expect(pull.files).toEqual([{ path: 'src/app.ts', patch: github.files[0].patch }])
    expect(pull.pipelines).toMatchObject([{ id: '27', status: 'failed', rerunnable: true }])
    expect(pull.threads).toMatchObject([{ anchor: null, comments: [{ text: 'Check the retry contract.' }] },
      { id: 'PRRT_7', anchor: { path: 'src/app.ts', line: 4, side: 'RIGHT' } },
      { id: 'PRRT_8', outdated: true, anchor: { path: 'src/app.ts', line: 7, side: 'RIGHT' } }])
    await provider.replyToThread(42, 'PRRT_7', 'Added coverage.')
    expect(bodies.at(-1)).toMatchObject({ variables: { id: 'PRRT_7', body: 'Added coverage.' } })
  })

  it('caches Azure CLI credentials and sends review votes to the authenticated reviewer', async () => {
    const run = vi.fn(async (args: readonly string[]) => ({
      ok: true, missing: false, message: '', stdout: args.includes('get-access-token') ? 'fixture-token' : 'sam@example.com'
    }))
    const request = vi.fn(async (url: URL, _init: RequestInit) => {
      const endpoint = url.pathname.split('/').at(-1)
      const records = endpoint === 'connectionData' ? azure.connection : endpoint === 'pullRequests' ? {
        value: azure.pulls.value.map(pr => ({ ...pr, reviewers: [...pr.reviewers, { id: 'maya-id', displayName: 'Maya', vote: -5 }] }))
      }
        : endpoint === 'threads' ? azure.threads : endpoint === 'statuses' ? azure.statuses : endpoint === 'App' ? { id: 'repo-guid' } : { value: [] }
      return new Response(JSON.stringify(records))
    })
    const provider = new AzureProvider(az, run, request)
    expect(await provider.status()).toMatchObject({ state: 'connected', account: 'Sam' })
    expect(await provider.listMyPullRequests()).toMatchObject([{ id: 42, title: 'Fix retry', isMine: false, waitingOnMe: true, pipeline: 'failed', newComments: 1,
      reviewers: [{ name: 'Sam', isMe: true, vote: 'waiting' }, { name: 'Maya', vote: 'waitingForAuthor' }] }])
    const builds = request.mock.calls.find(([url]) => url.pathname.endsWith('/build/builds'))?.[0]
    expect(builds?.searchParams.get('repositoryId')).toBe('repo-guid')
    expect(builds?.searchParams.get('repositoryType')).toBe('TfsGit')
    await provider.submitReview(42, 'requestChanges', '', [])
    expect(request.mock.calls.at(-1)?.[0].pathname).toContain('/reviewers/sam-id')
    expect(request.mock.calls.at(-1)?.[1]).toMatchObject({ method: 'PUT', body: '{"vote":-10}' })
    expect(run).toHaveBeenCalledTimes(1)
    // connectionData is a preview resource on live organizations: plain 7.1 is refused with a 400.
    const connection = request.mock.calls.find(([url]) => url.pathname.endsWith('/connectionData'))?.[0]
    expect(connection?.searchParams.get('api-version')).toBe('7.1-preview')
  })

  it('reads deployments with one build request per environment and skips builds that are gone', async () => {
    const request = vi.fn(async (url: URL, _init: RequestInit) => {
      const path = url.pathname
      const body = path.endsWith('/distributedtask/environments') ? { value: [{ id: 7, name: 'Dev' }] }
        : path.endsWith('/environmentdeploymentrecords') ? { value: [{ owner: { id: 11 }, result: 'succeeded' }, { owner: { id: 12 }, result: 'succeeded' }, { owner: { id: 13 }, result: 'failed' }] }
        : path.endsWith('/build/builds') ? { value: [{ id: 12, sourceBranch: 'refs/heads/develop', repository: { id: 'repo-guid' } }] }
        : path.endsWith('/App') ? { id: 'repo-guid' } : { value: [] }
      return new Response(JSON.stringify(body))
    })
    const provider = new AzureProvider(az, undefined, request, 'fixture-token')
    expect(await provider.deployments()).toEqual([{ environment: 'Dev', branch: 'develop', status: 'succeeded' }])
    const buildCalls = request.mock.calls.filter(([url]) => url.pathname.includes('/build/builds'))
    expect(buildCalls).toHaveLength(1)
    expect(buildCalls[0][0].searchParams.get('buildIds')).toBe('11,12')
  })

  it('shapes Azure file blobs into hunks, reads work item criteria and anchors new threads', async () => {
    const run = vi.fn(async () => ({ ok: true, missing: false, message: '', stdout: 'fixture-token' }))
    const request = vi.fn(async (url: URL, _init: RequestInit) => {
      const endpoint = url.pathname.split('/').at(-1)
      let value: unknown = { value: [] }
      if (endpoint === 'connectionData') value = azure.connection
      else if (endpoint === '42') value = azure.pulls.value[0]
      else if (endpoint === 'threads') value = azure.threads
      else if (endpoint === 'statuses') value = azure.statuses
      else if (endpoint === 'iterations') value = azure.iterations
      else if (endpoint === 'changes') value = azure.changes
      else if (endpoint === 'items') value = url.searchParams.get('versionDescriptor.version')?.startsWith('a') ? azure.after : azure.before
      else if (endpoint === '19') value = azure.item
      return new Response(JSON.stringify(value))
    })
    const provider = new AzureProvider(az, run, request)
    const pull = await provider.getPullRequest(42)
    expect(pull.files).toEqual([{ path: 'src/app.ts', patch: '@@ -1,4 +1,4 @@\n first\n second\n third\n-return randomId()\n+return request.id' }])
    expect(pull.threads[0].anchor).toEqual({ path: 'src/app.ts', line: 4, side: 'RIGHT' })
    expect(await provider.getWorkItem(19)).toMatchObject({ description: 'Fix the retry case.', criteria: '- Reuse the key.' })
    await provider.createThread(42, { path: 'src/app.ts', line: 4, side: 'LEFT' }, 'Why change the key?')
    expect(JSON.parse(request.mock.calls.at(-1)?.[1].body as string)).toMatchObject({
      threadContext: { filePath: '/src/app.ts', leftFileStart: { line: 4 } }, comments: [{ content: 'Why change the key?' }]
    })
  })

  it('targets Azure PR-level replies and resolutions without fetching any diff data', async () => {
    const discussion = { ...azure.threads.value[0], threadContext: undefined }
    const request = vi.fn(async (url: URL, init: RequestInit) => {
      if (init.method !== 'GET') return new Response(null, { status: 204 })
      if (url.pathname.endsWith('/threads')) return Response.json({ value: [discussion] })
      if (url.pathname.endsWith('/threads/7')) return Response.json(discussion)
      throw new Error(`Unexpected Azure endpoint ${url.pathname}`)
    })
    const provider = new AzureProvider(az, undefined, request, 'fixture-token')
    await applyAction(provider, 42, { type: 'reply', threadId: '7', text: 'Thanks' })
    await applyAction(provider, 42, { type: 'resolve', threadId: '7' })
    expect(await provider.listThreads(42)).toMatchObject([{ id: '7', anchor: null }])
    expect(request.mock.calls.map(([url, init]) => [url.pathname.split('/pullRequests/42/')[1], init.method])).toEqual([
      ['threads/7', 'GET'], ['threads/7/comments', 'POST'], ['threads/7', 'GET'], ['threads/7', 'PATCH'], ['threads', 'GET']
    ])
  })

  it('limits Azure diff content to 100 files and four concurrent requests', async () => {
    let inFlight = 0
    let peak = 0
    const changes = Array.from({ length: 101 }, (_, index) => ({ item: { path: `/file-${index}` }, changeType: 'edit' }))
    const request = vi.fn(async (url: URL) => {
      switch (url.pathname.split('/').at(-1)) {
        case 'connectionData': return Response.json(azure.connection)
        case '42': return Response.json(azure.pulls.value[0])
        case 'App': return Response.json({ id: 'repo-guid' })
        case 'iterations': return Response.json(azure.iterations)
        case 'changes': return url.searchParams.get('$skip') === '0'
          ? Response.json({ changeEntries: changes.slice(0, 100), nextSkip: 100 })
          : Response.json({ changeEntries: changes.slice(100) })
        case 'items': {
          peak = Math.max(peak, ++inFlight)
          await new Promise(resolve => setTimeout(resolve, 1))
          inFlight--
          return Response.json({ content: url.searchParams.get('path') === '/file-0' ? 'a'.repeat(500_001) : 'a' })
        }
        default: return Response.json({ value: [] })
      }
    })
    const provider = new AzureProvider(az, undefined, request, 'fixture-token')
    const detail = await provider.getPullRequest(42)
    expect(detail.files).toHaveLength(101)
    expect(detail.files.filter(file => file.tooLarge).map(file => file.path)).toEqual(['file-0', 'file-100'])
    expect(peak).toBe(4)
    expect(request.mock.calls.filter(([url]) => url.pathname.endsWith('/items'))).toHaveLength(200)
  })

  it('uses project-level WIQL for active work and preserves the WIQL order', async () => {
    const request = vi.fn(async (url: URL, _init: RequestInit) => {
      if (url.pathname.endsWith('/wiql')) return Response.json({ workItems: [{ id: 21 }, { id: 19 }] })
      if (url.pathname.endsWith('/workitemsbatch')) return Response.json({ value: [azure.item, { ...azure.item, id: 21 }] })
      throw new Error(`Unexpected Azure endpoint ${url.pathname}`)
    })
    const provider = new AzureProvider(az, undefined, request, 'fixture-token')
    expect((await provider.myWorkItems()).map(item => item.id)).toEqual([21, 19])
    const [url, { body }] = request.mock.calls[0]
    expect(url.pathname).toBe('/team/Project%20One/_apis/wit/wiql')
    expect(JSON.parse(String(body)).query).toContain("[System.State] NOT IN ('Closed','Done','Removed')")
    expect(JSON.parse(String(body)).query).toContain('@CurrentIteration ORDER BY [System.ChangedDate] DESC')
  })

  it('links Azure pull requests and board items to each other', async () => {
    const request = vi.fn(async (url: URL, init: RequestInit) => {
      const endpoint = url.pathname.split('/').at(-1)
      if (endpoint === 'connectionData') return Response.json(azure.connection)
      if (endpoint === 'pullRequests') return Response.json(azure.pulls)
      if (endpoint === 'workitems') return Response.json({ value: [{ id: '19', url: 'x' }] })
      if (endpoint === 'wiql') return Response.json({ workItems: [{ id: 19 }] })
      if (endpoint === 'workitemsbatch') {
        expect(JSON.parse(String(init.body))).toMatchObject({ $expand: 'relations' })
        return Response.json({ value: [{ ...azure.item, relations: [{ rel: 'ArtifactLink', url: 'vstfs:///Git/PullRequestId/p1%2Fr1%2F42' }, { rel: 'Hyperlink', url: 'https://x' }] }] })
      }
      return Response.json({ value: [] })
    })
    const provider = new AzureProvider(az, undefined, request, 'fixture-token')
    expect(await provider.listMyPullRequests()).toMatchObject([{ id: 42, workItems: [{ id: 19 }] }])
    expect(await provider.boardWorkItems('sprint')).toMatchObject([{ id: 19, description: '', pullRequests: [{ id: 42 }] }])
  })

  it('gives every pull request the same notice when linked work items could not be read', async () => {
    const request = vi.fn(async (url: URL) => {
      const endpoint = url.pathname.split('/').at(-1)
      if (endpoint === 'connectionData') return Response.json(azure.connection)
      if (endpoint === 'pullRequests') return Response.json(azure.pulls)
      if (endpoint === 'workitems') return new Response(null, { status: 403 })
      return Response.json({ value: [] })
    })
    const provider = new AzureProvider(az, undefined, request, 'fixture-token')
    const prs = await provider.listMyPullRequests()
    expect(prs[0]).toMatchObject({ id: 42, workItems: [] })
    expect(prs[0].notices).toContain('Linked work items unavailable. Missing Work Items read permission.')
  })

  it('links GitHub pull requests to the issues they close', async () => {
    const node = { ...github.data.repository.pullRequests.nodes[0], body: 'Fixes #7 and closes #8', closingIssuesReferences: { nodes: [{ number: 8 }, { number: 9 }] } }
    const run = vi.fn(async (_cwd: string, args: readonly string[]) => ({
      ok: true, missing: false, message: '',
      stdout: JSON.stringify(args.includes('user') ? { login: 'sam' } : { data: { repository: { pullRequests: { nodes: [node] } } } })
    }))
    const provider = new GithubProvider(gh, '.', run)
    expect((await provider.listMyPullRequests())[0]?.workItems).toEqual([{ id: 8 }, { id: 9 }, { id: 7 }])
  })

  it('reports Azure permission failures and uses the documented deployment history endpoint', async () => {
    const request = vi.fn(async (url: URL) => {
      switch (url.pathname.split('/').at(-1)) {
        case 'connectionData': return Response.json(azure.connection)
        case '42': return Response.json(azure.pulls.value[0])
        case 'App': return Response.json({ id: 'repo-guid' })
        case 'environments': return Response.json({ value: [{ id: 12, name: 'Dev' }] })
        default: return new Response(null, { status: 403 })
      }
    })
    const provider = new AzureProvider(az, undefined, request, 'fixture-token')
    const pr = await provider.getPullRequest(42, false)
    expect(pr.notices).toEqual([
      'Builds unavailable. Missing Build read permission.',
      'PR statuses unavailable. Missing Code read permission.',
      'Review threads unavailable. Missing Code read permission.'
    ])
    await expect(provider.deployments()).rejects.toMatchObject({ state: 'missingPermission' })
    const history = request.mock.calls.at(-1)?.[0]
    expect(history?.pathname).toContain('/_apis/distributedtask/environments/12/environmentdeploymentrecords')
    expect(history?.searchParams.get('api-version')).toBe('7.1')
  })

  it('queues an Azure rerun for the current PR source commit and merge ref', async () => {
    const request = vi.fn(async (url: URL, init: RequestInit) => {
      if (init.method === 'POST') return new Response(null, { status: 204 })
      if (url.pathname.endsWith('/App')) return Response.json({ id: 'repo-guid' })
      if (url.pathname.endsWith('/42')) return Response.json(azure.pulls.value[0])
      return Response.json({ value: [{ id: 13, definition: { id: 4 }, status: 'completed', sourceBranch: 'old-ref', sourceVersion: 'old-commit' }] })
    })
    const provider = new AzureProvider(az, undefined, request, 'fixture-token')
    await provider.rerunPipeline(42, '13')
    const init = request.mock.calls.at(-1)?.[1]
    expect(JSON.parse(String(init?.body))).toMatchObject({ sourceBranch: 'refs/pull/42/merge', sourceVersion: azure.pulls.value[0].lastMergeSourceCommit.commitId })
  })
})
