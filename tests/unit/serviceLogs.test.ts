import { expect, it } from 'vitest'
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
