import { readdirSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { compareScreens } from '../perf/replay/compare'
import { parseFixture, type Fixture } from '../perf/replay/fixture'
import { screenAfter } from '../perf/replay/xtermScreen'

const base = (steps: Fixture['steps'], cols = 20, rows = 5): Fixture => ({ name: 't', cols, rows, steps, expect: { lines: [], cursor: { row: 0, col: 0 } } })
const b64 = (bytes: number[]) => Buffer.from(bytes).toString('base64')

describe('screenAfter', () => {
  it('returns visible lines without trailing blank lines, and the cursor', async () => {
    expect(await screenAfter(base([{ write: 'hello\r\nworld' }]))).toEqual({ lines: ['hello', 'world'], cursor: { row: 1, col: 5 } })
  })
  it('joins UTF-8 split across writes', async () => {
    const bytes = [...Buffer.from('مر')]
    const screen = await screenAfter(base([{ writeBase64: b64(bytes.slice(0, 3)) }, { writeBase64: b64(bytes.slice(3)) }]))
    expect(screen.lines).toEqual(['مر'])
  })
  it('uses Unicode 11 widths for wide characters and emoji', async () => {
    expect((await screenAfter(base([{ write: '你😀' }]))).cursor).toEqual({ row: 0, col: 4 })
  })
  it('applies resize steps', async () => {
    const screen = await screenAfter(base([{ resize: { cols: 4, rows: 3 } }, { write: 'abcdef' }]))
    expect(screen).toEqual({ lines: ['abcd', 'ef'], cursor: { row: 1, col: 2 } })
  })
  it('restores the main screen after the alternate screen', async () => {
    const screen = await screenAfter(base([{ write: 'main' }, { write: '\x1b[?1049halt' }, { write: '\x1b[?1049l' }]))
    expect(screen.lines).toEqual(['main'])
  })
  it('returns an empty list for a blank screen', async () => {
    expect(await screenAfter(base([]))).toEqual({ lines: [], cursor: { row: 0, col: 0 } })
  })
})

describe('replay fixtures', () => {
  const dir = resolve(__dirname, '../fixtures/replay')
  const files = readdirSync(dir).filter((f) => f.endsWith('.json'))
  it('has fixtures', () => expect(files.length).toBeGreaterThanOrEqual(5))
  it.each(files)('%s matches the Electron terminal engine', async (file) => {
    const fixture = parseFixture(JSON.parse(readFileSync(join(dir, file), 'utf8')))
    expect(compareScreens(fixture.expect, await screenAfter(fixture))).toEqual([])
  })
  it('catches a deliberate mismatch', async () => {
    const fixture = parseFixture(JSON.parse(readFileSync(join(dir, files[0]), 'utf8')))
    const wrong = { ...fixture.expect, lines: [...fixture.expect.lines.slice(0, -1), 'deliberately wrong'] }
    expect(compareScreens(wrong, await screenAfter(fixture)).length).toBeGreaterThan(0)
  })
})
