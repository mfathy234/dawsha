export interface JwtClaimTime {
  claim: 'exp' | 'iat' | 'nbf'
  seconds: number
  iso: string
  relative: string
}

export type JwtState = 'expired' | 'valid' | 'not-yet-valid' | 'no-expiry'

export interface DecodedJwt {
  ok: true
  header: Record<string, unknown>
  payload: Record<string, unknown>
  signature: string
  signingInput: string
  times: JwtClaimTime[]
  state: JwtState
}

export type JwtDecode = DecodedJwt | { ok: false; error: string }

export type JwtVerification = { ok: true; valid: boolean; message: string } | { ok: false; message: string }

const TIME_CLAIMS = ['exp', 'iat', 'nbf'] as const
const JWT_IN_TEXT = /eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]*/

export function cleanToken(text: string): string {
  return text.trim().replace(/^["']|["']$/g, '').replace(/^bearer\s+/i, '').replace(/\s+/g, '')
}

export function base64UrlToBytes(part: string): Uint8Array {
  const padded = part.replace(/-/g, '+').replace(/_/g, '/').padEnd(Math.ceil(part.length / 4) * 4, '=')
  const binary = atob(padded)
  const bytes = new Uint8Array(binary.length)
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i)
  return bytes
}

function jsonPart(part: string, label: string): Record<string, unknown> {
  let value: unknown
  try {
    value = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(base64UrlToBytes(part)))
  } catch {
    throw new Error(`The ${label} is not valid base64url JSON.`)
  }
  if (value === null || typeof value !== 'object' || Array.isArray(value)) throw new Error(`The ${label} is not a JSON object.`)
  return value as Record<string, unknown>
}

export function relativeTime(seconds: number, nowMs: number): string {
  const delta = Math.round(seconds - nowMs / 1000)
  const span = Math.abs(delta)
  const units: Array<[number, string]> = [[86400, 'day'], [3600, 'hour'], [60, 'minute'], [1, 'second']]
  const [size, name] = units.find(([unit]) => span >= unit) ?? [1, 'second']
  const count = Math.floor(span / size)
  if (span === 0) return 'now'
  const text = `${count} ${name}${count === 1 ? '' : 's'}`
  return delta > 0 ? `in ${text}` : `${text} ago`
}

export function claimTimes(payload: Record<string, unknown>, nowMs: number): JwtClaimTime[] {
  return TIME_CLAIMS.flatMap((claim) => {
    const value = payload[claim]
    if (typeof value !== 'number' || !Number.isFinite(value) || Math.abs(value) > 8.64e12 / 1000) return []
    return [{ claim, seconds: value, iso: new Date(value * 1000).toISOString(), relative: relativeTime(value, nowMs) }]
  })
}

export function jwtState(payload: Record<string, unknown>, nowMs: number): JwtState {
  const exp = payload.exp
  const nbf = payload.nbf
  if (typeof exp === 'number' && Number.isFinite(exp) && exp * 1000 <= nowMs) return 'expired'
  if (typeof nbf === 'number' && Number.isFinite(nbf) && nbf * 1000 > nowMs) return 'not-yet-valid'
  return typeof exp === 'number' && Number.isFinite(exp) ? 'valid' : 'no-expiry'
}

export function decodeJwt(text: string, nowMs: number = Date.now()): JwtDecode {
  const token = cleanToken(text)
  if (token === '') return { ok: false, error: 'Paste a token to decode it.' }
  const parts = token.split('.')
  if (parts.length !== 3) return { ok: false, error: 'This is not a JWT. A token has three parts separated by dots.' }
  try {
    const header = jsonPart(parts[0], 'header')
    const payload = jsonPart(parts[1], 'payload')
    return { ok: true, header, payload, signature: parts[2], signingInput: `${parts[0]}.${parts[1]}`, times: claimTimes(payload, nowMs), state: jwtState(payload, nowMs) }
  } catch (error) {
    return { ok: false, error: error instanceof Error ? error.message : 'This token could not be decoded.' }
  }
}

/** The first JWT inside any text: a header value, a response body or a pasted line. */
export function findJwtInText(text: string): string | null {
  return JWT_IN_TEXT.exec(text)?.[0] ?? null
}

