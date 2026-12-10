export type JsonKind = 'object' | 'array' | 'string' | 'number' | 'boolean' | 'null'

export interface JsonNode {
  kind: JsonKind
  key: string | null
  path: string
  text: string
  children: JsonNode[]
}

export interface JsonRow {
  path: string
  depth: number
  key: string | null
  kind: JsonKind
  text: string
  foldable: boolean
  folded: boolean
  closer: boolean
  comma: boolean
  count: number
}

const KEY_OK = /^[A-Za-z_$][\w$]*$/

export function buildJson(value: unknown, key: string | null = null, path = '$'): JsonNode {
  if (value === null) return { kind: 'null', key, path, text: 'null', children: [] }
  if (Array.isArray(value)) return { kind: 'array', key, path, text: '', children: value.map((item, index) => buildJson(item, null, `${path}[${index}]`)) }
  switch (typeof value) {
    case 'string':
      return { kind: 'string', key, path, text: JSON.stringify(value), children: [] }
    case 'number':
      return { kind: 'number', key, path, text: String(value), children: [] }
    case 'boolean':
      return { kind: 'boolean', key, path, text: String(value), children: [] }
    default:
      return {
        kind: 'object',
        key,
        path,
        text: '',
        children: Object.entries(value as Record<string, unknown>).map(([name, item]) => buildJson(item, name, KEY_OK.test(name) ? `${path}.${name}` : `${path}[${JSON.stringify(name)}]`))
      }
  }
}

export function parseJson(text: string): { ok: true; value: unknown } | { ok: false } {
  try {
    return { ok: true, value: JSON.parse(text) }
  } catch {
    return { ok: false }
  }
}

export const isContainer = (node: JsonNode): boolean => node.kind === 'object' || node.kind === 'array'

export function containerPaths(node: JsonNode): string[] {
  return isContainer(node) ? [node.path, ...node.children.flatMap(containerPaths)] : []
}

export function foldedAtDepth(root: JsonNode, depth: number, level = 0): Set<string> {
  const out = new Set<string>()
  const visit = (node: JsonNode, at: number): void => {
    if (!isContainer(node)) return
    if (at >= depth) out.add(node.path)
    for (const child of node.children) visit(child, at + 1)
  }
  visit(root, level)
  return out
}

export function toggled(folded: ReadonlySet<string>, path: string): Set<string> {
  const next = new Set(folded)
  if (next.has(path)) next.delete(path)
  else next.add(path)
  return next
}

export function visibleRows(root: JsonNode, folded: ReadonlySet<string>): JsonRow[] {
  const rows: JsonRow[] = []
  const visit = (node: JsonNode, depth: number, last: boolean): void => {
    if (!isContainer(node)) {
      rows.push({ path: node.path, depth, key: node.key, kind: node.kind, text: node.text, foldable: false, folded: false, closer: false, comma: !last, count: 0 })
      return
    }
    const isFolded = folded.has(node.path)
    const open = node.kind === 'array' ? '[' : '{'
    const close = node.kind === 'array' ? ']' : '}'
    if (isFolded || node.children.length === 0) {
      rows.push({ path: node.path, depth, key: node.key, kind: node.kind, text: node.children.length === 0 ? `${open}${close}` : `${open} … ${close}`, foldable: node.children.length > 0, folded: isFolded, closer: false, comma: !last, count: node.children.length })
      return
    }
    rows.push({ path: node.path, depth, key: node.key, kind: node.kind, text: open, foldable: true, folded: false, closer: false, comma: false, count: node.children.length })
    node.children.forEach((child, index) => visit(child, depth + 1, index === node.children.length - 1))
    rows.push({ path: node.path, depth, key: null, kind: node.kind, text: close, foldable: false, folded: false, closer: true, comma: !last, count: 0 })
  }
  visit(root, 0, true)
  return rows
}

export function queryPath(value: unknown, expression: string): { found: boolean; value?: unknown } {
  const source = expression.trim()
  if (!source.startsWith('$')) return { found: false }
  const steps = [...source.slice(1).matchAll(/\.([A-Za-z_$][\w$]*)|\[(\d+)\]|\["([^"]*)"\]/g)]
  const consumed = steps.reduce((total, step) => total + step[0].length, 0)
  if (consumed !== source.length - 1) return { found: false }
  let current: unknown = value
  for (const step of steps) {
    const key = step[1] ?? step[3] ?? Number(step[2])
    if (current === null || typeof current !== 'object' || !(key in (current as object))) return { found: false }
    current = (current as Record<string, unknown>)[key as string]
  }
  return { found: true, value: current }
}

export function countMatches(text: string, query: string): number {
  if (query === '') return 0
  const lower = text.toLowerCase()
  const needle = query.toLowerCase()
  let count = 0
  for (let at = lower.indexOf(needle); at >= 0; at = lower.indexOf(needle, at + needle.length)) count += 1
  return count
}

export function prettyJson(text: string): string | null {
  const parsed = parseJson(text)
  return parsed.ok ? JSON.stringify(parsed.value, null, 2) : null
}
