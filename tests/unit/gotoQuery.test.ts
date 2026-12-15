import { describe, expect, it } from 'vitest'
import { kindsFor, parseQuery } from '../../src/shared/goto/query'

describe('Go to Everything query', () => {
  it('searches everything with no prefix', () => {
    expect(parseQuery('OC', 'all')).toEqual({ prefix: '', tab: 'all', text: 'OC', inFile: false, line: null })
  })

  it('uses the chosen tab when there is no prefix', () => {
    expect(parseQuery('x', 'types').tab).toBe('types')
  })

  it('maps each prefix to its filter and drops it from the text', () => {
    expect(parseQuery('/store', 'all')).toMatchObject({ prefix: '/', tab: 'files', text: 'store' })
    expect(parseQuery('#Get', 'all')).toMatchObject({ prefix: '#', tab: 'symbols', text: 'Get' })
    expect(parseQuery('>build', 'all')).toMatchObject({ prefix: '>', tab: 'commands', text: 'build' })
  })

  it('reads a line and a column after a colon', () => {
    expect(parseQuery(':26', 'all')).toMatchObject({ prefix: ':', line: { line: 26, column: null } })
    expect(parseQuery(':26:12', 'all')).toMatchObject({ line: { line: 26, column: 12 } })
    expect(parseQuery(':', 'all')).toMatchObject({ prefix: ':', line: null, inFile: false, text: '' })
  })

  it('searches the open file after a colon and a name', () => {
    expect(parseQuery(':Get', 'all')).toMatchObject({ prefix: ':', inFile: true, tab: 'symbols', text: 'Get', line: null })
  })

  it('ignores leading spaces', () => {
    expect(parseQuery('  /a', 'all').prefix).toBe('/')
  })

  it('lists the kinds a tab shows', () => {
    expect(kindsFor('all')).toEqual(['type', 'file', 'symbol', 'command'])
    expect(kindsFor('files')).toEqual(['file'])
    expect(kindsFor('symbols')).toEqual(['symbol', 'type'])
    expect(kindsFor('types')).toEqual(['type'])
    expect(kindsFor('commands')).toEqual(['command'])
  })
})
