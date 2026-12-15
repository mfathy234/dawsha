import { describe, expect, it } from 'vitest'
import { filterByStatus, isDotNet, parseRequestRows, serviceKind } from '../../src/shared/requestRows'

const output = [
  '10:42:28.100 WARN GET /AdminAuth/MyPolicies  401',
  '10:42:29.200 INFO GET /api/orders  200',
  '10:42:30.300 ERROR POST /api/reports  500',
  'not a row'
].join('\n')

describe('request rows', () => {
  it('parses the live feed newest first and ignores other lines', () => {
    const rows = parseRequestRows(output)
    expect(rows.map((r) => r.path)).toEqual(['/api/reports', '/api/orders', '/AdminAuth/MyPolicies'])
    expect(rows[0]).toEqual({ time: '10:42:30', method: 'POST', path: '/api/reports', status: 500 })
  })

  it('caps the rows', () => { expect(parseRequestRows(output, 2)).toHaveLength(2) })

  it('filters by status family', () => {
    const rows = parseRequestRows(output)
    expect(filterByStatus(rows, 0)).toHaveLength(3)
    expect(filterByStatus(rows, 1).map((r) => r.status)).toEqual([200])
    expect(filterByStatus(rows, 2).map((r) => r.status)).toEqual([401])
    expect(filterByStatus(rows, 3).map((r) => r.status)).toEqual([500])
  })

  it('names a service from its command and port', () => {
    expect(serviceKind('dotnet C:\\app\\Admin.dll', 2007, 'External')).toBe('ASP.NET Core')
    expect(serviceKind('postgres.exe', 5432, 'External')).toBe('PostgreSQL')
    expect(serviceKind('node server.js', 4200, 'External')).toBe('Node.js')
    expect(serviceKind('thing', 9000, 'Terminal')).toBe('Terminal')
    expect(isDotNet('C:\\x\\bin\\Debug\\net8.0\\App.exe')).toBe(true)
  })
})
