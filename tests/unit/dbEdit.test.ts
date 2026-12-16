import { describe, expect, it } from 'vitest'
import { checkValue, kindOf, parseCell, parseType, sanitizeChanges, type EditColumn } from '../../src/shared/dbEdit'

const col = (type: string, patch: Partial<EditColumn> = {}, engine: Parameters<typeof kindOf>[0] = 'sqlserver'): EditColumn => ({
  name: 'Col', type, kind: kindOf(engine, type), nullable: true, readOnly: false, auto: false, hasDefault: false, ...patch
})
const ok = (value: unknown) => ({ ok: true, value })

describe('parseType and kindOf', () => {
  it('reads length, precision, scale and unsigned', () => {
    expect(parseType('nvarchar(120)')).toMatchObject({ name: 'nvarchar', length: 120 })
    expect(parseType('decimal(10,2)')).toMatchObject({ name: 'decimal', precision: 10, scale: 2 })
    expect(parseType('int(11) unsigned')).toMatchObject({ name: 'int', unsigned: true })
    expect(parseType('timestamp(6) without time zone').name).toBe('timestamp_without_tz')
    expect(parseType('varchar(max)').length).toBeUndefined()
  })

  it('classifies the types of every engine', () => {
    expect(kindOf('sqlserver', 'bit')).toBe('bool')
    expect(kindOf('mysql', 'tinyint(1)')).toBe('bool')
    expect(kindOf('mysql', 'tinyint(4)')).toBe('int')
    expect(kindOf('postgres', 'character varying(50)')).toBe('text')
    expect(kindOf('postgres', 'timestamp with time zone')).toBe('datetime')
    expect(kindOf('postgres', 'jsonb')).toBe('json')
    expect(kindOf('sqlserver', 'uniqueidentifier')).toBe('uuid')
    expect(kindOf('sqlserver', 'timestamp')).toBe('other')
    expect(kindOf('sqlserver', 'varbinary(20)')).toBe('other')
    expect(kindOf('postgres', 'bytea')).toBe('other')
    expect(kindOf('mysql', 'bit(1)')).toBe('other')
    expect(kindOf('sqlite', 'VARCHAR(50)')).toBe('text')
    expect(kindOf('sqlite', 'BIGINT')).toBe('int')
    expect(kindOf('sqlite', '')).toBe('text')
    expect(kindOf('mysql', "enum('a','b')")).toBe('text')
  })
})

