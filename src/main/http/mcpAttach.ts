import { mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { SpawnRequest } from '../../shared/types'

export const HTTP_MCP_NAME = 'dawsha-http'
export const GEMINI_SETTINGS_ENV = 'GEMINI_CLI_SYSTEM_SETTINGS_PATH'
/** An approval can wait two minutes for the person, so a call must outlast it. */
export const HTTP_TOOL_TIMEOUT_SEC = 150
const PANE_ENV = ['DAWSHA_PANE_ID', 'DAWSHA_PANE_TOKEN', 'DAWSHA_PIPE']

export interface HttpMcpEntrypoint { command: string; cliFile: string }
export interface HttpMcpAttach { args: string[]; env: Record<string, string> }

export const NO_HTTP_MCP: HttpMcpAttach = { args: [], env: {} }

export function claudeMcpConfig(entry: HttpMcpEntrypoint): string {
  return JSON.stringify({ mcpServers: { [HTTP_MCP_NAME]: { type: 'stdio', command: entry.command, args: [entry.cliFile, '--http-mcp'], env: { ELECTRON_RUN_AS_NODE: '1' } } } }, null, 2)
}

export function codexOverrides(entry: HttpMcpEntrypoint): string[] {
  const key = `mcp_servers.${HTTP_MCP_NAME}`
  const list = (items: string[]): string => `[${items.map(item => JSON.stringify(item)).join(',')}]`
  return [
    '-c', `${key}.command=${JSON.stringify(entry.command)}`,
    '-c', `${key}.args=${list([entry.cliFile, '--http-mcp'])}`,
    '-c', `${key}.env={ELECTRON_RUN_AS_NODE="1"}`,
    '-c', `${key}.env_vars=${list(PANE_ENV)}`,
    '-c', `${key}.startup_timeout_sec=30`,
    '-c', `${key}.tool_timeout_sec=${HTTP_TOOL_TIMEOUT_SEC}`
  ]
}

export function geminiSettings(entry: HttpMcpEntrypoint, base: Record<string, unknown> = {}): string {
  const servers = base.mcpServers && typeof base.mcpServers === 'object' && !Array.isArray(base.mcpServers) ? base.mcpServers as Record<string, unknown> : {}
  const env: Record<string, string> = { ELECTRON_RUN_AS_NODE: '1' }
  for (const name of PANE_ENV) env[name] = `$${name}`
  return JSON.stringify({ ...base, mcpServers: { ...servers, [HTTP_MCP_NAME]: { command: entry.command, args: [entry.cliFile, '--http-mcp'], env, timeout: HTTP_TOOL_TIMEOUT_SEC * 1000 } } }, null, 2)
}

function readJsonObject(path: string | undefined): Record<string, unknown> {
  if (!path) return {}
  try {
    const value = JSON.parse(readFileSync(path, 'utf8')) as unknown
    return value && typeof value === 'object' && !Array.isArray(value) ? value as Record<string, unknown> : {}
  } catch { return {} }
}

function writeAtomic(path: string, text: string): void {
  const temp = `${path}.${process.pid}.tmp`
  writeFileSync(temp, text, 'utf8')
  renameSync(temp, path)
}

export interface HttpMcpOptions {
  dir: string
  enabled: () => boolean
  entrypoint: () => HttpMcpEntrypoint | null
  env?: NodeJS.ProcessEnv
}

/** The dawsha-http server is given to terminals Dawsha starts, through per-pane files in app data. No user-level agent config is touched. */
export class HttpMcpAttachments {
  constructor(private readonly options: HttpMcpOptions) {}

  prepare(request: Pick<SpawnRequest, 'agent' | 'id' | 'paneId' | 'crew'>): HttpMcpAttach {
    const entry = this.options.enabled() ? this.options.entrypoint() : null
    if (!entry || request.agent === 'shell') return NO_HTTP_MCP
    const file = join(this.options.dir, `${(request.paneId ?? request.id).replace(/[^A-Za-z0-9_.-]/g, '_')}-${request.agent}.json`)
    try {
      if (request.agent === 'codex') return { args: codexOverrides(entry), env: {} }
      if (request.agent === 'claude') {
        if (request.crew && request.crew.startup !== 'usual') return NO_HTTP_MCP
        mkdirSync(this.options.dir, { recursive: true })
        writeAtomic(file, claudeMcpConfig(entry))
        return { args: [`--mcp-config=${file}`], env: {} }
      }
      mkdirSync(this.options.dir, { recursive: true })
      writeAtomic(file, geminiSettings(entry, readJsonObject((this.options.env ?? process.env)[GEMINI_SETTINGS_ENV])))
      return { args: [], env: { [GEMINI_SETTINGS_ENV]: file } }
    } catch (error) {
      console.warn('HTTP MCP could not be attached to a terminal:', (error as Error).message)
      return NO_HTTP_MCP
    }
  }

  clear(): void {
    try {
      for (const name of readdirSync(this.options.dir)) rmSync(join(this.options.dir, name), { force: true })
    } catch { /* nothing was written */ }
  }
}
