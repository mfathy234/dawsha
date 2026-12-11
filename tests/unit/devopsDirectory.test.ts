import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { DevopsDirectory } from '../../src/main/devops/directory'
import { runGh } from '../../src/main/ghRunner'
import { git } from '../../src/main/gitCommit'
import type { DevopsTokens } from '../../src/main/devops/tokens'
import type { Project } from '../../src/shared/types'

vi.mock('../../src/main/ghRunner', () => ({ runGh: vi.fn() }))
vi.mock('../../src/main/gitCommit', () => ({ git: vi.fn() }))
vi.mock('../../src/main/devops/azureCli', () => ({
  TOKEN_ARGS: ['get-access-token'],
  runAzure: async () => ({ ok: false, missing: false, stdout: '', message: '' })
}))

const ok = (stdout: string) => ({ ok: true, missing: false, stdout, message: '' })
const project = (id: string): Project => ({ id, name: id, folder: id, defaultAgent: 'codex' })
const tokenStore = () => ({ get: vi.fn(), set: vi.fn(), remove: vi.fn() })

beforeEach(() => {
  vi.resetAllMocks()
  vi.stubEnv('GH_HOST', '')
  vi.useFakeTimers()
})

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllEnvs()
  vi.unstubAllGlobals()
})

it('caches folder detection for a minute without checking GitHub auth for GitLab or Bitbucket', async () => {
  vi.mocked(git).mockResolvedValue(ok(
    'origin https://gitlab.com/team/app.git (fetch)\nmirror git@bitbucket.org:team/app.git (fetch)'
  ))
  const directory = new DevopsDirectory(() => [], tokenStore() as unknown as DevopsTokens, '.')
  expect(await directory.detectFolder('repo')).toBeNull()
  vi.advanceTimersByTime(59_000)
  expect(await directory.detectFolder('repo')).toBeNull()
  expect(git).toHaveBeenCalledTimes(1)
  vi.advanceTimersByTime(1000)
  expect(await directory.detectFolder('repo')).toBeNull()
  expect(git).toHaveBeenCalledTimes(2)
  expect(runGh).not.toHaveBeenCalled()
})

it('defers to the GitHub CLI default for multiple remotes and forks', async () => {
  vi.mocked(git).mockResolvedValueOnce(ok(
    'origin git@github.com:sam/app.git (fetch)\nupstream git@github.com:team/app.git (fetch)'
  )).mockResolvedValue(ok('origin https://github.com/sam/app.git (fetch)'))
  vi.mocked(runGh).mockResolvedValue(ok('{"isFork":true}'))
  const directory = new DevopsDirectory(() => [], tokenStore() as unknown as DevopsTokens, '.')
  const multi = (await directory.detectFolder('multi'))!
  expect(await directory.usesGithubDefault('multi', multi, 'github.com/sam/app')).toBe(true)
  expect(runGh).not.toHaveBeenCalled()
  const fork = (await directory.detectFolder('fork'))!
  expect(await directory.usesGithubDefault('fork', fork, 'github.com/sam/app')).toBe(true)
  expect(await directory.usesGithubDefault('fork', fork, 'github.com/sam/app')).toBe(true)
  expect(runGh).toHaveBeenCalledTimes(1)
})

it('stores and retrieves Azure tokens per organization and ignores an old host-wide token', async () => {
  vi.mocked(git).mockImplementation(async folder => ok(`origin https://dev.azure.com/${folder}/_git/app (fetch)`))
  vi.mocked(runGh).mockResolvedValue(ok('{"login":"sam"}'))
  const tokens = tokenStore()
  const saved = new Map([['dev.azure.com', 'legacy'], ['dev.azure.com/beta', 'beta-token']])
  tokens.get.mockImplementation(async (_kind, host: string) => saved.get(host))
  tokens.set.mockImplementation(async (_kind, host: string, token: string) => { saved.set(host, token) })
  tokens.remove.mockImplementation(async (_kind, host: string) => { saved.delete(host) })
  const fetch = vi.fn(async (url: URL, init: RequestInit) => {
    const org = url.pathname.split('/')[1]
    const token = org === 'alpha' ? 'alpha-token' : 'beta-token'
    if (new Headers(init.headers).get('Authorization') !== `Basic ${Buffer.from(':' + token).toString('base64')}`) {
      return new Response(null, { status: 401 })
    }
    return Response.json(url.pathname.endsWith('/connectionData') ? { authenticatedUser: { id: org } } : { id: 'repo' })
  })
  vi.stubGlobal('fetch', fetch)
  const directory = new DevopsDirectory(() => [project('alpha'), project('beta')], tokens as unknown as DevopsTokens, '.')
  expect(await directory.saveToken('azure', 'dev.azure.com', 'alpha-token', 'alpha')).toMatchObject({ org: 'alpha', hasToken: true, state: 'connected' })
  expect(tokens.set).toHaveBeenCalledWith('azure', 'dev.azure.com/alpha', 'alpha-token')
  expect(await directory.accounts()).toEqual(expect.arrayContaining([
    expect.objectContaining({ org: 'alpha', via: 'token' }), expect.objectContaining({ org: 'beta', via: 'token' })
  ]))
  expect(tokens.get).not.toHaveBeenCalledWith('azure', 'dev.azure.com')
  await directory.removeToken('azure', 'dev.azure.com', 'alpha')
  expect(tokens.remove).toHaveBeenCalledWith('azure', 'dev.azure.com/alpha')
  expect(saved.get('dev.azure.com/beta')).toBe('beta-token')
})
