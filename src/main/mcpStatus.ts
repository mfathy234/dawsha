import { execFile } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { delimiter } from 'node:path'
import { claudeCommand, npmClaudeProgram, npmShimProgram, type LaunchSpec } from './agentLaunch'
import { claudeFallbackDirs, platformExecutableDirs, resolveExecutable } from './executables'
import { mcpPaths } from './mcpServers'
import { normalPath } from '../shared/mcpJson'
import { parseClaudeMcpList, type McpStatus, type McpStatusReport } from '../shared/mcpStatus'
import type { McpServerFull } from '../shared/mcp'
import type { McpProject } from './mcpServers'

export const STATUS_TTL_MS = 60_000
export const STATUS_TIMEOUT_MS = 15_000
const PARALLEL = 3

export type ListRunner = (cwd: string) => Promise<{ ok: true; output: string } | { ok: false; error: string }>

export interface StatusCommand {
  file: string
  args: string[]
  verbatim?: boolean
  env?: Record<string, string>
}

const isCmdFile = (file: string): boolean => /.(cmd|bat)$/i.test(file)

/** How to run `claude mcp list` from an absolute program path: never through a shell search of the folder, which could hold a planted claude.cmd. */
export function claudeStatusCommand(found: string | null, platform: NodeJS.Platform = process.platform, npmProgram: (shim: string) => LaunchSpec | null = npmShimProgram): StatusCommand | null {
  if (!found) return null
  if (!isCmdFile(found)) return { file: found, args: ['mcp', 'list'] }
  const program = npmProgram(found)
  if (program) return { file: program.file, args: [...program.args, 'mcp', 'list'] }
  if (platform !== 'win32') return null
  return { file: process.env.ComSpec || 'cmd.exe', args: ['/d', '/s', '/c', `""${found}" mcp list"`], verbatim: true, env: { NoDefaultCurrentDirectoryInExePath: '1' } }
}

function findClaude(): string | null {
  const platform = process.platform
  return (
    resolveExecutable(claudeCommand(platform), [...claudeFallbackDirs(), ...platformExecutableDirs(platform)], platform) ??
    (platform === 'win32' && !process.env.DAWSHA_CLAUDE_COMMAND ? npmClaudeProgram((process.env.PATH ?? '').split(delimiter)) : null)
  )
}

/** Whether Claude Code recorded that the user trusted the folder (`hasTrustDialogAccepted` in ~/.claude.json). */
export function folderTrusted(claudeJsonText: string | null, folder: string): boolean {
  if (claudeJsonText === null) return false
  try {
    const root: unknown = JSON.parse(claudeJsonText)
    const projects = (root as { projects?: Record<string, { hasTrustDialogAccepted?: unknown }> } | null)?.projects
    if (!projects || typeof projects !== 'object') return false
    const id = normalPath(folder)
    const key = Object.keys(projects).find((path) => normalPath(path) === id)
    return key !== undefined && projects[key]?.hasTrustDialogAccepted === true
  } catch {
    return false
  }
}

function defaultTrusted(): (folder: string) => boolean {
  let text: string | null = null
  try {
    text = readFileSync(mcpPaths().claudeJson, 'utf8')
  } catch {
    text = null
  }
  return (folder) => folderTrusted(text, folder)
}

/** Runs `claude mcp list` in a folder. Claude Code prints one health line per server it can see from there. */
export const runClaudeMcpList: ListRunner = (cwd) =>
  new Promise((resolve) => {
    const command = claudeStatusCommand(findClaude())
    if (!command) return resolve({ ok: false, error: 'Claude Code was not found on this computer.' })
    execFile(
      command.file,
      command.args,
      { cwd, timeout: STATUS_TIMEOUT_MS, windowsHide: true, windowsVerbatimArguments: command.verbatim, env: { ...process.env, ...command.env }, maxBuffer: 1024 * 1024 },
      (error, stdout) => {
        const code = (error as NodeJS.ErrnoException | null)?.code
        if (stdout.trim() !== '') resolve({ ok: true, output: stdout })
        else if (code === 'ENOENT') resolve({ ok: false, error: 'Claude Code was not found on this computer.' })
        else if (error) resolve({ ok: false, error: error.killed ? 'Claude Code did not answer in time.' : 'Claude Code could not report its servers.' })
        else resolve({ ok: true, output: stdout })
      }
    )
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

const SKIPPED: McpStatus = { health: 'skipped', reason: 'Folder not trusted' }

function skippedById(servers: readonly McpServerFull[], projects: readonly McpProject[]): Record<string, McpStatus> {
  const result: Record<string, McpStatus> = {}
  for (const project of projects) {
    const id = normalPath(project.folder)
    for (const server of servers) if (server.id.startsWith(`claude:local:${id}:`) || server.id.startsWith(`claude:mcpjson:${id}:`)) result[server.id] = SKIPPED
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
export async function claudeStatus(servers: readonly McpServerFull[], projects: readonly McpProject[], options: { force?: boolean; run?: ListRunner; now?: number; home?: string; trusted?: (folder: string) => boolean } = {}): Promise<McpStatusReport> {
  const claude = servers.filter((server) => server.agent === 'claude')
  const now = options.now ?? Date.now()
  const used = projects.filter((project) => claude.some((server) => server.id.includes(`:${normalPath(project.folder)}:`)))
  const key = [options.home ?? '', ...used.map((project) => project.folder)].join('|')
  const hit = cache.get(key)
  if (!options.force && hit && now - hit.at < STATUS_TTL_MS) return hit.report
  const run = options.run ?? runClaudeMcpList
  const trusted = options.trusted ?? defaultTrusted()
  const checked = used.filter((project) => trusted(project.folder))
  const skipped = used.filter((project) => !checked.includes(project))
  const targets = [{ folderId: null as string | null, cwd: options.home ?? homedir() }, ...checked.map((project) => ({ folderId: normalPath(project.folder), cwd: project.folder }))]
  const done = await inBatches(targets, async (target) => ({ target, result: await run(target.cwd) }))
  const runs: Run[] = done.flatMap(({ target, result }) => (result.ok ? [{ folderId: target.folderId, statuses: parseClaudeMcpList(result.output) }] : []))
  const failure = done.find(({ result }) => !result.ok)?.result
  const report: McpStatusReport = {
    byId: { ...statusById(claude, runs), ...skippedById(claude, skipped) },
    checkedAt: runs.length > 0 ? now : null,
    error: runs.length === 0 && failure && !failure.ok ? failure.error : null
  }
  if (report.error === null) cache.set(key, { at: now, report })
  return report
}

export const clearStatusCache = (): void => cache.clear()
