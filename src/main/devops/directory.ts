import type { AccountStatus, DevopsProject, ProviderKind } from '../../shared/devops'
import type { Project } from '../../shared/types'
import { runGh } from '../ghRunner'
import { git } from '../gitCommit'
import { AzureCredentials, AzureProvider } from './azure'
import { runAzure } from './azureCli'
import { GithubProvider } from './github'
import type { DevopsProvider } from './provider'
import { parseDevopsRemote, type DevopsRemote } from './remote'
import { DevopsError } from './provider'
import type { DevopsTokens } from './tokens'

interface Detection { remote: DevopsRemote; remoteName: string; multipleGithubRemotes: boolean }
interface Detected { project: Project; remote: DevopsRemote | null; remoteName?: string }
const defaultGithub = { kind: 'github', host: 'github.com', owner: '', repo: '' } as const
const defaultAzure = { kind: 'azure', host: 'dev.azure.com', org: '', project: '', repo: '' } as const
const safeHost = (host: string): boolean => /^[a-z0-9](?:[a-z0-9.-]*[a-z0-9])?$/.test(host) && host.length <= 253

export class DevopsDirectory {
  private readonly azure = new AzureCredentials(runAzure)
  private readonly folders = new Map<string, { detected: Promise<Detection | null>; at: number }>()
  private readonly forks = new Map<string, { checked: Promise<boolean>; at: number }>()
  private enterprise?: { hosts: Promise<string[]>; at: number }
  private readonly providers = new Map<string, Promise<DevopsProvider>>()

  constructor(private readonly projects: () => readonly Project[], private readonly tokens: DevopsTokens, private readonly cwd: string) {}

  private enterpriseHosts(): Promise<string[]> {
    if (this.enterprise && Date.now() - this.enterprise.at < 5 * 60_000) return this.enterprise.hosts
    const hosts = this.readEnterpriseHosts()
    this.enterprise = { hosts, at: Date.now() }
    return hosts
  }

  private async readEnterpriseHosts(): Promise<string[]> {
    const result = await runGh(this.cwd, ['auth', 'status', '--json', 'hosts'])
    const environmentHost = process.env.GH_HOST?.toLowerCase()
    const explicit = environmentHost && safeHost(environmentHost) ? [environmentHost] : []
    try {
      return [...explicit, ...Object.keys((JSON.parse(result.stdout) as { hosts?: object }).hosts ?? {}).filter(safeHost)]
    } catch {
      return explicit
    }
  }

  detectFolder(folder: string): Promise<Detection | null> {
    const cached = this.folders.get(folder)
    if (cached && Date.now() - cached.at < 60_000) return cached.detected
    const detected = this.readFolder(folder)
    if (this.folders.size >= 400) this.folders.delete(this.folders.keys().next().value!)
    this.folders.set(folder, { detected, at: Date.now() })
    return detected
  }

  private async readFolder(folder: string): Promise<Detection | null> {
    const remotes = await git(folder, ['remote', '-v'])
    if (!remotes.ok) return null
    const ordered = remotes.stdout.split(/\r?\n/).flatMap(line => {
      const match = /^(\S+)\s+(\S+)\s+\(fetch\)$/.exec(line)
      return match ? [{ name: match[1], url: match[2] }] : []
    }).sort((first, second) => Number(second.name === 'origin') - Number(first.name === 'origin'))
    const explicit = process.env.GH_HOST?.toLowerCase()
    const hosts = explicit && safeHost(explicit) ? [explicit] : []
    const parsed = ordered.map(({ name, url }) => ({ name, url, remote: parseDevopsRemote(url, hosts) }))
    if (parsed.some(({ remote, url }) => !remote && !/\b(?:gitlab\.com|bitbucket\.org)(?=[:/]|$)/i.test(url))) {
      const enterprise = await this.enterpriseHosts()
      for (const candidate of parsed) candidate.remote ??= parseDevopsRemote(candidate.url, enterprise)
    }
    const selected = parsed.find(candidate => candidate.remote)
    return selected?.remote ? { remote: selected.remote, remoteName: selected.name,
      multipleGithubRemotes: parsed.filter(candidate => candidate.remote?.kind === 'github').length > 1 } : null
  }

