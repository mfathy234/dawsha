import { describe, expect, it } from 'vitest'
import { buildEnvMatrix, filterMatrix, SECRET_PREVIEW } from '../../src/shared/http/diff'
import type { EnvVariable, Environment } from '../../src/shared/http/types'

const v = (key: string, value: string, over: Partial<EnvVariable> = {}): EnvVariable => ({ key, type: 'default', sharedValue: value, currentValue: value, enabled: true, ...over })
const env = (id: string, variables: EnvVariable[]): Environment => ({ id, name: id, variables })

describe('buildEnvMatrix', () => {
  const matrix = buildEnvMatrix([v('base', 'g')], [
    env('dev', [v('url', 'http://dev'), v('token', '', { type: 'secret', currentValue: 'real-secret' }), v('flag', ''), v('base', 'x', { enabled: false })]),
    env('prod', [v('url', 'http://prod'), v('token', '', { type: 'secret', currentValue: '' }), v('only', 'p')])
  ])
  const row = (key: string) => matrix.rows.find((r) => r.key === key)!

  it('lists sorted unique keys and a globals column first', () => {
    expect(matrix.columns.map((c) => c.id)).toEqual(['globals', 'dev', 'prod'])
    expect(matrix.rows.map((r) => r.key)).toEqual(['base', 'flag', 'only', 'token', 'url'])
  })
  it('reports statuses', () => {
    expect(row('url').cells.map((c) => c.status)).toEqual(['missing', 'present', 'present'])
    expect(row('flag').cells[1].status).toBe('empty')
    expect(row('only').cells[1].status).toBe('missing')
    expect(row('base').cells[1].status).toBe('disabled')
  })
  it('never exposes secret plaintext', () => {
    expect(JSON.stringify(matrix)).not.toContain('real-secret')
    expect(row('token').cells[1]).toMatchObject({ status: 'secret', preview: SECRET_PREVIEW })
  })
  it('flags differing and incomplete keys', () => {
    expect(row('url').differs).toBe(true)
    expect(row('url').incomplete).toBe(false)
    expect(row('only').incomplete).toBe(true)
    expect(row('base').incomplete).toBe(false)
    expect(row('flag').incomplete).toBe(true)
  })
  it('filters by text and issues', () => {
    expect(filterMatrix(matrix, 'UR', false).map((r) => r.key)).toEqual(['url'])
    expect(filterMatrix(matrix, '', true).map((r) => r.key)).toEqual(['flag', 'only', 'url'])
  })
})