type Family = 'HS' | 'RS' | 'PS' | 'ES'

const HASH: Record<string, string> = { '256': 'SHA-256', '384': 'SHA-384', '512': 'SHA-512' }
const CURVE: Record<string, string> = { '256': 'P-256', '384': 'P-384', '512': 'P-521' }

function algorithm(alg: string): { family: Family; bits: string } | null {
  const match = /^(HS|RS|PS|ES)(256|384|512)$/.exec(alg)
  return match ? { family: match[1] as Family, bits: match[2] } : null
}

function pemBytes(pem: string): Uint8Array {
  return base64UrlToBytes(pem.replace(/-----[^-]+-----/g, '').replace(/\s+/g, '').replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, ''))
}

async function importKey(subtle: SubtleCrypto, family: Family, bits: string, key: string): Promise<CryptoKey> {
  const hash = HASH[bits]
  const params = family === 'RS' ? { name: 'RSASSA-PKCS1-v1_5', hash } : family === 'PS' ? { name: 'RSA-PSS', hash } : { name: 'ECDSA', namedCurve: CURVE[bits] }
  const trimmed = key.trim()
  if (/^\{/.test(trimmed)) {
    let jwk: JsonWebKey
    try {
      jwk = JSON.parse(trimmed) as JsonWebKey
    } catch {
      throw new Error('The key looks like a JWK but is not valid JSON.')
    }
    return subtle.importKey('jwk', { ...jwk, key_ops: ['verify'], ext: true, alg: undefined }, params, false, ['verify'])
  }
  if (/BEGIN (RSA )?PRIVATE KEY|BEGIN ENCRYPTED/.test(trimmed)) throw new Error('Paste the public key, not the private key.')
  if (/BEGIN RSA PUBLIC KEY/.test(trimmed)) throw new Error('This is a PKCS#1 key. Convert it to a PEM that starts with BEGIN PUBLIC KEY, or paste it as a JWK.')
  if (!/BEGIN PUBLIC KEY/.test(trimmed)) throw new Error('Paste a public key in PEM form (BEGIN PUBLIC KEY) or as a JWK.')
  return subtle.importKey('spki', pemBytes(trimmed) as BufferSource, params, false, ['verify'])
}

/** Checks the signature locally. A secret (HS*) or a public key (RS*, PS*, ES*) is required; nothing leaves the window. */
export async function verifyJwt(decoded: DecodedJwt, key: string, subtle: SubtleCrypto = globalThis.crypto.subtle): Promise<JwtVerification> {
  const alg = typeof decoded.header.alg === 'string' ? decoded.header.alg : ''
  const parsed = algorithm(alg)
  if (!parsed) return { ok: false, message: alg === 'none' ? 'This token is unsigned (alg none), so there is no signature to verify.' : `The algorithm ${alg || '(missing)'} is not supported for verification.` }
  if (key.trim() === '') return { ok: false, message: 'Enter a secret or public key to verify the signature.' }
  try {
    const data = new TextEncoder().encode(decoded.signingInput)
    const signature = base64UrlToBytes(decoded.signature)
    let valid: boolean
    if (parsed.family === 'HS') {
      const secret = await subtle.importKey('raw', new TextEncoder().encode(key), { name: 'HMAC', hash: HASH[parsed.bits] }, false, ['verify'])
      valid = await subtle.verify('HMAC', secret, signature as BufferSource, data)
    } else {
      const publicKey = await importKey(subtle, parsed.family, parsed.bits, key)
      const params = parsed.family === 'RS' ? { name: 'RSASSA-PKCS1-v1_5' } : parsed.family === 'PS' ? { name: 'RSA-PSS', saltLength: Number(parsed.bits) / 8 } : { name: 'ECDSA', hash: HASH[parsed.bits] }
      valid = await subtle.verify(params, publicKey, signature as BufferSource, data)
    }
    return { ok: true, valid, message: valid ? `The ${alg} signature matches this key.` : `The ${alg} signature does not match this key.` }
  } catch (error) {
    return { ok: false, message: error instanceof Error ? error.message : 'The key could not be used.' }
  }
}
