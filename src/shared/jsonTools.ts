export type JsonParse = { ok: true; value: unknown } | { ok: false; message: string; line: number; column: number }

export type JsonChangeKind = 'added' | 'removed' | 'changed'

export interface JsonChange {
  path: string
  kind: JsonChangeKind
  before?: unknown
  after?: unknown
}

export function positionOf(text: string, offset: number): { line: number; column: number } {
  const clamped = Math.max(0, Math.min(offset, text.length))
  const before = text.slice(0, clamped)
  const line = before.split('\n').length
  return { line, column: clamped - (before.lastIndexOf('\n') + 1) + 1 }
}

class JsonSyntax extends Error {
  constructor(message: string, readonly offset: number) {
    super(message)
  }
}

const WHITESPACE = /[ \t\n\r]/
const NUMBER = /-?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?/y

/** Finds the first syntax error, so the message and position do not depend on the engine's wording. */
function locateError(text: string): JsonSyntax | null {
  let i = 0
  const skip = (): void => {
    while (i < text.length && WHITESPACE.test(text[i])) i++
  }
  const found = (): string => (i >= text.length ? 'the end of the text' : `"${text[i]}"`)
  const fail = (expected: string): never => {
    throw new JsonSyntax(i >= text.length ? `The text ends where ${expected} should be.` : `Found ${found()} where ${expected} should be.`, i)
  }
  const string = (): void => {
    i++
    for (;;) {
      if (i >= text.length) throw new JsonSyntax('The string is never closed.', i)
      const ch = text[i]
      if (ch === '"') { i++; return }
      if (ch === '\n' || ch < ' ') throw new JsonSyntax('A string cannot contain a raw line break or control character.', i)
      if (ch === '\\') {
        const next = text[i + 1]
        if (next === 'u') {
          if (!/^[0-9a-fA-F]{4}$/.test(text.slice(i + 2, i + 6))) throw new JsonSyntax('A \\u escape needs four hex digits.', i)
          i += 6
        } else if (next !== undefined && '"\\/bfnrt'.includes(next)) i += 2
        else throw new JsonSyntax('This escape sequence is not valid.', i)
      } else i++
    }
  }
  const value = (): void => {
    skip()
    const ch = text[i]
    if (ch === '{') {
      i++
      skip()
      if (text[i] === '}') { i++; return }
      for (;;) {
        skip()
        if (text[i] !== '"') fail('a property name in double quotes')
        string()
        skip()
        if (text[i] !== ':') fail('a colon')
        i++
        value()
        skip()
        if (text[i] === ',') { i++; continue }
        if (text[i] === '}') { i++; return }
        fail("a comma or '}'")
      }
    }
    if (ch === '[') {
      i++
      skip()
      if (text[i] === ']') { i++; return }
      for (;;) {
        value()
        skip()
        if (text[i] === ',') { i++; continue }
        if (text[i] === ']') { i++; return }
        fail("a comma or ']'")
      }
    }
    if (ch === '"') return string()
    for (const word of ['true', 'false', 'null']) {
      if (text.startsWith(word, i)) { i += word.length; return }
    }
    NUMBER.lastIndex = i
    const number = NUMBER.exec(text)
    if (number) { i += number[0].length; return }
    fail('a value')
  }
  try {
    value()
    skip()
    if (i < text.length) fail('the end of the document')
    return null
  } catch (error) {
    return error instanceof JsonSyntax ? error : null
  }
}

export function parseJson(text: string): JsonParse {
  if (text.trim() === '') return { ok: false, message: 'There is no JSON here yet.', line: 1, column: 1 }
  try {
    return { ok: true, value: JSON.parse(text) }
  } catch (error) {
    const found = locateError(text)
    if (found) return { ok: false, message: found.message, ...positionOf(text, found.offset) }
    return { ok: false, message: error instanceof Error ? error.message : 'Invalid JSON', ...positionOf(text, text.length) }
  }
}

export const describeJsonError = (error: Extract<JsonParse, { ok: false }>): string => `Line ${error.line}, column ${error.column}: ${error.message}`

export function formatJson(text: string, indent = 2): { ok: true; text: string } | Extract<JsonParse, { ok: false }> {
  const parsed = parseJson(text)
  return parsed.ok ? { ok: true, text: JSON.stringify(parsed.value, null, indent) } : parsed
}

export function minifyJson(text: string): { ok: true; text: string } | Extract<JsonParse, { ok: false }> {
  const parsed = parseJson(text)
  return parsed.ok ? { ok: true, text: JSON.stringify(parsed.value) } : parsed
}

const isContainer = (value: unknown): value is Record<string, unknown> | unknown[] => value !== null && typeof value === 'object'

const keyPath = (parent: string, key: string): string => (/^[A-Za-z_$][\w$]*$/.test(key) ? (parent === '$' ? key : `${parent}.${key}`) : `${parent === '$' ? '' : parent}[${JSON.stringify(key)}]`)

/** Every value that differs between two documents, by path: arrays are compared by index. */
export function diffJson(before: unknown, after: unknown): JsonChange[] {
  const changes: JsonChange[] = []
  const walk = (a: unknown, b: unknown, path: string): void => {
    if (isContainer(a) && isContainer(b) && Array.isArray(a) === Array.isArray(b)) {
      if (Array.isArray(a) && Array.isArray(b)) {
        for (let i = 0; i < Math.max(a.length, b.length); i++) {
          const child = `${path === '$' ? '' : path}[${i}]`
          if (i >= a.length) changes.push({ path: child, kind: 'added', after: b[i] })
          else if (i >= b.length) changes.push({ path: child, kind: 'removed', before: a[i] })
          else walk(a[i], b[i], child)
        }
      } else {
        const left = a as Record<string, unknown>
        const right = b as Record<string, unknown>
        for (const key of new Set([...Object.keys(left), ...Object.keys(right)])) {
          const child = keyPath(path, key)
          const inLeft = Object.hasOwn(left, key)
          const inRight = Object.hasOwn(right, key)
          if (!inLeft) changes.push({ path: child, kind: 'added', after: right[key] })
          else if (!inRight) changes.push({ path: child, kind: 'removed', before: left[key] })
          else walk(left[key], right[key], child)
        }
      }
      return
    }
    if (!Object.is(a, b)) changes.push({ path, kind: 'changed', before: a, after: b })
  }
  walk(before, after, '$')
  return changes
}

export function showValue(value: unknown): string {
  return value === undefined ? '' : JSON.stringify(value)
}

export function summariseChanges(changes: readonly JsonChange[]): string {
  if (changes.length === 0) return 'The documents match.'
  const count = (kind: JsonChangeKind): number => changes.filter((change) => change.kind === kind).length
  const parts = [`${count('changed')} changed`, `${count('added')} added`, `${count('removed')} removed`].filter((part) => !part.startsWith('0 '))
  return parts.join(', ')
}