describe('parseCell', () => {
  it('reads whole numbers within the type range', () => {
    expect(parseCell('sqlserver', col('int'), ' 42 ')).toEqual(ok(42))
    expect(parseCell('sqlserver', col('int'), '2147483648')).toMatchObject({ ok: false })
    expect(parseCell('sqlserver', col('tinyint'), '256')).toMatchObject({ ok: false })
    expect(parseCell('mysql', col('int unsigned', {}, 'mysql'), '4294967295')).toEqual(ok(4294967295))
    expect(parseCell('postgres', col('bigint', {}, 'postgres'), '9223372036854775807')).toEqual(ok('9223372036854775807'))
    expect(parseCell('sqlserver', col('int'), '12.5')).toMatchObject({ ok: false, error: expect.stringContaining('whole number') })
  })

  it('checks decimals against precision and scale and keeps them exact', () => {
    const c = col('decimal(10,2)')
    expect(parseCell('sqlserver', c, '12500.50')).toEqual(ok('12500.50'))
    expect(parseCell('sqlserver', c, '12500.505')).toMatchObject({ ok: false, error: expect.stringContaining('2 decimals') })
    expect(parseCell('sqlserver', c, '123456789.5')).toMatchObject({ ok: false, error: expect.stringContaining('8 digits') })
    expect(parseCell('sqlserver', c, '12,5k')).toMatchObject({ ok: false })
  })

  it('reads bit, dates and times', () => {
    expect(parseCell('sqlserver', col('bit'), 'yes')).toEqual(ok(true))
    expect(parseCell('sqlserver', col('bit'), '0')).toEqual(ok(false))
    expect(parseCell('sqlserver', col('bit'), 'maybe')).toMatchObject({ ok: false, error: expect.stringContaining('Use 1 or 0') })
    expect(parseCell('sqlserver', col('datetime2'), '2026-12-16T09:30:00.000Z')).toEqual(ok('2026-12-16 09:30:00.000'))
    expect(parseCell('sqlserver', col('datetime2'), '2026-12-16')).toEqual(ok('2026-12-16 00:00:00'))
    expect(parseCell('sqlserver', col('datetime2'), '2026-02-30 10:00')).toMatchObject({ ok: false })
    expect(parseCell('sqlserver', col('date'), '2026-12-16')).toEqual(ok('2026-12-16'))
    expect(parseCell('sqlserver', col('date'), '16/12/2026')).toMatchObject({ ok: false })
    expect(parseCell('sqlserver', col('time'), '09:30')).toEqual(ok('09:30:00'))
    expect(parseCell('sqlserver', col('time'), '25:00')).toMatchObject({ ok: false })
    expect(parseCell('postgres', col('timestamp with time zone', {}, 'postgres'), '2026-12-16 09:30:00+02:00')).toEqual(ok('2026-12-16 09:30:00+02:00'))
    expect(parseCell('postgres', col('timestamp without time zone', {}, 'postgres'), '2026-12-16 09:30:00+02:00')).toMatchObject({ ok: false })
  })

  it('limits text to the column length except in SQLite, which does not enforce it', () => {
    expect(parseCell('sqlserver', col('nvarchar(5)'), 'abcdef')).toMatchObject({ ok: false, error: expect.stringContaining('at most 5') })
    expect(parseCell('sqlserver', col('nvarchar(5)'), 'abcde')).toEqual(ok('abcde'))
    expect(parseCell('sqlite', col('VARCHAR(5)', {}, 'sqlite'), 'abcdef')).toEqual(ok('abcdef'))
  })

  it('treats empty as NULL except for text, and refuses it when the column is required', () => {
    expect(parseCell('sqlserver', col('int'), '')).toEqual(ok(null))
    expect(parseCell('sqlserver', col('int', { nullable: false }), '')).toMatchObject({ ok: false, error: expect.stringContaining('NOT NULL') })
    expect(parseCell('sqlserver', col('nvarchar(20)'), '')).toEqual(ok(''))
  })

  it('validates json, uuid and floats, and refuses binary and generated columns', () => {
    expect(parseCell('postgres', col('jsonb', {}, 'postgres'), '{"a":1}')).toEqual(ok('{"a":1}'))
    expect(parseCell('postgres', col('jsonb', {}, 'postgres'), '{a:1}')).toMatchObject({ ok: false })
    expect(parseCell('postgres', col('uuid', {}, 'postgres'), '123e4567-e89b-12d3-a456-426614174000')).toMatchObject({ ok: true })
    expect(parseCell('postgres', col('uuid', {}, 'postgres'), 'nope')).toMatchObject({ ok: false })
    expect(parseCell('sqlserver', col('float'), '1e3')).toEqual(ok(1000))
    expect(parseCell('sqlserver', col('float'), 'abc')).toMatchObject({ ok: false })
    expect(parseCell('sqlserver', col('varbinary(20)'), 'ab')).toMatchObject({ ok: false })
    expect(parseCell('sqlserver', col('int', { readOnly: true }), '1')).toMatchObject({ ok: false })
  })
})

describe('checkValue (what main does with typed values)', () => {
  it('accepts a typed value and returns it normalised', () => {
    expect(checkValue('sqlserver', col('int'), 5)).toEqual(ok(5))
    expect(checkValue('sqlserver', col('bit'), true)).toEqual(ok(true))
    expect(checkValue('sqlserver', col('decimal(10,2)'), '12.50')).toEqual(ok('12.50'))
  })

  it('refuses NULL for a required column, booleans for non-bit columns and wrong kinds', () => {
    expect(checkValue('sqlserver', col('int', { nullable: false }), null)).toMatchObject({ ok: false })
    expect(checkValue('sqlserver', col('int'), true)).toMatchObject({ ok: false })
    expect(checkValue('sqlserver', col('int'), 'DROP TABLE x')).toMatchObject({ ok: false })
    expect(checkValue('sqlserver', col('int'), { a: 1 })).toMatchObject({ ok: false })
  })
})

describe('sanitizeChanges', () => {
  it('accepts the three change shapes', () => {
    expect(sanitizeChanges([
      { kind: 'update', key: { id: 1 }, set: { name: 'x' } }, { kind: 'insert', values: { name: 'y' } }, { kind: 'delete', key: { id: 2 } }
    ])).toHaveLength(3)
  })

  it('refuses anything that is not that shape', () => {
    expect(sanitizeChanges([])).toBeNull()
    expect(sanitizeChanges('x')).toBeNull()
    expect(sanitizeChanges([{ kind: 'drop' }])).toBeNull()
    expect(sanitizeChanges([{ kind: 'update', key: { id: 1 }, set: {} }])).toBeNull()
    expect(sanitizeChanges([{ kind: 'update', key: { id: {} }, set: { a: 1 } }])).toBeNull()
    expect(sanitizeChanges([{ kind: 'delete', key: { '': 1 } }])).toBeNull()
    expect(sanitizeChanges(Array.from({ length: 501 }, () => ({ kind: 'delete', key: { id: 1 } })))).toBeNull()
  })
})
