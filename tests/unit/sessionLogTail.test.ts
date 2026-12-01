import { existsSync } from 'node:fs'
import { appendFile, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { LOG_MAX_BYTES, createSessionLogTail, type LogParser, type LogRequest } from '../../src/main/sessionLogTail'

/** A parser that keeps every whole line it was fed. */
const lineList = (): LogParser<string[]> => {
  const seen: string[] = []
  return { feed: (text) => seen.push(...text.split('\n').filter(Boolean)), snapshot: () => [...seen] }
}

let folder = ''
let path = ''
let located = 0

const tailFor = (whole?: (text: string) => string[]) =>
  createSessionLogTail<string[]>({
    lines: lineList,
    ...(whole ? { whole } : {}),
    empty: [],
    locate: async () => {
      located += 1
      return { path }
    }
  })

const request = (version?: string): LogRequest => ({ agent: 'claude', sessionId: 's1', folder, ...(version ? { version } : {}) })

beforeEach(async () => {
  folder = await mkdtemp(join(tmpdir(), 'dawsha-tail-'))
  path = join(folder, 's1.jsonl')
  located = 0
})

afterEach(async () => {
  await rm(folder, { recursive: true, force: true })
})

describe('createSessionLogTail', () => {
  it('reads whole lines, then only what was added, and answers unchanged for the held version', async () => {
    const tail = tailFor()
    await writeFile(path, 'a\nb\npartial')
    const first = await tail(request())
    expect(first).toMatchObject({ status: 'ok', value: ['a', 'b'], truncated: false })
    if (first.status !== 'ok') return
    expect(await tail(request(first.version))).toEqual({ status: 'unchanged' })
    await appendFile(path, ' line\nc\n')
    const second = await tail(request(first.version))
    expect(second).toMatchObject({ status: 'ok', value: ['a', 'b', 'partial line', 'c'] })
    expect(located).toBe(1)
  })

  it('feeds a log in chunks without losing a line, even one longer than a chunk', async () => {
    const tail = createSessionLogTail<string[]>({ lines: lineList, empty: [], chunkBytes: 16, locate: async () => ({ path }) })
    const long = 'y'.repeat(100)
    await writeFile(path, `a\nbb\n${long}\nccc\ndd\npartial`)
    expect(await tail(request())).toMatchObject({ status: 'ok', value: ['a', 'bb', long, 'ccc', 'dd'] })
    await appendFile(path, ' line\n')
    expect(await tail(request())).toMatchObject({ status: 'ok', value: ['a', 'bb', long, 'ccc', 'dd', 'partial line'] })
  })

  it('reads a log again from the start when it shrank', async () => {
    const tail = tailFor()
    await writeFile(path, 'a\nb\nc\n')
    await tail(request())
    await writeFile(path, 'x\n')
    expect(await tail(request())).toMatchObject({ status: 'ok', value: ['x'] })
  })

  it('reads only the end of a log past the size limit, from a whole line', async () => {
    const tail = tailFor()
    const line = `${'x'.repeat(1023)}\n`
    await writeFile(path, line.repeat(LOG_MAX_BYTES / 1024 + 4))
    const result = await tail(request())
    expect(result.status).toBe('ok')
    if (result.status !== 'ok') return
    expect(result.truncated).toBe(true)
    expect(result.value.every((entry) => entry.length === 1023)).toBe(true)
  })

  it('answers no-session for a missing log or a Gemini log without a whole-file reader', async () => {
    const tail = tailFor()
    expect(await tail(request())).toEqual({ status: 'no-session' })
    await writeFile(path, '{}')
    expect(await tail({ agent: 'gemini', sessionId: 's1', folder })).toEqual({ status: 'no-session' })
  })

  it('reads a Gemini log whole', async () => {
    const tail = tailFor((text) => [text.trim()])
    await writeFile(path, '{"messages":[]}')
    expect(await tail({ agent: 'gemini', sessionId: 's1', folder })).toMatchObject({ status: 'ok', value: ['{"messages":[]}'] })
  })

  it('runs calls for one session one at a time, so none is parsed twice', async () => {
    const tail = tailFor()
    await writeFile(path, 'a\n')
    const results = await Promise.all([tail(request()), tail(request()), tail(request())])
    expect(results.map((result) => (result.status === 'ok' ? result.value : null))).toEqual([['a'], ['a'], ['a']])
  })
})

describe('a log that does not exist yet', () => {
  it('is looked for again once the miss time has passed, so a new session fills in', async () => {
    const tail = createSessionLogTail<string[]>({
      lines: lineList,
      empty: [],
      missTtlMs: 0,
      locate: async () => {
        located += 1
        return existsSync(path) ? { path } : null
      }
    })
    expect(await tail(request())).toEqual({ status: 'no-session' })
    await writeFile(path, 'first\n')
    expect(await tail(request())).toMatchObject({ status: 'ok', value: ['first'] })
  })

  it('stays missing within the miss time, so a missing log is not searched for on every poll', async () => {
    const tail = createSessionLogTail<string[]>({
      lines: lineList,
      empty: [],
      locate: async () => {
        located += 1
        return existsSync(path) ? { path } : null
      }
    })
    await tail(request())
    await writeFile(path, 'first\n')
    expect(await tail(request())).toEqual({ status: 'no-session' })
    expect(located).toBe(1)
  })

  it('lets a background reader remember a miss longer while a foreground reader still looks again', async () => {
    const tail = createSessionLogTail<string[]>({
      lines: lineList,
      empty: [],
      missTtlMs: 0,
      locate: async () => {
        located += 1
        return existsSync(path) ? { path } : null
      }
    })
    await tail(request(), { missTtlMs: 60_000 })
    await tail(request(), { missTtlMs: 60_000 })
    expect(located).toBe(1)
    await writeFile(path, 'first\n')
    expect(await tail(request(), { missTtlMs: 60_000 })).toEqual({ status: 'no-session' })
    expect(await tail(request())).toMatchObject({ status: 'ok', value: ['first'] })
    expect(located).toBe(2)
  })
})
