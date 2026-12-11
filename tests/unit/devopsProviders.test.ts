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
})
