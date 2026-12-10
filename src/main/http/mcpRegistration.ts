import { mcpPaths, listMcpServers, type McpPaths } from '../mcpServers'
import { removeMcpServer } from '../mcpWrite'
import { HTTP_MCP_NAME } from './mcpAttach'

/** Removes the dawsha-http entry an earlier build wrote to the user-level agent configs. Only an entry that starts `--http-mcp` is touched. */
export async function removeLegacyHttpMcp(paths: McpPaths = mcpPaths()): Promise<{ removed: number; failed: string[] }> {
  const servers = await listMcpServers(paths, [])
  let removed = 0
  const failed: string[] = []
  for (const server of servers) {
    if (server.name !== HTTP_MCP_NAME || server.scope !== 'user' || !server.rawText.includes('--http-mcp')) continue
    const result = await removeMcpServer(paths, [], server.id)
    if (result.ok) removed += 1
    else failed.push(`${server.agent}: ${result.error}`)
  }
  return { removed, failed }
}
