import { describe, expect, it } from 'vitest'
import { serviceLines } from '../../src/shared/serviceLogs'

it('filters commands by severity and literal text without interpreting markup', () => {
  const runs = [{ name: 'Web', output: 'ready\r\n\x1b[31mERROR\x1b[0m <script>\nwarn: slow' }]
  expect(serviceLines(runs, 'WEB', 'error')).toEqual([{ name: 'Web', message: 'ERROR <script>', level: 'error' }])
  expect(serviceLines(runs, 'SLOW', 'warn')).toHaveLength(1)
  expect(serviceLines(runs, '[', '')).toEqual([])
})

it('limits rendering to the last matching lines, with no empty rows', () => {
  expect(serviceLines([{ name: 'api', output: 'one\ntwo\nthree\n' }], '', '', 2).map(x => x.message)).toEqual(['two', 'three'])
})

import { planRowUpdate } from '../../src/shared/serviceLogs'

describe('planRowUpdate', () => {
  const row = (n: number) => ({ name: 'api', level: 'info', message: 'line ' + n })
  const rows = (from: number, to: number) => Array.from({ length: to - from }, (_, i) => row(from + i))

  it('leaves the pane alone when nothing changed', () => {
    expect(planRowUpdate(rows(0, 5), rows(0, 5))).toEqual({ mode: 'same' })
    expect(planRowUpdate([], [])).toEqual({ mode: 'same' })
  })

  it('appends only the new rows', () => {
    expect(planRowUpdate(rows(0, 5), rows(0, 8))).toEqual({ mode: 'append', from: 5, drop: 0 })
    expect(planRowUpdate([], rows(0, 3))).toEqual({ mode: 'append', from: 0, drop: 0 })
  })

  it('drops old rows from the front when the window slides', () => {
    expect(planRowUpdate(rows(0, 400), rows(3, 403))).toEqual({ mode: 'append', from: 397, drop: 3 })
  })

  it('rebuilds when the rows are different, such as after a filter change', () => {
    expect(planRowUpdate(rows(0, 5), rows(100, 105))).toEqual({ mode: 'rebuild' })
    expect(planRowUpdate(rows(0, 5), [])).toEqual({ mode: 'rebuild' })
  })
})
