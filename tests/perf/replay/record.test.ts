import { mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { test } from 'vitest'
import type { Fixture } from './fixture'
import { screenAfter } from './xtermScreen'

// Records terminal replay fixtures: the expected screen comes from @xterm/headless, the engine
// Electron Dawsha draws with, so the native terminal must reproduce it. Inputs are synthetic
// (no real session output). Run: npx vitest run -c tests/perf/replay/vitest.record.config.ts
const b64 = (text: string, from: number, to?: number): string => Buffer.from(Buffer.from(text).subarray(from, to)).toString('base64')
const ARABIC = 'مرحبا بالعالم'

const inputs: Omit<Fixture, 'expect'>[] = [
  { name: 'mixed-arabic-english', cols: 40, rows: 6, steps: [{ write: `$ echo hi\r\nhi\r\n${ARABIC} hello 123\r\n$ ` }] },
  { name: 'split-utf8', cols: 30, rows: 4, steps: [{ writeBase64: b64(ARABIC, 0, 5) }, { writeBase64: b64(ARABIC, 5, 11) }, { writeBase64: b64(ARABIC, 11) }] },
  { name: 'wide-and-emoji', cols: 20, rows: 4, steps: [{ write: '你好 ok\r\n😀✅ done\r\ne\u0301 combining' }] },
  { name: 'resize-rewrap', cols: 20, rows: 5, steps: [{ write: 'the quick brown fox jumps' }, { resize: { cols: 10, rows: 5 } }, { write: '\r\nafter' }] },
  { name: 'alternate-screen', cols: 30, rows: 5, steps: [{ write: 'shell prompt $ ' }, { write: '\x1b[?1049h\x1b[2J\x1b[Hfull screen app' }, { write: '\x1b[?1049l' }] },
  { name: 'colors-and-cursor-moves', cols: 30, rows: 5, steps: [{ write: '\x1b[31mred\x1b[0m plain\r\n\x1b[1;32mbold green\x1b[0m\x1b[2;20Hright\x1b[1;1Hx' }] },
  { name: 'erase-and-overwrite', cols: 30, rows: 4, steps: [{ write: 'progress 10%\r' }, { write: 'progress 50%\r' }, { write: 'progress 100%\x1b[K\r\ndone' }] },
  { name: 'scroll-past-bottom', cols: 20, rows: 3, steps: [{ write: 'one\r\ntwo\r\nthree\r\nfour\r\nfive' }] }
]

test('record replay fixtures', async () => {
  const dir = resolve(__dirname, '../../fixtures/replay')
  mkdirSync(dir, { recursive: true })
  for (const input of inputs) {
    const draft: Fixture = { ...input, expect: { lines: [], cursor: { row: 0, col: 0 } } }
    const fixture: Fixture = { ...input, expect: await screenAfter(draft) }
    writeFileSync(join(dir, `${input.name}.json`), JSON.stringify(fixture, null, 2) + '\n')
    console.log(`${input.name}: ${fixture.expect.lines.length} lines, cursor ${fixture.expect.cursor.row},${fixture.expect.cursor.col}`)
  }
})
