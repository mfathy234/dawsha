import { describe, expect, it } from 'vitest'
import { requestBearer, responseToken, variableName } from '../../src/shared/http/jwtSources'

const TOKEN = 'eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJhIn0.sig'
const request = (auth: object, headers: Array<[string, string]> = []) => ({ auth: auth as never, headers: headers.map(([key, value]) => ({ key, value, enabled: true })) })

describe('requestBearer', () => {
  it('prefers the request auth, then an Authorization header, then the inherited auth', () => {
    expect(requestBearer(request({ type: 'bearer', token: TOKEN }))).toBe(TOKEN)
    expect(requestBearer(request({ type: 'none' }, [['authorization', `Bearer ${TOKEN}`]]))).toBe(TOKEN)
    expect(requestBearer(request({ type: 'inherit' }), { type: 'bearer', token: '{{token}}' })).toBe('{{token}}')
    expect(requestBearer(request({ type: 'inherit' }))).toBeNull()
    expect(requestBearer(request({ type: 'basic', username: 'a', password: 'b' }, [['Authorization', 'Basic abc']]))).toBeNull()
  })

  it('ignores a disabled header', () => {
    expect(requestBearer({ auth: { type: 'none' }, headers: [{ key: 'Authorization', value: `Bearer ${TOKEN}`, enabled: false }] })).toBeNull()
  })

  it('recognises a lone variable', () => {
    expect(variableName('{{ token }}')).toBe('token')
    expect(variableName(TOKEN)).toBeNull()
  })
})

describe('responseToken', () => {
  it('finds a token in a header or the body', () => {
    expect(responseToken({ headers: [{ key: 'Authorization', value: `Bearer ${TOKEN}`, enabled: true }], bodyText: null })).toBe(TOKEN)
    expect(responseToken({ headers: [], bodyText: `{"access_token":"${TOKEN}"}` })).toBe(TOKEN)
    expect(responseToken({ headers: [], bodyText: '{"ok":true}' })).toBeNull()
  })
})
