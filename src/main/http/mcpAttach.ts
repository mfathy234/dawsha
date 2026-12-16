import { mkdirSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { SpawnRequest } from '../../shared/types'

export const HTTP_MCP_NAME = 'dawsha-http'
export const MISSIONS_MCP_NAME = 'dawsha-missions'
/** An approval can wait two minutes for the person, so a call must outlast it. */
export const HTTP_TOOL_TIMEOUT_SEC = 150
const PANE_ENV = ['DAWSHA_PANE_ID', 'DAWSHA_PANE_TOKEN', 'DAWSHA_PIPE']

export interface HttpMcpEntrypoint { command: string; cliFile: string }
export interface HttpMcpAttach { args: string[]; env: Record<string, string> }

export const NO_HTTP_MCP: HttpMcpAttach = { args: [], env: {} }

const SERVER_FLAGS = { [HTTP_MCP_NAME]: '--http-mcp', [MISSIONS_MCP_NAME]: '--missions-mcp' } as const
export type McpServerName = keyof typeof SERVER_FLAGS

export function claudeMcpConfig(entry: HttpMcpEntrypoint, names: McpServerName[] = [HTTP_MCP_NAME]): string {
  const server = (name: McpServerName) => ({ type: 'stdio', command: entry.command, args: [entry.cliFile, SERVER_FLAGS[name]], env: { ELECTRON_RUN_AS_NODE: '1' } })
  return JSON.stringify({ mcpServers: Object.fromEntries(names.map(name => [name, server(name)])) }, null, 2)
}

export function codexOverrides(entry: HttpMcpEntrypoint, name: McpServerName = HTTP_MCP_NAME): string[] {
  const key = `mcp_servers.${name}`
  const list = (items: string[]): string => `[${items.map(item => JSON.stringify(item)).join(',')}]`
  return [
    '-c', `${key}.command=${JSON.stringify(entry.command)}`,
    '-c', `${key}.args=${list([entry.cliFile, SERVER_FLAGS[name]])}`,
    '-c', `${key}.env={ELECTRON_RUN_AS_NODE="1"}`,
    '-c', `${key}.env_vars=${list(PANE_ENV)}`,
    '-c', `${key}.startup_timeout_sec=30`,
    '-c', `${key}.tool_timeout_sec=${HTTP_TOOL_TIMEOUT_SEC}`
  ]
}

function writeAtomic(path: string, text: string): void {
  const temp = `${path}.${process.pid}.tmp`
  writeFileSync(temp, text, 'utf8')
  renameSync(temp, path)
}

export interface HttpMcpOptions {
  dir: string
  /** HTTP agent access. */
  enabled: () => boolean
  /** Mission agent access; off unless given. */
  missionsEnabled?: () => boolean
  entrypoint: () => HttpMcpEntrypoint | null
  env?: NodeJS.ProcessEnv
}

/** The Dawsha MCP servers are given to terminals Dawsha starts, through per-pane files in app data. No user-level agent config is touched. */
export class HttpMcpAttachments {
  constructor(private readonly options: HttpMcpOptions) {}

  prepare(request: Pick<SpawnRequest, 'agent' | 'id' | 'paneId'>): HttpMcpAttach {
    const names: McpServerName[] = []
    if (this.options.enabled()) names.push(HTTP_MCP_NAME)
    if (this.options.missionsEnabled?.()) names.push(MISSIONS_MCP_NAME)
    const entry = names.length ? this.options.entrypoint() : null
    if (!entry || request.agent === 'shell') return NO_HTTP_MCP
    const file = join(this.options.dir, `${(request.paneId ?? request.id).replace(/[^A-Za-z0-9_.-]/g, '_')}-${request.agent}.json`)
    try {
      if (request.agent === 'codex') return { args: names.flatMap(name => codexOverrides(entry, name)), env: {} }
      mkdirSync(this.options.dir, { recursive: true })
      writeAtomic(file, claudeMcpConfig(entry, names))
      return { args: [`--mcp-config=${file}`], env: {} }
    } catch (error) {
      console.warn('Dawsha MCP could not be attached to a terminal:', (error as Error).message)
      return NO_HTTP_MCP
    }
  }

  clear(): void {
    try {
      for (const name of readdirSync(this.options.dir)) rmSync(join(this.options.dir, name), { force: true })
    } catch { /* nothing was written */ }
  }
}
