export interface GithubRemote { kind: 'github'; host: string; owner: string; repo: string }
export interface AzureRemote { kind: 'azure'; host: 'dev.azure.com'; org: string; project: string; repo: string }
export type DevopsRemote = GithubRemote | AzureRemote
export const validAzureOrg = (org: string): boolean => /^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(org)
const validPart = (part: string): boolean => !!part && part !== '.' && part !== '..' && !/[/\\\x00-\x1f]/.test(part)
const validName = (part: string): boolean => validPart(part) && !part.startsWith('-')

export function parseDevopsRemote(remote: string, enterpriseHosts: readonly string[] = []): DevopsRemote | null {
  const scp = /^(?:[^@/:]+@)?([\w.-]+):([^/].*)$/.exec(remote)
  try {
    const address = scp ? `ssh://${scp[1]}/${scp[2]}` : remote
    const url = new URL(address)
    if (!['https:', 'http:', 'ssh:', 'git:'].includes(url.protocol)) return null
    const host = url.hostname.toLowerCase()
    // Read the original path so URL normalization cannot hide dot segments.
    const rawPath = /^[a-z]+:\/\/[^/?#\\]+(\/[^?#]*)?/i.exec(address)?.[1] ?? ''
    const parts = rawPath.split('/').filter(Boolean).map(part => decodeURIComponent(part))
    if (parts.some(part => !validPart(part))) return null
    const repo = parts.at(-1)?.replace(/\.git$/i, '')
    if (!repo || !validName(repo)) return null
    if (host === 'github.com' || host.endsWith('.ghe.com') || enterpriseHosts.includes(host)) {
      return parts.length === 2 && validName(parts[0].replace(/\.git$/i, '')) && [parts[0], repo].every(part => /^[\w.-]+$/.test(part))
        ? { kind: 'github', host, owner: parts[0], repo } : null
    }
    const azure = (org: string, project: string): AzureRemote => ({ kind: 'azure', host: 'dev.azure.com', org, project, repo })
    if (host === 'dev.azure.com' && parts.length === 4 && parts[2] === '_git') return azure(parts[0], parts[1])
    if (host === 'dev.azure.com' && parts.length === 3 && parts[1] === '_git') return azure(parts[0], repo)
    if ((host === 'ssh.dev.azure.com' || host === 'vs-ssh.visualstudio.com') && parts.length === 4 && parts[0] === 'v3') return azure(parts[1], parts[2])
    if (host.endsWith('.visualstudio.com')) {
      const path = parts[0] === 'DefaultCollection' ? parts.slice(1) : parts
      const org = host.slice(0, -'.visualstudio.com'.length)
      if (!validAzureOrg(org)) return null
      if (path.length === 3 && path[1] === '_git') return azure(org, path[0])
      if (path.length === 2 && path[0] === '_git') return azure(org, repo)
    }
  } catch {
    return null
  }
  return null
}
