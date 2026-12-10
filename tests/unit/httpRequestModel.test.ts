import { describe, expect, it } from 'vitest'
import { classifyQuickInput, looksLikeCurl, suggestSaved } from '../../src/renderer/http/curlDetect'
import { asKind, fromBulk, pathVariableNames, splitQuery, syncPathVariables, toBulk, withBodyType, blankRequest } from '../../src/renderer/http/requestModel'
import { clockTime, formatBytes, formatMs, pathOf, statusTone } from '../../src/renderer/http/format'

const saved = [{ id: 'r1', collectionId: 'c1', name: 'List stock' }, { id: 'r2', collectionId: 'c1', name: 'Purchase SMS' }]

describe('curl detection on paste', () => {
  it('recognises curl, curl.exe and multi-line commands', () => {
    expect(looksLikeCurl("curl 'https://x.test'")).toBe(true)
    expect(looksLikeCurl('  CURL.exe -X POST https://x.test')).toBe(true)
    expect(looksLikeCurl('curl\n  -H a')).toBe(true)
    expect(looksLikeCurl('https://x.test/curl ')).toBe(false)
    expect(looksLikeCurl('curling is fun')).toBe(false)
  })

  it('classifies what the quick bar receives', () => {
    expect(classifyQuickInput('curl https://x.test', saved).kind).toBe('curl')
    expect(classifyQuickInput('purchase', saved)).toEqual({ kind: 'saved', saved: saved[1] })
    expect(classifyQuickInput('List stock', saved)).toEqual({ kind: 'saved', saved: saved[0] })
    expect(classifyQuickInput('post {{baseUrl}}/x', saved)).toEqual({ kind: 'url', method: 'POST', url: '{{baseUrl}}/x' })
    expect(classifyQuickInput('{{baseUrl}}/health', saved)).toEqual({ kind: 'url', method: 'GET', url: '{{baseUrl}}/health' })
    expect(classifyQuickInput('api.example.com', saved).kind).toBe('url')
    expect(classifyQuickInput('   ', saved).kind).toBe('empty')
  })

  it('suggests saved requests by name only', () => {
    expect(suggestSaved('sms', saved)).toEqual([saved[1]])
    expect(suggestSaved('https://sms', saved)).toEqual([])
    expect(suggestSaved('', saved)).toEqual([])
  })
})

describe('request helpers', () => {
  it('splits a typed query string into params', () => {
    expect(splitQuery('https://x.test/a?page=1&q=a%20b&flag')).toEqual({
      url: 'https://x.test/a',
      params: [{ key: 'page', value: '1', enabled: true }, { key: 'q', value: 'a b', enabled: true }, { key: 'flag', value: '', enabled: true }]
    })
    expect(splitQuery('https://x.test/a')).toEqual({ url: 'https://x.test/a', params: [] })
  })

  it('finds :path variables, ignoring the port and the host', () => {
    expect(pathVariableNames('https://localhost:2007/api/:serviceType/items/:id')).toEqual(['serviceType', 'id'])
    expect(pathVariableNames('{{baseUrl}}/a/:x?y=:z')).toEqual(['x'])
    expect(syncPathVariables('{{baseUrl}}/a/:x', [{ key: 'x', value: '5', enabled: true }, { key: 'gone', value: '', enabled: true }])).toEqual([{ key: 'x', value: '5', enabled: true }])
  })

  it('round trips bulk edit text, keeping disabled rows', () => {
    const rows = fromBulk('page:1\n//debug:true\n\nname: Ada Lovelace')
    expect(rows).toEqual([
      { key: 'page', value: '1', enabled: true },
      { key: 'debug', value: 'true', enabled: false },
      { key: 'name', value: 'Ada Lovelace', enabled: true }
    ])
    expect(fromBulk(toBulk(rows))).toEqual(rows)
  })

  it('switches kinds and body types without losing a matching body', () => {
    const request = blankRequest()
    expect(asKind(request, 'graphql')).toMatchObject({ kind: 'graphql', method: 'POST', body: { type: 'graphql' } })
    expect(withBodyType({ type: 'none' }, 'raw')).toEqual({ type: 'raw', language: 'json', text: '' })
    const raw = { type: 'raw' as const, language: 'xml' as const, text: '<a/>' }
    expect(withBodyType(raw, 'raw')).toBe(raw)
  })

  it('formats sizes, times, paths and status tones', () => {
    expect(formatBytes(612)).toBe('612 B')
    expect(formatBytes(2048)).toBe('2.0 KB')
    expect(formatMs(148)).toBe('148 ms')
    expect(formatMs(1234)).toBe('1.23 s')
    expect(pathOf('https://localhost:2007/api/x?y=1')).toBe('/api/x?y=1')
    expect(pathOf('{{baseUrl}}/health')).toBe('/health')
    expect(statusTone(200)).toBe('ok')
    expect(statusTone(404)).toBe('bad')
    expect(statusTone(null)).toBe('none')
    expect(clockTime(new Date(2026, 11, 10, 9, 5).getTime())).toBe('09:05')
  })
})
