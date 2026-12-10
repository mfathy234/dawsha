import { describe, expect, it } from 'vitest'
import { contentLabel, formatBody, formatJson, formatMarkup, jsonProblem, kindOfContentType } from '../../src/renderer/http/bodyFormat'
import { scanVariables, variableAt } from '../../src/renderer/http/variableTokens'
import { compareInput, filterHistory, previousRun, whoLabel, whoOf, EMPTY_QUERY } from '../../src/renderer/http/historyModel'
import type { HistoryEntry, StoredResponse } from '../../src/shared/http/types'

describe('content type detection', () => {
  it('maps media types to a kind and sniffs untyped bodies', () => {
    expect(kindOfContentType('application/json; charset=utf-8')).toBe('json')
    expect(kindOfContentType('application/problem+json')).toBe('json')
    expect(kindOfContentType('text/html')).toBe('html')
    expect(kindOfContentType('application/soap+xml')).toBe('xml')
    expect(kindOfContentType('text/javascript')).toBe('javascript')
    expect(kindOfContentType('', '{"a":1}')).toBe('json')
    expect(kindOfContentType('text/plain', '{broken')).toBe('text')
    expect(kindOfContentType('text/plain', '<!DOCTYPE html><p>')).toBe('html')
    expect(kindOfContentType('image/png')).toBe('text')
  })
  it('labels the media type without parameters', () => {
    expect(contentLabel('Application/JSON; charset=utf-8')).toBe('application/json')
    expect(contentLabel('')).toBe('no content type')
  })
})

describe('format', () => {
  it('beautifies objects and bare JSON values', () => {
    expect(formatJson('{"a":[1,2],"b":{"c":null}}')).toBe('{\n  "a": [\n    1,\n    2\n  ],\n  "b": {\n    "c": null\n  }\n}')
    expect(formatJson('true')).toBe('true')
    expect(formatJson('42')).toBe('42')
    expect(formatJson('"hi"')).toBe('"hi"')
    expect(formatJson('{bad')).toBeNull()
    expect(formatJson('   ')).toBeNull()
  })
  it('pretty-prints xml and html', () => {
    expect(formatMarkup('<a><b>x</b><c/></a>', false)).toBe('<a>\n  <b>x</b>\n  <c/>\n</a>')
    expect(formatMarkup('<!DOCTYPE html><html><body><p>Hi</p><br><img src="a"></body></html>', true)).toBe('<!DOCTYPE html>\n<html>\n  <body>\n    <p>Hi</p>\n    <br>\n    <img src="a">\n  </body>\n</html>')
    expect(formatBody('<r><i>1</i></r>', 'xml')).toBe('<r>\n  <i>1</i>\n</r>')
    expect(formatBody('x = 1', 'javascript')).toBeNull()
  })
  it('locates a JSON error', () => {
    expect(jsonProblem('{"a":1}')).toBeNull()
    expect(jsonProblem('')).toBeNull()
    const problem = jsonProblem('{"a":1,}')
    expect(problem).not.toBeNull()
    expect(problem!.from).toBeGreaterThan(0)
  })
})

describe('variable tokens', () => {
  it('finds {{name}} tokens and the one under an offset', () => {
    const text = 'GET {{baseUrl}}/users/{{ id }}?x={{$guid}} {not} {{}}'
    expect(scanVariables(text).map((token) => token.name)).toEqual(['baseUrl', 'id', '$guid'])
    expect(variableAt(text, 8)?.name).toBe('baseUrl')
    expect(variableAt(text, 0)).toBeNull()
  })
})

const entry = (over: Partial<HistoryEntry>): HistoryEntry => ({ id: 'h', at: 100, method: 'GET', url: 'http://x/a', status: 200, totalMs: 5, caller: { kind: 'user' }, paneId: null, requestId: 'r1', collectionId: 'c', ...over })

describe('history filter', () => {
  const list = [
    entry({ id: '1', at: 5, status: 500 }),
    entry({ id: '2', at: 4, method: 'POST', url: 'http://x/b', status: 201, caller: { kind: 'agent', paneId: 'p', agent: 'claude', title: 'Pane 2' } }),
    entry({ id: '3', at: 3, status: null, runId: 'run' }),
    entry({ id: '4', at: 2, status: 404 })
  ]
  it('filters by text, status, method and who', () => {
    expect(filterHistory(list, EMPTY_QUERY)).toHaveLength(4)
    expect(filterHistory(list, { ...EMPTY_QUERY, text: '/b' }).map((e) => e.id)).toEqual(['2'])
    expect(filterHistory(list, { ...EMPTY_QUERY, text: 'claude' }).map((e) => e.id)).toEqual(['2'])
    expect(filterHistory(list, { ...EMPTY_QUERY, status: '2xx' }).map((e) => e.id)).toEqual(['2'])
    expect(filterHistory(list, { ...EMPTY_QUERY, status: '4xx' }).map((e) => e.id)).toEqual(['4'])
    expect(filterHistory(list, { ...EMPTY_QUERY, status: 'failed' }).map((e) => e.id)).toEqual(['1', '3', '4'])
    expect(filterHistory(list, { ...EMPTY_QUERY, method: 'POST' }).map((e) => e.id)).toEqual(['2'])
    expect(filterHistory(list, { ...EMPTY_QUERY, who: 'runner' }).map((e) => e.id)).toEqual(['3'])
    expect(filterHistory(list, { ...EMPTY_QUERY, who: 'agent' }).map((e) => e.id)).toEqual(['2'])
    expect(filterHistory(list, { ...EMPTY_QUERY, who: 'you' }).map((e) => e.id)).toEqual(['1', '4'])
  })
  it('names who ran a call', () => {
    expect(whoLabel(list[0])).toBe('You')
    expect(whoLabel(list[1])).toBe('Claude in Pane 2')
    expect(whoLabel(list[2])).toBe('Runner')
    expect(whoOf(list[2])).toBe('runner')
  })
  it('finds the previous run of the same request', () => {
    expect(previousRun(list, list[0])?.id).toBe('2')
    expect(previousRun(list, list[3])).toBeNull()
    const loose = [entry({ id: 'a', at: 9, requestId: null, collectionId: null }), entry({ id: 'b', at: 8, requestId: null, collectionId: null }), entry({ id: 'c', at: 7, requestId: null, collectionId: null, url: 'http://other' })]
    expect(previousRun(loose, loose[0])?.id).toBe('b')
  })
})

describe('compare input', () => {
  const stored = (bodyText: string | null, contentType = 'application/json'): StoredResponse => ({ status: 200, statusText: 'OK', contentType, headers: [], bodyText, bodyBytes: 1, truncated: false })
  it('formats both sides the same way and names a path for the language', () => {
    expect(compareInput(stored('{"a":1}'), stored('{"a":2}'))).toEqual({ base: '{\n  "a": 1\n}', text: '{\n  "a": 2\n}', path: 'response.json' })
    expect(compareInput(stored('<a><b>1</b></a>', 'text/xml'), stored('<a><b>2</b></a>', 'text/xml'))?.path).toBe('response.xml')
  })
  it('gives nothing when a body was not kept', () => {
    expect(compareInput(stored(null), stored('{}'))).toBeNull()
  })
})
