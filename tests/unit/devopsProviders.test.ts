import { describe, expect, it, vi } from 'vitest'
import { parseDevopsRemote } from '../../src/main/devops/remote'
import { GithubProvider } from '../../src/main/devops/github'
import { AzureProvider } from '../../src/main/devops/azure'
import github from './fixtures/devops/github.json'
import azure from './fixtures/devops/azure.json'

const gh = { kind: 'github', host: 'github.com', owner: 'team', repo: 'app' } as const
const az = { kind: 'azure', host: 'dev.azure.com', org: 'team', project: 'Project One', repo: 'App' } as const

describe('DevOps remotes', () => {
  it('parses GitHub, Enterprise, and Azure HTTPS and SSH remotes', () => {
    expect(parseDevopsRemote('git@github.com:team/app.git')).toEqual(gh)
    expect(parseDevopsRemote('https://code.example.com/team/app.git', ['code.example.com'])).toMatchObject({ kind: 'github', host: 'code.example.com' })
    expect(parseDevopsRemote('https://user@dev.azure.com/team/Project%20One/_git/App')).toEqual(az)
    expect(parseDevopsRemote('git@ssh.dev.azure.com:v3/team/Project%20One/App')).toEqual(az)
    expect(parseDevopsRemote('https://team.visualstudio.com/DefaultCollection/Project%20One/_git/App')).toEqual(az)
  })

  it('ignores unknown and malformed remotes', () => {
    for (const remote of ['C:/repo', 'https://github.com.example.com/team/app', 'https://github.com/team/%2fapp', 'https://dev.azure.com/team/project/App']) {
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
          ? { reviewThreads: { nodes: [github.thread] } } : github.data.repository.pullRequests.nodes[0] } } }
      }
      return { ok: true, missing: false, stdout: JSON.stringify(response), message: '' }
    })
    const provider = new GithubProvider(gh, '.', run)
    const pull = await provider.getPullRequest(42)
    expect(pull.files).toEqual([{ path: 'src/app.ts', patch: github.files[0].patch }])
    expect(pull.pipelines).toMatchObject([{ id: '27', status: 'failed', rerunnable: true }])
    expect(pull.threads).toMatchObject([{ anchor: null, comments: [{ text: 'Check the retry contract.' }] },
      { id: 'PRRT_7', anchor: { path: 'src/app.ts', line: 4, side: 'RIGHT' } }])
    await provider.replyToThread(42, 'PRRT_7', 'Added coverage.')
    expect(bodies.at(-1)).toMatchObject({ variables: { id: 'PRRT_7', body: 'Added coverage.' } })
  })

  it('caches Azure CLI credentials and sends review votes to the authenticated reviewer', async () => {
    const run = vi.fn(async (args: readonly string[]) => ({
      ok: true, missing: false, message: '', stdout: args.includes('get-access-token') ? 'fixture-token' : 'sam@example.com'
    }))
    const request = vi.fn(async (url: URL, _init: RequestInit) => {
      const endpoint = url.pathname.split('/').at(-1)
      const records = endpoint === 'connectionData' ? azure.connection : endpoint === 'pullRequests' ? azure.pulls
        : endpoint === 'threads' ? azure.threads : endpoint === 'statuses' ? azure.statuses : { value: [] }
      return new Response(JSON.stringify(records))
    })
    const provider = new AzureProvider(az, run, request)
    expect(await provider.status()).toMatchObject({ state: 'connected', account: 'Sam' })
    expect(await provider.listMyPullRequests()).toMatchObject([{ id: 42, title: 'Fix retry', waitingOnMe: true, pipeline: 'failed', newComments: 1 }])
    await provider.submitReview(42, 'requestChanges', '', [])
    expect(request.mock.calls.at(-1)?.[0].pathname).toContain('/reviewers/sam-id')
    expect(request.mock.calls.at(-1)?.[1]).toMatchObject({ method: 'PUT', body: '{"vote":-10}' })
    expect(run).toHaveBeenCalledTimes(1)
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
})
