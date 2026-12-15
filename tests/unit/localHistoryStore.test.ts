import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, it } from 'vitest'
import { DAY_MS, pruneEntries, type HistoryEntry } from '../../src/shared/localHistoryCaps'
import { HistoryStore } from '../../src/main/localHistory/store'

const entry = (index: number, at: number, text = `v${index}`): HistoryEntry => ({ id: `e${index}`, at, source: 'you', text })

describe('history caps', () => {
  const now = 100 * DAY_MS
  const caps = { maxEntries: 3, maxAgeMs: 30 * DAY_MS, maxBytes: 1000 }

  it('keeps the newest entries up to the count cap', () => {
    const kept = pruneEntries([1, 2, 3, 4, 5].map((n) => entry(n, now - n)).reverse(), now, caps)
    expect(kept.map((e) => e.id)).toEqual(['e3', 'e2', 'e1'])
  })

  it('drops entries older than the age cap but always keeps the newest', () => {
    expect(pruneEntries([entry(1, now - 40 * DAY_MS), entry(2, now - 1)], now, caps).map((e) => e.id)).toEqual(['e2'])
    expect(pruneEntries([entry(1, now - 50 * DAY_MS), entry(2, now - 40 * DAY_MS)], now, caps).map((e) => e.id)).toEqual(['e2'])
  })

  it('drops the oldest entries over the byte cap', () => {
    const big = (n: number): HistoryEntry => entry(n, now - (10 - n), 'x'.repeat(400))
    expect(pruneEntries([big(1), big(2), big(3)], now, caps).map((e) => e.id)).toEqual(['e2', 'e3'])
  })
})

describe('history store', () => {
  const dirs: string[] = []
  const make = (delay = 5): { store: HistoryStore; root: string } => {
    const root = mkdtempSync(join(tmpdir(), 'dawsha-history-'))
    dirs.push(root)
    return { store: new HistoryStore(join(root, 'h'), undefined, Date.now, delay), root: join(root, 'h') }
  }
  afterEach(() => { while (dirs.length) rmSync(dirs.pop()!, { recursive: true, force: true }) })

  it('records, lists newest first and reads a version back', async () => {
    const { store } = make()
    await store.record('/proj', 'a.ts', 'one', { source: 'you', at: Date.now() - 2000 })
    await store.record('/proj', 'a.ts', 'two', { source: 'agent', by: 'Claude', at: Date.now() - 1000 })
    const list = await store.list('/proj', 'a.ts')
    expect(list.map((v) => [v.source, v.by])).toEqual([['agent', 'Claude'], ['you', undefined]])
    expect(await store.read('/proj', 'a.ts', list[1].id)).toBe('one')
    expect(await store.read('/proj', 'a.ts', 'nope')).toBeNull()
  })

  it('skips a snapshot identical to the latest and refuses huge text', async () => {
    const { store } = make()
    expect(await store.record('/proj', 'a.ts', 'same', { source: 'you' })).toBe(true)
    expect(await store.record('/proj', 'a.ts', 'same', { source: 'you' })).toBe(false)
    expect(await store.record('/proj', 'a.ts', 'x'.repeat(1024 * 1024 + 1), { source: 'you' })).toBe(false)
  })

  it('writes after the delay, atomically, and a new store reads it back', async () => {
    const { store, root } = make(20)
    await store.record('/proj', 'dir/a.ts', 'saved', { source: 'you' })
    expect(existsSync(root)).toBe(false)
    await new Promise((resolve) => setTimeout(resolve, 150))
    await store.flush()
    const project = readdirSync(root)[0]
    const files = readdirSync(join(root, project))
    expect(files.every((name) => name.endsWith('.json'))).toBe(true)
    expect(JSON.parse(readFileSync(join(root, project, files[0]), 'utf8')).entries[0].text).toBe('saved')
    const again = new HistoryStore(root)
    expect((await again.list('/proj', 'dir/a.ts')).length).toBe(1)
  })

  it('coalesces many saves into one write and flushes pending data on demand', async () => {
    const { store, root } = make(60_000)
    for (let n = 0; n < 5; n++) await store.record('/proj', 'a.ts', `v${n}`, { source: 'you' })
    expect(store.pending()).toBe(true)
    await store.flush()
    expect(store.pending()).toBe(false)
    expect(readdirSync(join(root, readdirSync(root)[0])).length).toBe(1)
  })

  it('keeps separate histories per project and per file, and flushes synchronously for a quit', async () => {
    const { store, root } = make(60_000)
    await store.record('/one', 'a.ts', 'x', { source: 'you' })
    await store.record('/two', 'a.ts', 'y', { source: 'you' })
    store.flushSync()
    expect(readdirSync(root).length).toBe(2)
    expect((await store.list('/one', 'b.ts')).length).toBe(0)
  })
})
