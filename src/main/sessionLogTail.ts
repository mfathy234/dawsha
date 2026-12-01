/**
 * Follows agent session logs for any reader of them (the timeline, the chat inventory). Claude and Codex logs
 * only grow, so each call parses just the bytes added since the last one; a log that shrank or was replaced is
 * read again from the start. Gemini keeps one JSON file it rewrites, so it is read whole. Calls for one session
 * run one at a time, and a caller that already holds the current version gets 'unchanged'.
 */
import { open, stat } from 'node:fs/promises'

export const LOG_MAX_BYTES = 8 * 1024 * 1024
/** How long a log that was not found stays not found before looking again. */
const MISS_TTL_MS = 15_000

export type LogAgent = 'claude' | 'codex' | 'gemini'

/** Reads log text fed in whole lines and keeps its state between pieces. */
export interface LogParser<S> {
  feed(text: string): void
  snapshot(): S
}

export interface LogRequest {
  agent: LogAgent
  sessionId?: string
  folder: string
  version?: string
}

export type LogResult<S> =
  | { status: 'ok'; value: S; version: string; truncated: boolean; modifiedAt: number }
  | { status: 'unchanged' }
  | { status: 'no-session' }

export interface LogTailOptions<S> {
  /** A fresh parser for an append-only line log. */
  lines(agent: 'claude' | 'codex'): LogParser<S>
  /** Reads a Gemini log whole; without it Gemini sessions answer 'no-session'. */
  whole?(text: string): S
  /** What a log too big to read whole gives. */
  empty: S
  /** Finds a session's log file. */
  locate(request: LogRequest): Promise<{ path: string } | null>
  /** How many sessions stay parsed. */
  cacheLimit?: number
  /** How long a missing log is remembered as missing; a reader that waits for a new session's first line asks sooner. */
  missTtlMs?: number
  /** Feed the parser at most this many bytes at a time, so reading a big log never holds all of it in one buffer. */
  chunkBytes?: number
}

interface Cached<S> {
  path: string
  parser: LogParser<S> | null
  offset: number
  size: number
  mtime: number
  truncated: boolean
  version: string
  value: S
}

interface Located {
  path: string | null
  at: number
}

/** Reads bytes from `offset`, cut at the last newline so a half-written line waits for the next read. */
export async function readLines(path: string, offset: number, size: number): Promise<{ text: string; used: number }> {
  if (size <= offset) return { text: '', used: 0 }
  const handle = await open(path, 'r')
  try {
    const buffer = Buffer.alloc(size - offset)
    const { bytesRead } = await handle.read(buffer, 0, buffer.length, offset)
    const end = buffer.subarray(0, bytesRead).lastIndexOf(0x0a)
    if (end < 0) return { text: '', used: 0 }
    return { text: buffer.subarray(0, end + 1).toString('utf8'), used: end + 1 }
  } finally {
    await handle.close()
  }
}

/** Feeds a parser from `offset` to `size` in pieces of about `chunk` bytes, each cut at a whole line; returns where the whole lines ended. */
async function feedFrom<S>(parser: LogParser<S>, path: string, offset: number, size: number, chunk: number): Promise<{ fed: boolean; end: number }> {
  let at = offset
  let fed = false
  while (at < size) {
    let read = await readLines(path, at, Math.min(size, at + chunk))
    if (read.used === 0 && at + chunk < size) read = await readLines(path, at, size)
    if (read.used === 0) break
    parser.feed(read.text)
    fed = true
    at += read.used
  }
  return { fed, end: at }
}

/** Where to start reading: the whole file, or its last LOG_MAX_BYTES from the next whole line. */
export async function startOffset(path: string, size: number): Promise<{ offset: number; truncated: boolean }> {
  if (size <= LOG_MAX_BYTES) return { offset: 0, truncated: false }
  const from = size - LOG_MAX_BYTES
  const handle = await open(path, 'r')
  try {
    const buffer = Buffer.alloc(Math.min(65536, size - from))
    const { bytesRead } = await handle.read(buffer, 0, buffer.length, from)
    const newline = buffer.subarray(0, bytesRead).indexOf(0x0a)
    return { offset: newline < 0 ? size : from + newline + 1, truncated: true }
  } finally {
    await handle.close()
  }
}

