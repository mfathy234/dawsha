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

const keyPath = (parent: string, key: string): string => (/^[A-Za-z_$][\w$]*$/.test(key) ? (parent === '$' ? key : `${parent}.${key}`) : `${parent === '$' ? '' : parent}[${JSON.stringify(key)}]`)

export const MAX_DIFF_ROWS = 5000

const isPlain = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === 'object' && !Array.isArray(value)

function mixText(hash: number, text: string): number {
  let h = hash
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619)
  return h >>> 0
}

type Hashes = Map<object, string>

/** A fingerprint of a subtree, built from its children's fingerprints, so equal subtrees are skipped without walking them again. */
function fingerprint(value: unknown, memo: Hashes): string {
  if (value === null || typeof value !== 'object') return `${typeof value}:${Object.is(value, -0) ? '-0' : String(value)}`
  const known = memo.get(value)
  if (known !== undefined) return known
  let a = 2166136261
  let b = 5381
  const feed = (text: string): void => {
    a = mixText(a, text)
    b = mixText(b, `${text.length}${text}`)
  }
  if (Array.isArray(value)) {
    feed('[')
    for (const item of value) feed(fingerprint(item, memo))
  } else {
    feed('{')
    for (const key of Object.keys(value).sort()) {
      feed(key)
      feed(fingerprint((value as Record<string, unknown>)[key], memo))
    }
  }
  const result = `${Array.isArray(value) ? 'a' : 'o'}${a.toString(36)}${b.toString(36)}`
  memo.set(value, result)
  return result
}

export interface JsonDiff {
  changes: JsonChange[]
  /** More differences exist than the row cap allows. */
  truncated: boolean
}

/** Every value that differs between two documents, by path. Objects are compared by key and arrays by index. */
export function diffJsonLimited(before: unknown, after: unknown, limit = MAX_DIFF_ROWS): JsonDiff {
  const changes: JsonChange[] = []
  let truncated = false
  const left = new Map<object, string>()
  const right = new Map<object, string>()
  const push = (change: JsonChange): void => {
    if (changes.length >= limit) truncated = true
    else changes.push(change)
  }
  const walk = (a: unknown, b: unknown, path: string): void => {
    if (truncated) return
    if (a !== null && b !== null && typeof a === 'object' && typeof b === 'object' && Array.isArray(a) === Array.isArray(b)) {
      if (fingerprint(a, left) === fingerprint(b, right)) return
      if (Array.isArray(a) && Array.isArray(b)) {
        for (let i = 0; i < Math.max(a.length, b.length); i++) {
          const child = `${path === '$' ? '' : path}[${i}]`
          if (i >= a.length) push({ path: child, kind: 'added', after: b[i] })
          else if (i >= b.length) push({ path: child, kind: 'removed', before: a[i] })
          else walk(a[i], b[i], child)
        }
      } else if (isPlain(a) && isPlain(b)) {
        for (const key of new Set([...Object.keys(a), ...Object.keys(b)])) {
          const child = keyPath(path, key)
          if (!Object.hasOwn(a, key)) push({ path: child, kind: 'added', after: b[key] })
          else if (!Object.hasOwn(b, key)) push({ path: child, kind: 'removed', before: a[key] })
          else walk(a[key], b[key], child)
        }
      }
      return
    }
    if (!Object.is(a, b)) push({ path, kind: 'changed', before: a, after: b })
  }
  walk(before, after, '$')
  return { changes, truncated }
}

export const diffJson = (before: unknown, after: unknown): JsonChange[] => diffJsonLimited(before, after, Number.MAX_SAFE_INTEGER).changes

/** A value as one line of JSON, cut so a huge subtree cannot fill the screen. */
export function showValue(value: unknown, max = 300): string {
  if (value === undefined) return ''
  const text = JSON.stringify(value)
  return text.length > max ? `${text.slice(0, max)}…` : text
}

export function summariseChanges(changes: readonly JsonChange[]): string {
  if (changes.length === 0) return 'The documents match.'
  const count = (kind: JsonChangeKind): number => changes.filter((change) => change.kind === kind).length
  const parts = [`${count('changed')} changed`, `${count('added')} added`, `${count('removed')} removed`].filter((part) => !part.startsWith('0 '))
  return parts.join(', ')
}

export const WORKER_THRESHOLD = 256 * 1024
export const MAX_JSON_BYTES = 20 * 1024 * 1024

export type JsonJob = { op: 'format' | 'minify'; text: string } | { op: 'diff'; before: string; after: string }

export type JsonJobResult =
  | { ok: true; text: string }
  | { ok: true; diff: JsonDiff }
  | { ok: false; side: 'before' | 'after' | 'text'; message: string; line: number; column: number }

const tooBig = (text: string): boolean => text.length > MAX_JSON_BYTES

/** Runs one formatter or diff job. The same code runs in the page for small input and in a worker for large input. */
export function runJsonJob(job: JsonJob): JsonJobResult {
  const refuse = (side: 'before' | 'after' | 'text'): JsonJobResult => ({ ok: false, side, message: `This document is larger than ${MAX_JSON_BYTES / 1024 / 1024} MB, so it is not processed.`, line: 1, column: 1 })
  if (job.op !== 'diff') {
    if (tooBig(job.text)) return refuse('text')
    const result = job.op === 'format' ? formatJson(job.text) : minifyJson(job.text)
    return result.ok ? result : { ok: false, side: 'text', message: result.message, line: result.line, column: result.column }
  }
  if (tooBig(job.before)) return refuse('before')
  if (tooBig(job.after)) return refuse('after')
  const before = parseJson(job.before)
  if (!before.ok) return { ok: false, side: 'before', message: before.message, line: before.line, column: before.column }
  const after = parseJson(job.after)
  if (!after.ok) return { ok: false, side: 'after', message: after.message, line: after.line, column: after.column }
  return { ok: true, diff: diffJsonLimited(before.value, after.value) }
}
