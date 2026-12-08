export type McpHealth = 'connected' | 'failed' | 'auth' | 'skipped'

export interface McpStatus {
  health: McpHealth
  /** What `claude mcp list` said after the mark, such as "Failed to connect". */
  reason: string | null
}

export interface McpStatusReport {
  /** Status by server id. Servers `claude mcp list` did not name have none. */
  byId: Record<string, McpStatus>
  /** When the check ran; null when it could not run. */
  checkedAt: number | null
  error: string | null
}

const LINE = /^(.+?): (.*) - (✓|✗|✘|⚠|!)\s*(.*)$/u

/** The servers named in `claude mcp list` output, in the order printed. Lines that are not a server line (the heading, blanks) are skipped. */
export function parseClaudeMcpList(output: string): Array<{ name: string } & McpStatus> {
  const found: Array<{ name: string } & McpStatus> = []
  for (const raw of output.split(/\r?\n/)) {
    const match = LINE.exec(raw.trim())
    if (!match) continue
    const [, name, , mark, rest] = match
    const text = rest.trim()
    const health: McpHealth = mark === '✓' ? 'connected' : /auth/i.test(text) ? 'auth' : mark === '⚠' ? 'auth' : 'failed'
    found.push({ name, health, reason: health === 'connected' ? null : text || null })
  }
  return found
}
