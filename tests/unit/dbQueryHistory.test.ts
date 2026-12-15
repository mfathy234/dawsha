import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { HISTORY_LIMIT, HISTORY_SQL_CHARS, QueryHistory } from '../../src/main/db/queryHistory'

let dir: string
beforeEach(() => { dir = mkdtempSync(join(tmpdir(), 'dawsha-dbhist-')) })
afterEach(() => rmSync(dir, { recursive: true, force: true }))

const entry = (sql: string, connectionId = 'c1') => ({ connectionId, sql, at: 1, ms: 2, rows: 3 })

describe('QueryHistory', () => {
  it('keeps the newest 100 and moves a repeated statement to the top', async () => {
    const history = new QueryHistory(join(dir, 'h.json'), 10_000)
    for (let i = 0; i < HISTORY_LIMIT + 20; i++) await history.add(entry('select ' + i))
    await history.add(entry('select 119'))
    const list = await history.list('c1')
    expect(list).toHaveLength(HISTORY_LIMIT)
    expect(list[0].sql).toBe('select 119')
    expect(list.filter((e) => e.sql === 'select 119')).toHaveLength(1)
    await history.flush()
  })

  it('cuts each statement at 10 KB and separates connections', async () => {
    const history = new QueryHistory(join(dir, 'h.json'), 10_000)
    await history.add(entry('x'.repeat(HISTORY_SQL_CHARS * 2)))
    await history.add(entry('select 1', 'other'))
    expect((await history.list('c1'))[0].sql).toHaveLength(HISTORY_SQL_CHARS)
    expect(await history.list('other')).toHaveLength(1)
    await history.flush()
  })

  it('writes debounced and atomically, then loads it back', async () => {
    const file = join(dir, 'h.json')
    const history = new QueryHistory(file, 10_000)
    await history.add(entry('select 1'))
    expect(() => readFileSync(file)).toThrow()
    await history.flush()
    expect(JSON.parse(readFileSync(file, 'utf8')).entries).toHaveLength(1)
    expect(await new QueryHistory(file).list('c1')).toHaveLength(1)
  })

  it('forgets a removed connection', async () => {
    const history = new QueryHistory(join(dir, 'h.json'), 10_000)
    await history.add(entry('select 1'))
    await history.forget('c1')
    expect(await history.list('c1')).toEqual([])
    await history.flush()
  })
})
