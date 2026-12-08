import { execFile } from 'node:child_process'
import { homedir } from 'node:os'
import { normalPath } from '../shared/mcpJson'
import { parseClaudeMcpList, type McpStatus, type McpStatusReport } from '../shared/mcpStatus'
import type { McpServerFull } from '../shared/mcp'
import type { McpProject } from './mcpServers'

export const STATUS_TTL_MS = 60_000
export const STATUS_TIMEOUT_MS = 15_000
const PARALLEL = 3

export type ListRunner = (cwd: string) => Promise<{ ok: true; output: string } | { ok: false; error: string }>

/** Runs `claude mcp list` in a folder. Claude Code prints one health line per server it can see from there. */
export const runClaudeMcpList: ListRunner = (cwd) =>
  new Promise((resolve) => {
    execFile('claude', ['mcp', 'list'], { cwd, timeout: STATUS_TIMEOUT_MS, windowsHide: true, shell: process.platform === 'win32', maxBuffer: 1024 * 1024 }, (error, stdout) => {
      const code = (error as NodeJS.ErrnoException | null)?.code
      if (stdout.trim() !== '') resolve({ ok: true, output: stdout })
      else if (code === 'ENOENT') resolve({ ok: false, error: 'Claude Code was not found on this computer.' })
      else if (error) resolve({ ok: false, error: error.killed ? 'Claude Code did not answer in time.' : 'Claude Code could not report its servers.' })
      else resolve({ ok: true, output: stdout })
    })
  })

interface Run {
  /** The project the run was made in, or null for the home folder. */
  folderId: string | null
  statuses: Array<{ name: string } & McpStatus>
}

/** Status by server id: a project run speaks for that project's servers and the user servers; the home run for the user servers. */
export function statusById(servers: readonly McpServerFull[], runs: readonly Run[]): Record<string, McpStatus> {
  const result: Record<string, McpStatus> = {}
  for (const run of [...runs].sort((a, b) => Number(a.folderId !== null) - Number(b.folderId !== null))) {
    for (const server of servers) {
      const mine = server.id.startsWith('claude:user:') || (run.folderId !== null && (server.id.startsWith(`claude:local:${run.folderId}:`) || server.id.startsWith(`claude:mcpjson:${run.folderId}:`)))
      const found = mine ? run.statuses.find((status) => status.name === server.name) : undefined
      if (found) result[server.id] = { health: found.health, reason: found.reason }
    }
  }
  return result
}

const cache = new Map<string, { at: number; report: McpStatusReport }>()

async function inBatches<T, R>(items: readonly T[], work: (item: T) => Promise<R>): Promise<R[]> {
  const out: R[] = []
  for (let i = 0; i < items.length; i += PARALLEL) out.push(...(await Promise.all(items.slice(i, i + PARALLEL).map(work))))
  return out
}

/** Live status of Claude Code's servers. Cached for a minute per set of folders; `force` skips the cache. Codex and Gemini have no health check. */
export async function claudeStatus(servers: readonly McpServerFull[], projects: readonly McpProject[], options: { force?: boolean; run?: ListRunner; now?: number; home?: string } = {}): Promise<McpStatusReport> {
  const claude = servers.filter((server) => server.agent === 'claude')
  const now = options.now ?? Date.now()
  const used = projects.filter((project) => claude.some((server) => server.id.includes(`:${normalPath(project.folder)}:`)))
  const key = [options.home ?? '', ...used.map((project) => project.folder)].join('|')
  const hit = cache.get(key)
  if (!options.force && hit && now - hit.at < STATUS_TTL_MS) return hit.report
  const run = options.run ?? runClaudeMcpList
  const targets = [{ folderId: null as string | null, cwd: options.home ?? homedir() }, ...used.map((project) => ({ folderId: normalPath(project.folder), cwd: project.folder }))]
  const done = await inBatches(targets, async (target) => ({ target, result: await run(target.cwd) }))
  const runs: Run[] = done.flatMap(({ target, result }) => (result.ok ? [{ folderId: target.folderId, statuses: parseClaudeMcpList(result.output) }] : []))
  const failure = done.find(({ result }) => !result.ok)?.result
  const report: McpStatusReport = {
    byId: statusById(claude, runs),
    checkedAt: runs.length > 0 ? now : null,
    error: runs.length === 0 && failure && !failure.ok ? failure.error : null
  }
  if (report.error === null) cache.set(key, { at: now, report })
  return report
}

export const clearStatusCache = (): void => cache.clear()
