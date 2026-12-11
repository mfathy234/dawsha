import type { AccountStatus, DevopsProject, ProviderKind } from '../../shared/devops'
import type { Project } from '../../shared/types'
import { runGh } from '../ghRunner'
import { git } from '../gitCommit'
import { AzureCredentials, AzureProvider } from './azure'
import { runAzure } from './azureCli'
import { GithubProvider } from './github'
import type { DevopsProvider } from './provider'
import { parseDevopsRemote, type DevopsRemote } from './remote'
import type { DevopsTokens } from './tokens'

interface Detected { project: Project; remote: DevopsRemote | null; remoteName?: string }
const defaultGithub = { kind: 'github', host: 'github.com', owner: '', repo: '' } as const
const defaultAzure = { kind: 'azure', host: 'dev.azure.com', org: '', project: '', repo: '' } as const
const safeHost = (host: string): boolean => /^[a-z0-9](?:[a-z0-9.-]*[a-z0-9])?$/.test(host) && host.length <= 253

export class DevopsDirectory {
  private readonly azure = new AzureCredentials(runAzure)
  private readonly byProject = new Map<string, { key: string; detected: Promise<Detected>; at: number }>()
  private readonly providers = new Map<string, Promise<DevopsProvider>>()

  constructor(private readonly projects: () => readonly Project[], private readonly tokens: DevopsTokens, private readonly cwd: string) {}

  private async enterpriseHosts(folder: string): Promise<string[]> {
    const result = await runGh(folder, ['auth', 'status', '--json', 'hosts'])
    const environmentHost = process.env.GH_HOST?.toLowerCase()
    const explicit = environmentHost && safeHost(environmentHost) ? [environmentHost] : []
    try {
      return [...explicit, ...Object.keys((JSON.parse(result.stdout) as { hosts?: object }).hosts ?? {}).filter(safeHost)]
    } catch {
      return explicit
    }
  }

  async detectFolder(folder: string): Promise<{ remote: DevopsRemote; remoteName: string } | null> {
    const remotes = await git(folder, ['remote', '-v'])
    if (!remotes.ok) return null
    const ordered = remotes.stdout.split(/\r?\n/).flatMap(line => {
      const match = /^(\S+)\s+(\S+)\s+\(fetch\)$/.exec(line)
      return match ? [{ name: match[1], url: match[2] }] : []
    }).sort((first, second) => Number(second.name === 'origin') - Number(first.name === 'origin'))
    if (!ordered.length) return null
    const first = parseDevopsRemote(ordered[0].url)
    if (first) return { remote: first, remoteName: ordered[0].name }
    const hosts = await this.enterpriseHosts(folder)
    for (const candidate of ordered) {
      const remote = parseDevopsRemote(candidate.url, hosts)
      if (remote) return { remote, remoteName: candidate.name }
    }
    return null
  }

  private detect(project: Project): Promise<Detected> {
    const cached = this.byProject.get(project.id)
    const key = `${project.folder}\n${project.name}`
    if (cached?.key === key && Date.now() - cached.at < 60_000) return cached.detected
    const detected = this.detectFolder(project.folder).then(match => ({ project, remote: null, ...match }))
    this.byProject.set(project.id, { key, at: Date.now(), detected })
    return detected
  }

  async list(): Promise<Detected[]> { return Promise.all(this.projects().map(project => this.detect(project))) }
  async project(id: string): Promise<Detected | null> {
    const project = this.projects().find(project => project.id === id)
    return project ? this.detect(project) : null
  }

  describe({ project, remote }: Detected): DevopsProject {
    return { id: project.id, name: project.name, provider: remote?.kind ?? null, host: remote?.host }
  }

  provider(remote: DevopsRemote, cwd: string): Promise<DevopsProvider> {
    const key = JSON.stringify([remote, cwd])
    let provider = this.providers.get(key)
    if (!provider) {
      provider = this.tokens.get(remote.kind, remote.host).then(token => remote.kind === 'github'
        ? new GithubProvider(remote, cwd, runGh, token)
        : new AzureProvider(remote, runAzure, fetch, token, this.azure)).catch(error => {
        this.providers.delete(key)
        throw error
      })
      this.providers.set(key, provider)
    }
    return provider
  }

  githubToken(host: string): Promise<string | undefined> { return this.tokens.get('github', host) }

  private async accountTargets(): Promise<{ remote: DevopsRemote; cwd: string }[]> {
    const configured = (await this.list()).flatMap(({ remote, project }) => remote ? [{ remote, cwd: project.folder }] : [])
    const accounts = new Map<string, { remote: DevopsRemote; cwd: string }>()
    for (const target of [...configured, { remote: defaultGithub, cwd: this.cwd }, { remote: defaultAzure, cwd: this.cwd }]) {
      const key = `${target.remote.kind}/${target.remote.host}`
      if (!accounts.has(key)) accounts.set(key, target)
    }
    return [...accounts.values()].sort((a, b) => b.remote.kind.localeCompare(a.remote.kind))
  }

  async accounts(checkAgain = false): Promise<AccountStatus[]> {
    if (checkAgain) {
      this.byProject.clear()
      this.providers.clear()
      this.azure.invalidate()
    }
    return Promise.all((await this.accountTargets()).map(async ({ remote, cwd }) => {
      try {
        return await (await this.provider(remote, cwd)).status()
      } catch {
        return { provider: remote.kind, host: remote.host, state: 'unavailable' }
      }
    }))
  }

  async saveToken(kind: ProviderKind, host: string, token: string): Promise<AccountStatus> {
    const target = (await this.accountTargets()).find(({ remote }) => remote.kind === kind && remote.host === host)
    if (!target) throw new Error('This DevOps account is no longer available.')
    if (kind === 'azure' && target.remote.kind === 'azure' && !target.remote.org) throw new Error('Add an Azure DevOps project before saving its token.')
    const candidate = target.remote.kind === 'github'
      ? new GithubProvider(target.remote, target.cwd, runGh, token)
      : new AzureProvider(target.remote, runAzure, fetch, token, this.azure)
    const checked = await candidate.status()
    if (checked.state === 'connected') {
      await this.tokens.set(kind, host, token)
      this.providers.clear()
    }
    return checked
  }
}
