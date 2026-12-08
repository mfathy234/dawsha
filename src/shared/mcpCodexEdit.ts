import { isManagedTomlKey, tomlParts, type TomlParts } from './mcpEntry'
import type { McpDraft } from './mcpDraft'
import { codexServerForms } from './mcpCodex'
import { parseToml, tomlProblems, type TomlItem } from './mcpToml'

type Edited = { ok: true; text: string } | { ok: false; error: string }
type TableItem = Extract<TomlItem, { kind: 'table' }>

const SUB_TABLES = new Set(['env', 'http_headers'])
const isBare = (key: string): boolean => /^[A-Za-z0-9_-]+$/.test(key)

const ownTables = (items: readonly TomlItem[], name: string): TableItem[] =>
  items.filter((item): item is TableItem => item.kind === 'table' && item.path[0] === 'mcp_servers' && item.path[1] === name)

const hasServer = (items: readonly TomlItem[], name: string): boolean => ownTables(items, name).some((table) => table.path.length === 2)

const FOREIGN = (name: string): string => `${name} is written with inline tables or dotted keys, which Dawsha cannot change. Edit config.toml directly.`
const BROKEN = 'That change would have left config.toml unreadable, so nothing was written.'

const isForeign = (items: readonly TomlItem[], name: string): boolean => codexServerForms(items).foreign.has(name)

/** The edit, unless it adds problems to the file: lines that cannot be read, repeated tables or repeated keys. */
function checked(before: string, edited: Edited): Edited {
  return edited.ok && tomlProblems(edited.text) > tomlProblems(before) ? { ok: false, error: BROKEN } : edited
}

/** The first line past a table's content: the next header, with blank and comment lines just above it left to that header. */
function blockEnd(table: TableItem, items: readonly TomlItem[], lines: readonly string[]): number {
  const next = items.find((item) => item.kind === 'table' && item.line > table.line)
  let end = next ? next.line : lines.length
  while (end > table.line + 1 && /^\s*(#.*)?$/.test(lines[end - 1])) end--
  return end
}

/** The end of a deleted block, taking the one blank line that separated it from what follows. */
const withBlank = (end: number, lines: readonly string[]): number => (end < lines.length && /^\s*$/.test(lines[end]) ? end + 1 : end)

function render(lines: readonly string[], dropped: ReadonlySet<number>, inserts: ReadonlyMap<number, string[]>): string {
  const out: string[] = []
  for (let i = 0; i <= lines.length; i++) {
    out.push(...(inserts.get(i) ?? []))
    if (i < lines.length && !dropped.has(i)) out.push(lines[i])
  }
  return out.join('\n')
}

const newBlock = (name: string, parts: TomlParts): string[] => [`[mcp_servers.${name}]`, ...parts.main, ...parts.subs.flatMap((sub) => ['', ...sub])]

/** The text with a new `[mcp_servers.<name>]` table at the end. */
export function addCodexServer(text: string | null, name: string, draft: McpDraft): Edited {
  const base = text ?? ''
  const items = parseToml(base)
  if (isForeign(items, name)) return { ok: false, error: FOREIGN(name) }
  if (hasServer(items, name)) return { ok: false, error: `${name} is already in this file.` }
  const eol = base.includes('\r\n') ? '\r\n' : '\n'
  const body = newBlock(name, tomlParts(name, draft)).join(eol)
  const lead = base === '' ? '' : base.endsWith('\n') ? eol : eol + eol
  return checked(base, { ok: true, text: `${base}${lead}${body}${eol}` })
}

function renameLines(lines: string[], tables: readonly TableItem[], name: string): void {
  for (const table of tables) {
    const rest = table.path.slice(2).map((part) => (isBare(part) ? part : JSON.stringify(part)))
    const cr = lines[table.line].endsWith('\r') ? '\r' : ''
    lines[table.line] = `[${['mcp_servers', name, ...rest].join('.')}]${cr}`
  }
}

/** The text with the server's command, URL, arguments, env and headers rewritten (and renamed when `name` differs). Its other keys, sub-tables and comments stay. */
export function replaceCodexServer(text: string, from: string, name: string, draft: McpDraft): Edited {
  const items = parseToml(text)
  if (isForeign(items, from)) return { ok: false, error: FOREIGN(from) }
  if (!hasServer(items, from)) return { ok: false, error: 'That server is no longer in the file.' }
  if (name !== from && isForeign(items, name)) return { ok: false, error: FOREIGN(name) }
  if (name !== from && hasServer(items, name)) return { ok: false, error: `${name} is already in this file.` }
  const lines = text.split('\n')
  const eol = text.includes('\r\n') ? '\r' : ''
  const tables = ownTables(items, from)
  const main = tables.find((table) => table.path.length === 2) as TableItem
  const dropped = new Set<number>()
  const drop = (start: number, end: number): void => {
    for (let i = start; i < end; i++) dropped.add(i)
  }
  for (const item of items) {
    if (item.kind === 'kv' && item.path.length === 2 && item.path[0] === 'mcp_servers' && item.path[1] === from && isManagedTomlKey(item.key)) drop(item.line, item.endLine + 1)
  }
  for (const table of tables) if (table.path.length === 3 && SUB_TABLES.has(table.path[2])) drop(table.line, withBlank(blockEnd(table, items, lines), lines))
  const parts = tomlParts(name, draft)
  const inserts = new Map<number, string[]>([[main.line + 1, parts.main.map((line) => line + eol)]])
  if (parts.subs.length > 0) {
    const at = blockEnd(main, items, lines)
    inserts.set(at, [...(inserts.get(at) ?? []), ...parts.subs.flatMap((sub) => ['' + eol, ...sub.map((line) => line + eol)])])
  }
  if (name !== from) renameLines(lines, tables, name)
  return checked(text, { ok: true, text: render(lines, dropped, inserts) })
}

/** The text without the server's table and its sub-tables. */
export function removeCodexServer(text: string, name: string): Edited {
  const items = parseToml(text)
  if (isForeign(items, name)) return { ok: false, error: FOREIGN(name) }
  if (!hasServer(items, name)) return { ok: false, error: 'That server is no longer in the file.' }
  const lines = text.split('\n')
  const dropped = new Set<number>()
  for (const table of ownTables(items, name)) {
    for (let i = table.line; i < withBlank(blockEnd(table, items, lines), lines); i++) dropped.add(i)
  }
  return checked(text, { ok: true, text: render(lines, dropped, new Map()) })
}
