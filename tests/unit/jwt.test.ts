import { webcrypto } from 'node:crypto'
import { describe, expect, it } from 'vitest'
import { claimTimes, cleanToken, decodeJwt, findJwtInText, jwtState, relativeTime, verifyJwt, type DecodedJwt } from '../../src/shared/jwt'

const subtle = webcrypto.subtle as SubtleCrypto
const enc = (value: unknown): string => Buffer.from(typeof value === 'string' ? value : JSON.stringify(value)).toString('base64url')
const NOW = Date.UTC(2026, 11, 15, 12, 0, 0)
const unsigned = (payload: object, header: object = { alg: 'HS256', typ: 'JWT' }): string => `${enc(header)}.${enc(payload)}.sig`

async function sign(alg: string, payload: object, key: CryptoKey, params: object): Promise<string> {
  const input = `${enc({ alg, typ: 'JWT' })}.${enc(payload)}`
  const signature = await subtle.sign(params as never, key, new TextEncoder().encode(input))
  return `${input}.${Buffer.from(signature).toString('base64url')}`
}

const pem = async (key: CryptoKey): Promise<string> => `-----BEGIN PUBLIC KEY-----\n${Buffer.from(await subtle.exportKey('spki', key)).toString('base64')}\n-----END PUBLIC KEY-----`

describe('decodeJwt', () => {
  it('decodes header and payload, ignoring a Bearer prefix and surrounding quotes', () => {
    const token = unsigned({ sub: 'u1', exp: NOW / 1000 + 3600 })
    for (const text of [token, `Bearer ${token}`, `  "${token}"\n`]) {
      const decoded = decodeJwt(text, NOW)
      expect(decoded.ok).toBe(true)
      if (decoded.ok) {
        expect(decoded.header).toEqual({ alg: 'HS256', typ: 'JWT' })
        expect(decoded.payload.sub).toBe('u1')
      }
    }
  })

  it('explains what is wrong with a bad token', () => {
    expect(decodeJwt('', NOW)).toEqual({ ok: false, error: 'Paste a token to decode it.' })
    expect(decodeJwt('a.b', NOW)).toMatchObject({ ok: false })
    expect(decodeJwt(`${enc('nope')}.${enc({})}.x`, NOW)).toMatchObject({ ok: false, error: expect.stringContaining('header') })
    expect(decodeJwt(`${enc({})}.${enc('[1]')}.x`, NOW)).toMatchObject({ ok: false, error: expect.stringContaining('payload') })
  })

  it('decodes utf-8 claims', () => {
    const decoded = decodeJwt(unsigned({ name: 'محمد' }), NOW)
    expect(decoded.ok && decoded.payload.name).toBe('محمد')
  })
})

describe('claim times and state', () => {
  it('reads exp, iat and nbf as readable times', () => {
    const times = claimTimes({ exp: NOW / 1000 + 7200, iat: NOW / 1000 - 90, nbf: 'x' }, NOW)
    expect(times.map((t) => t.claim)).toEqual(['exp', 'iat'])
    expect(times[0]).toMatchObject({ iso: '2026-12-15T14:00:00.000Z', relative: 'in 2 hours' })
    expect(times[1].relative).toBe('1 minute ago')
  })

  it('classifies expired, valid, not yet valid and no expiry', () => {
    expect(jwtState({ exp: NOW / 1000 - 1 }, NOW)).toBe('expired')
    expect(jwtState({ exp: NOW / 1000 + 1 }, NOW)).toBe('valid')
    expect(jwtState({ exp: NOW / 1000 + 100, nbf: NOW / 1000 + 50 }, NOW)).toBe('not-yet-valid')
    expect(jwtState({}, NOW)).toBe('no-expiry')
  })

  it('words relative times', () => {
    expect(relativeTime(NOW / 1000, NOW)).toBe('now')
    expect(relativeTime(NOW / 1000 - 86400 * 3, NOW)).toBe('3 days ago')
  })
})

describe('finding tokens', () => {
  it('cleans and finds a token inside text', () => {
    const token = unsigned({ a: 1 })
    expect(cleanToken(`Bearer ${token}`)).toBe(token)
    expect(findJwtInText(`{"access_token":"${token}","expires_in":60}`)).toBe(token)
    expect(findJwtInText('{"ok":true}')).toBeNull()
  })
})

describe('verifyJwt', () => {
  const decodedOf = (token: string): DecodedJwt => {
    const decoded = decodeJwt(token, NOW)
    if (!decoded.ok) throw new Error(decoded.error)
    return decoded
  }

  it('verifies HS256 with the secret and rejects a wrong one', async () => {
    const key = await subtle.importKey('raw', new TextEncoder().encode('s3cret'), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign'])
    const token = await sign('HS256', { sub: 'a' }, key, { name: 'HMAC' })
    expect(await verifyJwt(decodedOf(token), 's3cret', subtle)).toMatchObject({ ok: true, valid: true })
    expect(await verifyJwt(decodedOf(token), 'other', subtle)).toMatchObject({ ok: true, valid: false })
  })

  it('verifies RS256 with a PEM public key and a JWK', async () => {
    const pair = (await subtle.generateKey({ name: 'RSASSA-PKCS1-v1_5', modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: 'SHA-256' }, true, ['sign', 'verify'])) as CryptoKeyPair
    const token = await sign('RS256', { sub: 'a' }, pair.privateKey, { name: 'RSASSA-PKCS1-v1_5' })
    expect(await verifyJwt(decodedOf(token), await pem(pair.publicKey), subtle)).toMatchObject({ ok: true, valid: true })
    const jwk = JSON.stringify(await subtle.exportKey('jwk', pair.publicKey))
    expect(await verifyJwt(decodedOf(token), jwk, subtle)).toMatchObject({ ok: true, valid: true })
    const other = (await subtle.generateKey({ name: 'RSASSA-PKCS1-v1_5', modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: 'SHA-256' }, true, ['sign', 'verify'])) as CryptoKeyPair
    expect(await verifyJwt(decodedOf(token), await pem(other.publicKey), subtle)).toMatchObject({ ok: true, valid: false })
  })

  it('verifies ES256', async () => {
    const pair = (await subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign', 'verify'])) as CryptoKeyPair
    const token = await sign('ES256', { sub: 'a' }, pair.privateKey, { name: 'ECDSA', hash: 'SHA-256' })
    expect(await verifyJwt(decodedOf(token), await pem(pair.publicKey), subtle)).toMatchObject({ ok: true, valid: true })
  })

  it('asks for a key, and refuses private keys, unsigned and unknown algorithms', async () => {
    const token = unsigned({ a: 1 })
    expect(await verifyJwt(decodedOf(token), '  ', subtle)).toMatchObject({ ok: false, message: expect.stringContaining('secret or public key') })
    const rs = unsigned({ a: 1 }, { alg: 'RS256' })
    expect(await verifyJwt(decodedOf(rs), '-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----', subtle)).toMatchObject({ ok: false, message: expect.stringContaining('public key') })
    expect(await verifyJwt(decodedOf(unsigned({}, { alg: 'none' })), 'x', subtle)).toMatchObject({ ok: false, message: expect.stringContaining('unsigned') })
    expect(await verifyJwt(decodedOf(unsigned({}, { alg: 'EdDSA' })), 'x', subtle)).toMatchObject({ ok: false, message: expect.stringContaining('not supported') })
  })
})