  async usesGithubDefault(folder: string, detection: Detection, repo: string, token?: string): Promise<boolean> {
    if (detection.multipleGithubRemotes) return true
    const cached = this.forks.get(repo)
    if (cached && Date.now() - cached.at < 60_000) return cached.checked
    const checked = runGh(folder, ['repo', 'view', repo, '--json', 'isFork'], undefined,
      token ? { credential: { host: detection.remote.host, token } } : undefined).then(result => {
      if (!result.ok) return true
      try { return (JSON.parse(result.stdout) as { isFork?: boolean }).isFork !== false } catch { return true }
    })
    if (this.forks.size >= 400) this.forks.delete(this.forks.keys().next().value!)
    this.forks.set(repo, { checked, at: Date.now() })
    return checked
  }

  private async detect(project: Project): Promise<Detected> {
    return { project, remote: null, ...await this.detectFolder(project.folder) }
  }
  async list(): Promise<Detected[]> { return Promise.all(this.projects().map(project => this.detect(project))) }
  async project(id: string): Promise<Detected | null> {
    const project = this.projects().find(project => project.id === id)
    return project ? this.detect(project) : null
  }

  describe({ project, remote }: Detected): DevopsProject {
    return { id: project.id, name: project.name, provider: remote?.kind ?? null, host: remote?.host, org: remote?.kind === 'azure' ? remote.org : undefined }
  }

  provider(remote: DevopsRemote, cwd: string): Promise<DevopsProvider> {
    const key = JSON.stringify([remote, cwd])
    let provider = this.providers.get(key)
    if (!provider) {
      const credential = remote.kind === 'azure' && !remote.org ? Promise.resolve(undefined) : this.tokens.get(remote.kind, tokenHost(remote))
      provider = credential.then(token => remote.kind === 'github'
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
    const defaults = [{ remote: defaultGithub, cwd: this.cwd }]
    const targets = [...configured, ...defaults]
    if (!configured.some(({ remote }) => remote.kind === 'azure')) targets.push({ remote: defaultAzure, cwd: this.cwd })
    for (const target of targets) {
      const key = `${target.remote.kind}/${tokenHost(target.remote)}`
      if (!accounts.has(key)) accounts.set(key, target)
    }
    return [...accounts.values()].sort((a, b) => b.remote.kind.localeCompare(a.remote.kind))
  }

  async accounts(checkAgain = false): Promise<AccountStatus[]> {
    if (checkAgain) {
      this.folders.clear()
      this.forks.clear()
      this.enterprise = undefined
      this.providers.clear()
      this.azure.invalidate()
    }
    return Promise.all((await this.accountTargets()).map(async ({ remote, cwd }) => {
      try {
        return await (await this.provider(remote, cwd)).status()
      } catch {
        return { provider: remote.kind, host: remote.host, org: remote.kind === 'azure' ? remote.org || undefined : undefined, state: 'unavailable' }
      }
    }))
  }

  private async tokenTarget(kind: ProviderKind, host: string, org?: string): Promise<{ remote: DevopsRemote; cwd: string }> {
    if (kind === 'azure' && !org) throw new DevopsError('unavailable', 'Add an Azure DevOps project before managing its token.')
    const target = (await this.accountTargets()).find(({ remote }) => remote.kind === kind && remote.host === host
      && (remote.kind === 'github' || remote.org.toLowerCase() === org?.toLowerCase()))
    if (!target) throw new DevopsError('unavailable', 'This DevOps account is no longer available.')
    return target
  }

  async saveToken(kind: ProviderKind, host: string, token: string, org?: string): Promise<AccountStatus> {
    const target = await this.tokenTarget(kind, host, org)
    const candidate = target.remote.kind === 'github'
      ? new GithubProvider(target.remote, target.cwd, runGh, token)
      : new AzureProvider(target.remote, runAzure, fetch, token, this.azure)
    const checked = await candidate.status()
    if (checked.state === 'connected') {
      await this.tokens.set(kind, tokenHost(target.remote), token)
      this.providers.clear()
    }
    return checked.state === 'connected' ? checked : { ...checked, hasToken: !!await this.tokens.get(kind, tokenHost(target.remote)) }
  }

  async removeToken(kind: ProviderKind, host: string, org?: string): Promise<AccountStatus> {
    const { remote, cwd } = await this.tokenTarget(kind, host, org)
    await this.tokens.remove(kind, tokenHost(remote))
    this.providers.clear()
    return (await this.provider(remote, cwd)).status()
  }
}

export const tokenHost = (remote: DevopsRemote): string => remote.kind === 'azure' && remote.org
  ? `${remote.host}/${remote.org.toLowerCase()}` : remote.host
