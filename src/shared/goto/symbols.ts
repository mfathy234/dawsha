import type { GotoItem } from './index'

export interface SymbolTarget {
  path: string
  line: number
  column: number
  label: string
}

const TYPE_KINDS = new Map<number, string>([[5, 'class'], [10, 'enum'], [11, 'interface'], [23, 'struct'], [26, 'type parameter']])
const MEMBER_KINDS = new Map<number, string>([[6, 'method'], [7, 'property'], [8, 'field'], [9, 'constructor'], [12, 'function'], [13, 'variable'], [14, 'constant'], [22, 'enum member'], [24, 'event']])

const toPrefixed = (prefix: string, path: string): string => (prefix === '' || path.startsWith(`${prefix}/`) ? path : `${prefix}/${path}`)
const slashes = (path: string): string => path.replace(/\\/g, '/').replace(/\/+$/, '')

/** A file uri as a path under the project folder, or null when it points elsewhere. */
export function projectPathFromUri(uri: string, folder: string): string | null {
  if (!uri.startsWith('file://')) return null
  let path: string
  try { path = decodeURIComponent(uri.slice('file://'.length)) } catch { return null }
  if (/^\/[a-zA-Z]:/.test(path)) path = path.slice(1)
  const root = slashes(folder)
  const same = (a: string, b: string): boolean => (/^[a-zA-Z]:/.test(root) ? a.toLowerCase() === b.toLowerCase() : a === b)
  const file = slashes(path)
  if (file.length <= root.length || !same(file.slice(0, root.length), root) || file[root.length] !== '/') return null
  return file.slice(root.length + 1)
}

interface RawSymbol {
  name?: unknown
  kind?: unknown
  containerName?: unknown
  location?: { uri?: unknown; range?: { start?: { line?: unknown; character?: unknown } } }
}

/** Workspace symbols from a language server as list items: types and members only. */
export function lspSymbolItems(raw: unknown, folder: string, prefix: string): GotoItem[] {
  if (!Array.isArray(raw)) return []
  const items: GotoItem[] = []
  for (const value of raw as RawSymbol[]) {
    if (!value || typeof value !== 'object' || typeof value.name !== 'string' || typeof value.kind !== 'number') continue
    const label = TYPE_KINDS.get(value.kind) ?? MEMBER_KINDS.get(value.kind)
    const uri = value.location?.uri
    if (!label || typeof uri !== 'string') continue
    const inside = projectPathFromUri(uri, folder)
    if (inside === null) continue
    const start = value.location?.range?.start
    const line = typeof start?.line === 'number' ? start.line + 1 : 1
    const column = typeof start?.character === 'number' ? start.character + 1 : 1
    const path = toPrefixed(prefix, inside)
    const owner = typeof value.containerName === 'string' && value.containerName !== '' ? `${value.containerName} · ` : ''
    const target: SymbolTarget = { path, line, column, label }
    items.push({ id: `${TYPE_KINDS.has(value.kind) ? 'type' : 'symbol'}:${path}:${line}:${value.name}`, kind: TYPE_KINDS.has(value.kind) ? 'type' : 'symbol', name: value.name, detail: `${owner}${inside}`, data: target })
  }
  return items
}

const TYPE_WORDS = 'class|interface|struct|record|enum|type|function|def|delegate'
const MEMBER_MODIFIERS = 'public|private|protected|internal|static|override|virtual|abstract|async|sealed|readonly|export'
const MAX_LETTERS = 12

/** Declarations whose name holds the typed letters in order, so a camel-case search finds them without a symbol server. */
export function declarationRegexes(query: string): string[] {
  const letters = [...query].filter((char) => /[A-Za-z0-9_]/.test(char)).slice(0, MAX_LETTERS)
  if (letters.length === 0) return []
  const name = `${letters.map((letter) => `\\w*${letter}`).join('')}\\w*`
  return [
    `\\b(?:${TYPE_WORDS})\\s+${name}\\b`,
    `\\b(?:${MEMBER_MODIFIERS})\\s[^;=()]*\\b${name}\\s*(?:<[^;()]*>)?\\s*\\(`,
    `^\\s+(?:async\\s+)?${name}\\s*(?:<[^;()]*>)?\\s*\\([^)]*\\)\\s*(?::[^{;=]+)?\\{`
  ]
}

const TYPE_DECLARATION = new RegExp(`\\b(class|interface|struct|record|enum|type|delegate)\\s+([A-Za-z_$][\\w$]*)`)
const FUNCTION_DECLARATION = /\b(?:function|def)\s+([A-Za-z_$][\w$]*)/
const MEMBER_DECLARATION = new RegExp(`\\b(?:${MEMBER_MODIFIERS})\\s[^;=()]*?\\b([A-Za-z_$][\\w$]*)\\s*(?:<[^;()]*>)?\\s*\\(`)

const INDENTED_METHOD = /^\s*(?:async\s+)?([A-Za-z_$][\w$]*)\s*(?:<[^;()]*>)?\s*\([^)]*\)\s*(?::[^{;=]+)?\{/
const NOT_A_NAME = new Set(['if', 'for', 'while', 'switch', 'catch', 'return', 'function', 'constructor'])

interface MatchedFile { path: string; matches: Array<{ line: number; text: string }> }

/** Items from the lines a declaration search matched. */
export function declarationItems(files: readonly MatchedFile[], prefix: string): GotoItem[] {
  const items: GotoItem[] = []
  for (const file of files) {
    const path = toPrefixed(prefix, file.path)
    for (const match of file.matches) {
      const type = TYPE_DECLARATION.exec(match.text)
      const fn = type ? null : FUNCTION_DECLARATION.exec(match.text)
      const member = type || fn ? null : (MEMBER_DECLARATION.exec(match.text) ?? INDENTED_METHOD.exec(match.text))
      const name = type?.[2] ?? fn?.[1] ?? member?.[1]
      if (!name || (!type && NOT_A_NAME.has(name))) continue
      const kind = type ? 'type' : 'symbol'
      const label = type ? type[1] : fn ? 'function' : 'method'
      const column = Math.max(1, match.text.indexOf(name) + 1)
      const target: SymbolTarget = { path, line: match.line, column, label }
      items.push({ id: `${kind}:${path}:${match.line}:${name}`, kind, name, detail: file.path, data: target })
    }
  }
  return items
}