export async function readWhole(path: string, size: number): Promise<string> {
  const handle = await open(path, 'r')
  try {
    const buffer = Buffer.alloc(size)
    const { bytesRead } = await handle.read(buffer, 0, size, 0)
    return buffer.subarray(0, bytesRead).toString('utf8')
  } finally {
    await handle.close()
  }
}

function remember<V>(map: Map<string, V>, key: string, value: V, limit: number): void {
  map.delete(key)
  map.set(key, value)
  while (map.size > limit) {
    const oldest = map.keys().next().value
    if (oldest === undefined) break
    map.delete(oldest)
  }
}

/** A reader of session logs with its own cache. Each feature keeps one, so their parsers never mix. */
/** Per call: a background reader that polls many sessions can remember a missing log for longer than the default. */
export interface LogReadOptions {
  missTtlMs?: number
}

export function createSessionLogTail<S>(options: LogTailOptions<S>): (request: LogRequest, call?: LogReadOptions) => Promise<LogResult<S>> {
  const limit = options.cacheLimit ?? 5
  const missTtl = options.missTtlMs ?? MISS_TTL_MS
  const located = new Map<string, Located>()
  const parsed = new Map<string, Cached<S>>()
  const locks = new Map<string, Promise<unknown>>()
  let counter = 0
  const keyOf = (request: LogRequest): string => `${request.agent}:${request.sessionId ?? ''}`

  async function pathFor(request: LogRequest, now: number, ttl: number): Promise<string | null> {
    const key = keyOf(request)
    const known = located.get(key)
    if (known?.path) {
      try {
        if ((await stat(known.path)).isFile()) return known.path
      } catch {
        located.delete(key)
      }
    } else if (known && now - known.at < ttl) {
      return null
    }
    const found = await options.locate(request)
    remember(located, key, { path: found?.path ?? null, at: now }, limit)
    return found?.path ?? null
  }

  async function refresh(agent: LogAgent, path: string, cached: Cached<S> | undefined, size: number, mtime: number): Promise<Cached<S>> {
    if (agent === 'gemini') {
      const tooBig = size > LOG_MAX_BYTES
      counter += 1
      const value = tooBig || !options.whole ? options.empty : options.whole(await readWhole(path, size))
      return { path, parser: null, offset: size, size, mtime, truncated: tooBig, version: `${counter}`, value }
    }
    const reuse = cached !== undefined && cached.path === path && cached.parser !== null && size >= cached.offset
    const parser = reuse ? (cached.parser as LogParser<S>) : options.lines(agent)
    const start = reuse ? { offset: cached.offset, truncated: cached.truncated } : await startOffset(path, size)
    const { fed, end } = await feedFrom(parser, path, start.offset, size, options.chunkBytes ?? Infinity)
    counter += 1
    const changed = !reuse || fed
    return {
      path,
      parser,
      offset: end,
      size,
      mtime,
      truncated: start.truncated,
      version: changed || !cached ? `${counter}` : cached.version,
      value: changed || !cached ? parser.snapshot() : cached.value
    }
  }

  async function load(request: LogRequest, call: LogReadOptions | undefined): Promise<LogResult<S>> {
    try {
      if (request.agent === 'gemini' && !options.whole) return { status: 'no-session' }
      const path = await pathFor(request, Date.now(), call?.missTtlMs ?? missTtl)
      if (!path) return { status: 'no-session' }
      const info = await stat(path)
      const key = keyOf(request)
      const mtime = Math.round(info.mtimeMs)
      let cached = parsed.get(key)
      if (!cached || cached.path !== path || cached.size !== info.size || cached.mtime !== mtime) {
        cached = await refresh(request.agent, path, cached, info.size, mtime)
      }
      remember(parsed, key, cached, limit)
      const version = `${key}#${cached.version}`
      if (request.version !== undefined && request.version === version) return { status: 'unchanged' }
      return { status: 'ok', value: cached.value, version, truncated: cached.truncated, modifiedAt: cached.mtime }
    } catch {
      return { status: 'no-session' }
    }
  }

  return (request, call) => {
    const key = keyOf(request)
    const next = (locks.get(key) ?? Promise.resolve()).then(() => load(request, call))
    const tail = next.catch(() => undefined)
    locks.set(key, tail)
    void tail.then(() => {
      if (locks.get(key) === tail) locks.delete(key)
    })
    return next
  }
}
