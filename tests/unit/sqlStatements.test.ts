import { describe, expect, it } from 'vitest'
import { splitStatements, statementAt } from '../../src/renderer/services/sqlStatements'

describe('sql statements', () => {
  it('splits at semicolons outside quotes and comments', () => {
    const sql = "SELECT 'a;b' AS x; -- c;d\nSELECT \"e;f\" FROM t /* g;h */;\nSELECT 3"
    expect(splitStatements(sql).map((s) => s.text)).toEqual(["SELECT 'a;b' AS x", '-- c;d\nSELECT "e;f" FROM t /* g;h */', 'SELECT 3'])
  })

  it('handles doubled quotes and brackets', () => {
    expect(splitStatements("SELECT 'it''s;' ; SELECT [a;b]").map((s) => s.text)).toEqual(["SELECT 'it''s;'", 'SELECT [a;b]'])
  })

  it('picks the statement under the cursor', () => {
    const sql = 'SELECT 1;\n\nSELECT 2;\nSELECT 3'
    expect(statementAt(sql, 3)).toBe('SELECT 1')
    expect(statementAt(sql, sql.indexOf('2'))).toBe('SELECT 2')
    expect(statementAt(sql, sql.indexOf('2') + 2)).toBe('SELECT 2')
    expect(statementAt(sql, sql.length)).toBe('SELECT 3')
    expect(statementAt(sql, 10)).toBe('SELECT 1')
    expect(statementAt('', 0)).toBe('')
  })
})
