import { createHash, createHmac, randomBytes } from 'node:crypto'
import type { Auth } from '../../shared/http/types'

export function applyAuth(auth: Auth, url: URL, headers: Record<string, string>, method: string, body: Buffer): void {
  if (auth.type === 'ntlm') throw new Error('NTLM authentication is not supported yet; it requires a maintained NTLM dependency.')
  if (auth.type === 'bearer') headers.authorization = `Bearer ${auth.token}`
  if (auth.type === 'basic') headers.authorization = `Basic ${Buffer.from(`${auth.username}:${auth.password}`).toString('base64')}`
  if (auth.type === 'apikey') {
    if (auth.addTo === 'query') url.searchParams.set(auth.key, auth.value)
    else headers[auth.key.toLowerCase()] = auth.value
  }
  if (auth.type === 'aws') signAws(auth, url, headers, method, body)
}

function signAws(auth: Extract<Auth, { type: 'aws' }>, url: URL, headers: Record<string, string>, method: string, body: Buffer): void {
  const hash = (text: string | Buffer) => createHash('sha256').update(text).digest('hex')
  const hmac = (key: string | Buffer, text: string) => createHmac('sha256', key).update(text).digest()
  const encode = (text: string) => encodeURIComponent(text).replace(/[!'()*]/g, char => `%${char.charCodeAt(0).toString(16).toUpperCase()}`)
  const date = headers['x-amz-date'] ?? new Date().toISOString().replace(/[:-]|\.\d{3}/g, '')
  const day = date.slice(0, 8)
  headers.host = url.host
  headers['x-amz-date'] = date
  headers['x-amz-content-sha256'] = hash(body)
  if (auth.sessionToken) headers['x-amz-security-token'] = auth.sessionToken
  const names = Object.keys(headers).filter(k => k !== 'authorization').sort()
  const canonicalHeaders = names.map(key => `${key}:${headers[key].trim().replace(/\s+/g, ' ')}\n`).join('')
  const query = [...url.searchParams.entries()].map(([key, value]) => [encode(key), encode(value)]).sort(([a, av], [b, bv]) => a < b ? -1 : a > b ? 1 : av < bv ? -1 : av > bv ? 1 : 0).map(pair => pair.join('=')).join('&')
  const path = url.pathname.split('/').map(segment => encode(decodeURIComponent(segment))).join('/')
  const canonical = [method, path, query, canonicalHeaders, names.join(';'), hash(body)].join('\n')
  const scope = `${day}/${auth.region}/${auth.service}/aws4_request`
  const stringToSign = `AWS4-HMAC-SHA256\n${date}\n${scope}\n${hash(canonical)}`
  const key = hmac(hmac(hmac(hmac(`AWS4${auth.secretKey}`, day), auth.region), auth.service), 'aws4_request')
  const signature = createHmac('sha256', key).update(stringToSign).digest('hex')
  headers.authorization = `AWS4-HMAC-SHA256 Credential=${auth.accessKey}/${scope}, SignedHeaders=${names.join(';')}, Signature=${signature}`
}

export function digestHeader(auth: Extract<Auth, { type: 'digest' }>, challenge: string, method: string, url: URL, body: Buffer): string {
  const params: Record<string, string> = {}
  for (const match of challenge.matchAll(/([\w-]+)\s*=\s*(?:"([^"]*)"|([^,\s]+))/g)) params[match[1].toLowerCase()] = match[2] ?? match[3]
  const algorithm = (params.algorithm ?? 'MD5').toUpperCase()
  if (!['MD5', 'MD5-SESS', 'SHA-256', 'SHA-256-SESS', 'SHA-512-256', 'SHA-512-256-SESS'].includes(algorithm)) throw new Error(`Unsupported digest algorithm: ${algorithm}`)
  const hash = (value: string | Buffer) => createHash(algorithm.replace('-SESS', '').toLowerCase().replace('sha-512-256', 'sha512-256')).update(value).digest('hex')
  const cnonce = randomBytes(16).toString('hex')
  const uri = `${url.pathname}${url.search}`
  let ha1 = hash(`${auth.username}:${params.realm}:${auth.password}`)
  if (algorithm.endsWith('-SESS')) ha1 = hash(`${ha1}:${params.nonce}:${cnonce}`)
  const qops = (params.qop ?? '').split(',').map(value => value.trim())
  const qop = qops.includes('auth') ? 'auth' : qops.includes('auth-int') ? 'auth-int' : ''
  if (params.qop && !qop) throw new Error('Unsupported digest quality of protection')
  const ha2 = hash(`${method}:${uri}${qop === 'auth-int' ? `:${hash(body)}` : ''}`)
  const response = hash(qop ? `${ha1}:${params.nonce}:00000001:${cnonce}:${qop}:${ha2}` : `${ha1}:${params.nonce}:${ha2}`)
  const quote = (value: string) => `"${value.replace(/["\\]/g, '\\$&')}"`
  const fields = [`username=${quote(auth.username)}`, `realm=${quote(params.realm ?? '')}`, `nonce=${quote(params.nonce ?? '')}`, `uri=${quote(uri)}`, `response=${quote(response)}`, `algorithm=${algorithm}`]
  if (params.opaque) fields.push(`opaque=${quote(params.opaque)}`)
  if (qop) fields.push(`qop=${qop}`, 'nc=00000001', `cnonce=${quote(cnonce)}`)
  return `Digest ${fields.join(', ')}`
}
