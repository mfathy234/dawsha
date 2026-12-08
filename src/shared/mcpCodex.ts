import type { McpEntry, McpServerFull, McpTransport } from './mcp'
import { parseToml, type TomlItem, type TomlValue } from './mcpToml'

type Table = { [key: string]: TomlValue }

const isTable = (value: unknown): value is Table => typeof value === 'object' && value !== null && !Array.isArray(value)
const HEADER_TABLES = new Set(['http_headers', 'env_http_headers'])

const FOREIGN_NOTE = 'Written with inline tables or dotted keys. Dawsha shows it but cannot change it; edit config.toml directly.'

/** Sets `value` at `path` inside the table, copying along the way. */
function withValue(table: Table, path: readonly string[], value: TomlValue): Table {
  if (path.length === 1) return { ...table, [path[0]]: value }
  const inner = table[path[0]]
  return { ...table, [path[0]]: withValue(isTable(inner) ? inner : {}, path.slice(1), value) }
}

/** The Codex servers in the text: each folded into one object, and the names of those not written as plain `[mcp_servers.<name>]` tables. */
export function codexServerForms(items: readonly TomlItem[]): { servers: Map<string, Table>; foreign: Set<string> } {
  const servers = new Map<string, Table>()
  const foreign = new Set<string>()
  for (const item of items) {
    if (item.kind === 'table') {
      if (item.path[0] === 'mcp_servers' && item.path.length >= 2) {
        const current = servers.get(item.path[1]) ?? {}
        servers.set(item.path[1], item.path.length > 2 && !isTable(current[item.path[2]]) ? { ...current, [item.path[2]]: {} } : current)
      }
      continue
    }
    const effective = [...item.path, ...item.key.split('.')]
    if (effective[0] !== 'mcp_servers') continue
    if (effective.length === 1 && isTable(item.value)) {
      for (const [name, value] of Object.entries(item.value)) {
        servers.set(name, isTable(value) ? value : {})
        foreign.add(name)
      }
    } else if (effective.length >= 2) {
      const name = effective[1]
      const plain = item.path[0] === 'mcp_servers' && item.path[1] === name && !item.key.includes('.')
      if (!plain) foreign.add(name)
      const current = servers.get(name) ?? {}
      if (effective.length === 2) servers.set(name, isTable(item.value) ? { ...current, ...item.value } : current)
      else if (plain && item.path.length === 2) servers.set(name, { ...current, [item.key]: item.value })
      else if (plain) servers.set(name, withValue(current, [item.path[2], item.key], item.value))
      else servers.set(name, withValue(current, effective.slice(2), item.value))
    }
  }
  return { servers, foreign }
}

function entriesOf(table: Table): McpEntry[] {
  const groups: Array<[string, McpEntry['group']]> = [['env', 'env'], ...[...HEADER_TABLES].map((key): [string, McpEntry['group']] => [key, 'headers'])]
  return groups.flatMap(([key, group]) => {
    const sub = table[key]
    return isTable(sub) ? Object.entries(sub).map(([name, value]) => ({ key: name, group, value: String(value) })) : []
  })
}

function transportOf(table: Table): McpTransport {
  if (typeof table.command === 'string') {
    const args = Array.isArray(table.args) ? table.args.map(String) : []
    return { kind: 'stdio', command: table.command, args }
  }
  return typeof table.url === 'string' ? { kind: 'url', url: table.url, type: null } : { kind: 'unknown' }
}

/** Codex's MCP servers. `enabled = false` in a table switches one off. */
export function listCodexServers(text: string, file: string): McpServerFull[] {
  const { servers, foreign } = codexServerForms(parseToml(text))
  return [...servers].map(([name, table]) => ({
    id: `codex:user:${name}`,
    agent: 'codex',
    name,
    scope: 'user',
    scopeLabel: 'User',
    file,
    transport: transportOf(table),
    entries: entriesOf(table),
    rawText: JSON.stringify(table),
    enabled: table.enabled !== false,
    toggle: foreign.has(name) ? 'readonly' : 'file',
    note: foreign.has(name) ? FOREIGN_NOTE : null
  }))
}

/** The text with `enabled` set in the server's own table, touching nothing else; null when the server is not there. */
export function setCodexEnabled(text: string, name: string, enabled: boolean): string | null {
  const items = parseToml(text)
  if (codexServerForms(items).foreign.has(name)) return null
  const own = (item: TomlItem): boolean => item.path.length === 2 && item.path[0] === 'mcp_servers' && item.path[1] === name
  const header = items.find((item) => item.kind === 'table' && own(item))
  if (!header) return null
  const lines = text.split('\n')
  const existing = items.find((item) => item.kind === 'kv' && own(item) && item.key === 'enabled')
  if (existing) {
    lines[existing.line] = lines[existing.line].replace(/^(\s*enabled\s*=\s*)(true|false)/, `$1${enabled}`)
  } else if (!enabled) {
    lines.splice(header.line + 1, 0, `enabled = false${text.includes('\r\n') ? '\r' : ''}`)
  }
  return lines.join('\n')
}
