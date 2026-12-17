import { describe, expect, it } from 'vitest'
import { diffHeaders, diffHttpResponses, MAX_DIFF_BODY_LINES, responseDiffers } from '../../src/shared/http/diff'
import type { HttpResponse } from '../../src/shared/http/types'

const base = (over: Partial<HttpResponse> = {}): HttpResponse => ({
  status: 200, statusText: 'OK', httpVersion: 'HTTP/1.1', headers: [{ key: 'Content-Type', value: 'application/json', enabled: true }],
  bodyText: '{"a":1,"b":2}', bodyFile: null, bodyBytes: 13, contentType: 'application/json',
  timing: { socketMs: 0, dnsMs: 0, tcpMs: 0, tlsMs: 0, ttfbMs: 0, downloadMs: 0, totalMs: 100 },
  cookies: [], tests: [], logs: [], sent: { method: 'GET', url: 'http://x', headers: [], bodyPreview: '' }, ...over
})

describe('diffHttpResponses', () => {
  it('reports no change for equal responses', () => {
    const r = diffHttpResponses(base(), base())
    expect(r.changed).toBe(false)
    expect(r.status.label).toBe('200')
    expect(r.timing.label).toBe('±0 ms')
  })
  it('reports status, timing, size, header and body changes', () => {
    const current = base({ status: 500, bodyText: '{"a":1,"b":3}', bodyBytes: 20, headers: [{ key: 'content-type', value: 'text/plain', enabled: true }, { key: 'X-Id', value: '1', enabled: true }], timing: { socketMs: 0, dnsMs: 0, tcpMs: 0, tlsMs: 0, ttfbMs: 0, downloadMs: 0, totalMs: 142 } })
    const r = diffHttpResponses(base(), current)
    expect(r.status.label).toBe('200 → 500')
    expect(r.timing.label).toBe('+42 ms')
    expect(r.size.label).toBe('+7 B')
    expect(r.headers.map((h) => `${h.kind}:${h.name}`)).toEqual(['changed:content-type', 'added:x-id'])
    expect(r.body.added).toBe(1)
    expect(r.body.removed).toBe(1)
    expect(r.changed).toBe(true)
  })
  it('pretty-prints JSON before diffing so key order whitespace does not matter', () => {
    const r = diffHttpResponses(base({ bodyText: '{"a":1,\n"b":2}' }), base())
    expect(r.body.added + r.body.removed).toBe(0)
  })
  it('does not compare file-backed bodies', () => {
    const r = diffHttpResponses(base({ bodyText: null, bodyFile: 'f' }), base())
    expect(r.body.available).toBe(false)
  })
  it('truncates huge bodies', () => {
    const big = Array.from({ length: MAX_DIFF_BODY_LINES + 10 }, (_, i) => `l${i}`).join('\n')
    const r = diffHttpResponses(base({ bodyText: big, contentType: 'text/plain' }), base({ bodyText: big + '\nx', contentType: 'text/plain' }))
    expect(r.body.truncated).toBe(true)
  })
})

describe('responseDiffers', () => {
  it('flags a status or body change only', () => {
    expect(responseDiffers(base(), base({ timing: { ...base().timing, totalMs: 900 } }))).toBe(false)
    expect(responseDiffers(base(), base({ status: 404 }))).toBe(true)
    expect(responseDiffers(base(), base({ bodyText: '{}' }))).toBe(true)
  })
})

describe('diffHeaders', () => {
  it('detects removed headers', () => {
    expect(diffHeaders([{ key: 'A', value: '1', enabled: true }], [])).toEqual([{ name: 'a', kind: 'removed', before: '1', after: null }])
  })
})
