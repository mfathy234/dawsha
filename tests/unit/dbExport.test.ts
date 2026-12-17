import { describe, expect, it } from 'vitest'
import { EXPORT_FORMATS, exportFileName, formatCsv, formatJson, formatMarkdownTable, formatRows, formatSqlInserts, isExportFormat, planText } from '../../src/shared/dbExport'
import type { DbCell } from '../../src/shared/dbConnections'

const columns = ['id', 'name', 'active', 'note']
const rows: DbCell[][] = [[1, "O'Neil", true, null], [2, 'a,b "q"', false, 'line1\nline2'], [3, 'x|y', true, 1.5]]

describe('formatCsv', () => {
  it('follows RFC 4180 escaping with CRLF records', () => {
    expect(formatCsv(columns, rows)).toBe('id,name,active,note\r\n1,O\'Neil,true,\r\n2,"a,b ""q""",false,"line1\nline2"\r\n3,x|y,true,1.5')
  })
})

describe('formatJson', () => {
  it('keeps types, nulls and column order', () => {
    const parsed = JSON.parse(formatJson(columns, rows))
    expect(parsed[0]).toEqual({ id: 1, name: "O'Neil", active: true, note: null })
    expect(parsed[2].note).toBe(1.5)
    expect(formatJson(columns, rows)).toContain('\n  {')
    expect(formatJson(['a'], [])).toBe('[]')
  })
})

describe('formatMarkdownTable', () => {
  it('escapes pipes and newlines', () => {
    const table = formatMarkdownTable(columns, rows).split('\n')
    expect(table[0]).toBe('| id | name | active | note |')
    expect(table[1]).toBe('| --- | --- | --- | --- |')
    expect(table[2]).toBe("| 1 | O'Neil | true |  |")
    expect(table[3]).toBe('| 2 | a,b "q" | false | line1<br>line2 |')
    expect(table[4]).toBe('| 3 | x\\|y | true | 1.5 |')
    expect(formatMarkdownTable([], [])).toBe('')
  })
})

describe('formatSqlInserts', () => {
  it('quotes identifiers, strings, NULL and booleans for PostgreSQL', () => {
    const sql = formatSqlInserts('orders', columns, rows, 'postgres', 'public')
    expect(sql).toBe([
      'INSERT INTO "public"."orders" ("id", "name", "active", "note") VALUES',
      "  (1, 'O''Neil', TRUE, NULL),",
      "  (2, 'a,b \"q\"', FALSE, 'line1\nline2'),",
      "  (3, 'x|y', TRUE, 1.5);"
    ].join('\n'))
  })

  it('uses each engine\'s quoting', () => {
    expect(formatSqlInserts('t', ['a b'], [['x']], 'mysql')).toBe("INSERT INTO `t` (`a b`) VALUES\n  ('x');")
    expect(formatSqlInserts('t', ['a'], [[true], ['é']], 'sqlserver', 'dbo')).toBe("INSERT INTO [dbo].[t] ([a]) VALUES\n  (1),\n  (N'é');")
    expect(formatSqlInserts('t', ['a'], [['x']], 'sqlite', 'main')).toBe('INSERT INTO "t" ("a") VALUES\n  (\'x\');')
    expect(formatSqlInserts('we"ird', ['c]'], [['v']], 'sqlserver')).toBe("INSERT INTO [we\"ird] ([c]]]) VALUES\n  ('v');")
  })

  it('escapes backslashes for MySQL and drops NUL', () => {
    expect(formatSqlInserts('t', ['a'], [['a\\b\0c']], 'mysql')).toBe("INSERT INTO `t` (`a`) VALUES\n  ('a\\\\bc');")
  })

  it('batches rows and handles empty input', () => {
    const many = Array.from({ length: 5 }, (_, i): DbCell[] => [i])
    const sql = formatSqlInserts('t', ['n'], many, 'postgres', '', 2)
    expect(sql.match(/INSERT INTO/g)).toHaveLength(3)
    expect(sql.split('\n').filter((line) => line.endsWith(';'))).toHaveLength(3)
    expect(formatSqlInserts('t', ['n'], [], 'postgres')).toBe('')
    expect(formatSqlInserts('t', [], [], 'postgres')).toBe('')
  })

  it('writes non-finite numbers as NULL', () => {
    expect(formatSqlInserts('t', ['n'], [[Infinity]], 'postgres')).toContain('(NULL)')
  })
})

describe('formatRows and helpers', () => {
  it('dispatches every format', () => {
    for (const format of EXPORT_FORMATS) {
      expect(formatRows(format, { engine: 'postgres', columns, rows }).length).toBeGreaterThan(0)
    }
    expect(formatRows('sql', { engine: 'postgres', columns: ['a'], rows: [[1]] })).toContain('"table_name"')
    expect(isExportFormat('csv')).toBe(true)
    expect(isExportFormat('xls')).toBe(false)
  })

  it('makes safe file names', () => {
    expect(exportFileName('my table', 'csv')).toBe('my-table.csv')
    expect(exportFileName('a/b:c', 'markdown')).toBe('a_b_c.md')
    expect(exportFileName('', 'sql')).toBe('results.sql')
  })

  it('lays a plan out as text', () => {
    expect(planText(['QUERY PLAN'], [['Seq Scan on t'], ['  Filter: x']])).toBe('Seq Scan on t\n  Filter: x')
    const table = planText(['id', 'type'], [[1, 'SIMPLE']])
    expect(table.split('\n')).toEqual(['id  type', '--  ------', '1   SIMPLE'])
  })
})

describe('export clipping', () => {
  it('counts cut cells and says what was left out', async () => {
    const { clippingNote, exportClipping } = await import('../../src/shared/dbExport')
    const cut = 'x'.repeat(4096) + '…'
    expect(clippingNote(exportClipping([['a', 1]], false), 1)).toBe('')
    expect(clippingNote(exportClipping([[cut, 'b'], [cut, null]], false), 2)).toBe('2 long values are cut short')
    expect(clippingNote(exportClipping([[cut]], true), 1000)).toBe('only the first 1,000 rows of a larger result and 1 long value is cut short')
  })
})
