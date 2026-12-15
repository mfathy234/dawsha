import { describe, expect, it } from 'vitest'
import { friendlyDbError, isConnectionLoss } from '../../src/main/db/errors'

const target = { host: 'db.local', port: 5432, file: '/tmp/x.db' }

describe('friendlyDbError', () => {
  it.each([
    [{ code: 'ECONNREFUSED' }, /Nothing is listening at db\.local:5432/],
    [Object.assign(new AggregateError([Object.assign(new Error('x'), { code: 'ECONNREFUSED' })]), {}), /Nothing is listening/],
    [{ code: 'ENOTFOUND' }, /could not be found/],
    [{ code: 'ETIMEDOUT' }, /did not answer in time/],
    [{ code: '28P01', message: 'password authentication failed for user "dev"' }, /user name or password/],
    [{ code: 'ER_ACCESS_DENIED_ERROR' }, /user name or password/],
    [{ originalError: { code: 'ELOGIN' }, message: 'Login failed for user' }, /user name or password/],
    [{ code: '3D000' }, /database does not exist/],
    [{ message: 'self-signed certificate in certificate chain' }, /secure connection failed/],
    [{ message: 'file is not a database' }, /not a SQLite database/]
  ])('explains %j', (error, pattern) => expect(friendlyDbError('postgres', error, target)).toMatch(pattern))

  it('uses the file name for SQLite and cuts an unknown long message', () => {
    expect(friendlyDbError('sqlite', { code: 'ECONNREFUSED' }, target)).toContain('/tmp/x.db')
    expect(friendlyDbError('postgres', new Error('x'.repeat(500)), target).length).toBeLessThan(310)
    expect(friendlyDbError('postgres', new Error('syntax error at or near "FORM"\nposition 8'), target)).toBe('syntax error at or near "FORM"')
  })
})

describe('isConnectionLoss', () => {
  it('replaces the client for a dropped link, not for a bad statement', () => {
    expect(isConnectionLoss({ code: 'ECONNRESET' })).toBe(true)
    expect(isConnectionLoss({ fatal: true })).toBe(true)
    expect(isConnectionLoss({ code: '42P01' })).toBe(false)
  })
})
