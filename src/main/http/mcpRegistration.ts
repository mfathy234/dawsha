import type { McpDraft } from '../../shared/mcpDraft'
import type { AgentKind } from '../../shared/types'
import { listMcpServers, mcpPaths, type McpPaths } from '../mcpServers'
import { addMcpServer, editMcpServer, removeMcpServer, type WriteOutcome } from '../mcpWrite'

export interface HttpMcpEntrypoint { command: string; cliFile: string }

/** Uses Dawsha's existing atomic, conflict-aware config writers; pane secrets are inherited, never persisted. */
export async function syncHttpMcp(enabled: boolean, entrypoint: HttpMcpEntrypoint, paths: McpPaths = mcpPaths()): Promise<WriteOutcome> {
  const servers = await listMcpServers(paths, [])
  const name = 'dawsha-http'
  for (const agent of ['claude', 'codex', 'gemini'] as AgentKind[]) {
    const server = servers.find(item => item.agent === agent && item.name === name && item.scope === 'user')
    if (!enabled) {
      if (!server) continue
      const result = await removeMcpServer(paths, [], server.id)
      if (!result.ok) return result
      continue
    }
    const draft: McpDraft = { name, agents: [agent], scope: 'user', projectId: null, transport: 'stdio', command: entrypoint.command, args: [entrypoint.cliFile, '--http-mcp'], env: [{ key: 'ELECTRON_RUN_AS_NODE', value: '1' }], url: '', headers: [] }
    const result = server ? await editMcpServer(paths, [], server.id, draft) : await addMcpServer(paths, [], draft)
    if (!result.ok) return result
  }
  return { ok: true }
}
