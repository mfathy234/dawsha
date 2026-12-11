export interface GithubRemote { kind: 'github'; host: string; owner: string; repo: string }
export interface AzureRemote { kind: 'azure'; host: 'dev.azure.com'; org: string; project: string; repo: string }
export type DevopsRemote = GithubRemote | AzureRemote

export function parseDevopsRemote(remote: string, enterpriseHosts: readonly string[] = []): DevopsRemote | null {
  const scp = /^(?:[^@/:]+@)?([\w.-]+):([^/].*)$/.exec(remote)
  try {
    const url = new URL(scp ? `ssh://${scp[1]}/${scp[2]}` : remote)
    if (!['https:', 'http:', 'ssh:', 'git:'].includes(url.protocol)) return null
    const host = url.hostname.toLowerCase()
    const parts = url.pathname.split('/').filter(Boolean).map(part => decodeURIComponent(part))
    if (parts.some(part => !part || part === '.' || part === '..' || /[/\\\x00-\x1f]/.test(part))) return null
    const repo = parts.at(-1)?.replace(/\.git$/i, '')
    if (!repo) return null
    if (host === 'github.com' || host.endsWith('.ghe.com') || enterpriseHosts.includes(host)) {
      return parts.length === 2 && [parts[0], repo].every(part => /^[\w.-]+$/.test(part)) ? { kind: 'github', host, owner: parts[0], repo } : null
    }
    const azure = (org: string, project: string): AzureRemote => ({ kind: 'azure', host: 'dev.azure.com', org, project, repo })
    if (host === 'dev.azure.com' && parts.length === 4 && parts[2] === '_git') return azure(parts[0], parts[1])
    if ((host === 'ssh.dev.azure.com' || host === 'vs-ssh.visualstudio.com') && parts.length === 4 && parts[0] === 'v3') return azure(parts[1], parts[2])
    if (host.endsWith('.visualstudio.com')) {
      const path = parts[0] === 'DefaultCollection' ? parts.slice(1) : parts
      if (path.length === 3 && path[1] === '_git') return azure(host.slice(0, -'.visualstudio.com'.length), path[0])
    }
  } catch {
    return null
  }
  return null
}
