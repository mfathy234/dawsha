import { describe, expect, it } from 'vitest'
import { FixtureError, parseFixture, stepBytes } from '../perf/replay/fixture'

const valid = {
  name: 'arabic-split-utf8',
  cols: 80,
  rows: 24,
  steps: [{ write: 'hi ' }, { writeBase64: Buffer.from('مر').toString('base64') }, { resize: { cols: 40, rows: 10 } }],
  expect: { lines: ['hi مر'], cursor: { row: 0, col: 5 } }
}

describe('parseFixture', () => {
  it('accepts a valid fixture and returns a copy', () => {
    const fixture = parseFixture(valid)
    expect(fixture).toEqual(valid)
    expect(fixture).not.toBe(valid)
  })
  it.each([
    [{ ...valid, name: '' }, 'name'],
    [{ ...valid, cols: 0 }, 'cols'],
    [{ ...valid, rows: 2.5 }, 'rows'],
    [{ ...valid, steps: 'x' }, 'steps'],
    [{ ...valid, steps: [{ write: 'a' }, { jump: 1 }] }, 'steps[1]'],
    [{ ...valid, steps: [{ resize: { cols: 0, rows: 1 } }] }, 'steps[0]'],
    [{ ...valid, expect: { lines: [1], cursor: { row: 0, col: 0 } } }, 'expect.lines'],
    [{ ...valid, expect: { lines: [], cursor: { row: -1, col: 0 } } }, 'expect.cursor'],
    [null, 'fixture']
  ])('rejects bad input with the field path (%#)', (input, path) => {
    expect(() => parseFixture(input)).toThrow(FixtureError)
    expect(() => parseFixture(input)).toThrow(new RegExp(`^${path.replace(/[[\]]/g, '\\$&')}:`))
  })
})

describe('stepBytes', () => {
  it('encodes text as UTF-8, decodes base64, and returns null for resize', () => {
    expect(Array.from(stepBytes({ write: 'é' }) ?? [])).toEqual([0xc3, 0xa9])
    expect(Array.from(stepBytes({ writeBase64: 'AQI=' }) ?? [])).toEqual([1, 2])
    expect(stepBytes({ resize: { cols: 1, rows: 1 } })).toBeNull()
  })
})
