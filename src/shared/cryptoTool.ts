export class CryptoError extends Error {
  constructor(message: string, readonly soft = false) {
    super(message)
  }
}

export type CryptoKind = 'gcm' | 'cbc' | 'ctr' | 'chacha' | '3des' | 'pbkdf2' | 'scrypt' | 'rsa' | 'fernet' | 'hash' | 'hmac' | 'md5' | 'b64' | 'b64u' | 'hex' | 'url'

export interface CryptoAlg {
  id: string
  name: string
  kind: CryptoKind
  bits: number
  group: string
  use: string
  tag?: string
}

type Row = [id: string, name: string, kind: CryptoKind, bits: number, use: string, tag?: string]

const GROUPS: ReadonlyArray<[string, Row[]]> = [
  ['Symmetric', [
    ['aes-256-gcm', 'AES-256-GCM', 'gcm', 256, 'Authenticated encryption for most data. It also detects any change to the message.'],
    ['aes-192-gcm', 'AES-192-GCM', 'gcm', 192, 'Same as AES-256-GCM with a shorter key. Pick it when a system asks for 192 bits.'],
    ['aes-128-gcm', 'AES-128-GCM', 'gcm', 128, 'Fast and still strong. Fine when 128-bit keys are enough.'],
    ['aes-256-cbc', 'AES-256-CBC', 'cbc', 256, 'Older mode with no authentication tag. Use it to read existing data.'],
    ['aes-256-ctr', 'AES-256-CTR', 'ctr', 256, 'Stream-style mode with no tag. Never reuse an IV with the same key.'],
    ['chacha20-poly1305', 'ChaCha20-Poly1305', 'chacha', 256, 'Fast authenticated encryption, good where AES hardware is missing.'],
    ['3des', '3DES', '3des', 192, 'Legacy cipher. Decrypt only, to read old data.', 'legacy, decrypt only']
  ]],
  ['From a passphrase', [
    ['pbkdf2-gcm', 'AES-GCM + PBKDF2', 'pbkdf2', 256, 'Turns a passphrase into a key, then encrypts with AES-256-GCM.'],
    ['scrypt-gcm', 'AES-GCM + scrypt', 'scrypt', 256, 'Like PBKDF2, but it costs memory, so it is harder to brute force.']
  ]],
  ['Public key', [['rsa-oaep', 'RSA-OAEP (SHA-256)', 'rsa', 2048, 'Encrypt with a public key, decrypt with the private key. Best for short secrets.']]],
  ['Tokens', [['fernet', 'Fernet', 'fernet', 256, 'A signed, timestamped token. Common in Python services.']]],
  ['One-way', [
    ['sha-256', 'SHA-256', 'hash', 256, 'A one-way fingerprint of the text. Use it to compare data.'],
    ['sha-384', 'SHA-384', 'hash', 384, 'A longer one-way fingerprint of the text.'],
    ['sha-512', 'SHA-512', 'hash', 512, 'The longest SHA-2 fingerprint. Fast on 64-bit machines.'],
    ['hmac-sha256', 'HMAC-SHA256', 'hmac', 256, 'A hash that needs a secret key. Use it to sign webhooks.'],
    ['hmac-sha512', 'HMAC-SHA512', 'hmac', 512, 'HMAC with a longer hash. Same use as HMAC-SHA256.'],
    ['md5', 'MD5', 'md5', 128, 'Legacy fingerprint. Use it for checksums only, never for security.', 'legacy']
  ]],
  ['Encodings', [
    ['base64', 'Base64', 'b64', 0, 'Turns bytes into text. It is not encryption.'],
    ['base64url', 'Base64url', 'b64u', 0, 'Base64 that is safe in URLs and tokens. It is not encryption.'],
    ['hex', 'Hex', 'hex', 0, 'Shows bytes as 0-9 and a-f. It is not encryption.'],
    ['url', 'URL encode', 'url', 0, 'Escapes text for use in a URL. It is not encryption.']
  ]]
]

export const ALGS: readonly CryptoAlg[] = GROUPS.flatMap(([group, rows]) => rows.map(([id, name, kind, bits, use, tag]) => ({ id, name, kind, bits, group, use, ...(tag ? { tag } : {}) })))
export const algById = (id: string): CryptoAlg | undefined => ALGS.find((alg) => alg.id === id)
export const algLabel = (alg: CryptoAlg): string => alg.name + (alg.tag ? ` · ${alg.tag.split(',')[0]}` : '')

export const KEYED: readonly CryptoKind[] = ['gcm', 'cbc', 'ctr', 'chacha', '3des', 'hmac', 'fernet']
export const PASS: readonly CryptoKind[] = ['pbkdf2', 'scrypt']
export const IV_USE: readonly CryptoKind[] = ['gcm', 'cbc', 'ctr', 'chacha', 'pbkdf2', 'scrypt']
export const AAD_USE: readonly CryptoKind[] = ['gcm', 'chacha', 'pbkdf2', 'scrypt']
export const NO_FORMAT: readonly CryptoKind[] = ['fernet', 'b64', 'b64u', 'hex', 'url']
export const ONE_WAY: readonly CryptoKind[] = ['hash', 'hmac', 'md5']
export const ENCODING_KINDS: readonly CryptoKind[] = ['b64', 'b64u', 'hex', 'url']

export const MAX_INPUT_BYTES = 5 * 1024 * 1024
export const MAX_PBKDF2_ITERATIONS = 2_000_000
export const MAX_SCRYPT_COST = 131_072
export const DEFAULT_ITERATIONS: Record<'pbkdf2' | 'scrypt', string> = { pbkdf2: '100000', scrypt: '16384' }

export interface CryptoRequest {
  alg: string
  decrypt: boolean
  input: string
  /** How encrypted bytes are written and read: 0 Base64, 1 Hex. */
  outputFormat: 0 | 1
  /** How a typed key is written: 0 Hex, 1 Base64. */
  keyFormat: 0 | 1
  key: string
  passphrase: string
  salt: string
  iterations: string
  /** 0 Auto, 1 Custom. */
  ivMode: 0 | 1
  iv: string
  aad: string
  combine: boolean
  publicKey: string
  privateKey: string
}

export type CryptoResult = { ok: true; output: string; iv?: string } | { ok: false; error: string; soft: boolean }

export interface SavedKeyInfo {
  name: string
  alg: string
}

export interface SavedKeyData {
  keyFormat: 0 | 1
  key: string
  passphrase: string
  salt: string
  iterations: string
  publicKey: string
  privateKey: string
}

export type SavedKeyResult = { ok: true } | { ok: false; error: string }

export const CRYPTO_IPC = {
  run: 'cryptotool:run',
  keyPair: 'cryptotool:key-pair',
  list: 'cryptotool:keys',
  load: 'cryptotool:load-key',
  save: 'cryptotool:save-key',
  remove: 'cryptotool:delete-key'
} as const

export interface CryptoToolApi {
  run(request: CryptoRequest): Promise<CryptoResult>
  keyPair(): Promise<{ ok: true; publicKey: string; privateKey: string } | { ok: false; error: string }>
  listKeys(): Promise<SavedKeyInfo[]>
  loadKey(name: string): Promise<(SavedKeyData & { alg: string }) | null>
  saveKey(name: string, alg: string, data: SavedKeyData): Promise<SavedKeyResult>
  deleteKey(name: string): Promise<void>
}

/* ---------- encodings (they run in the window and in main) ---------- */

export const encodeText = (text: string): Uint8Array => new TextEncoder().encode(text)

export function decodeText(bytes: Uint8Array): string {
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes)
  } catch {
    throw new CryptoError("The result isn't readable text. If this was encrypted, the key is probably wrong.")
  }
}

export const toHex = (bytes: Uint8Array): string => Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('')

export function toB64(bytes: Uint8Array): string {
  let text = ''
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return btoa(text)
}

export const toB64u = (bytes: Uint8Array): string => toB64(bytes).replaceAll('+', '-').replaceAll('/', '_')

export function fromHex(text: string): Uint8Array {
  const clean = text.replace(/\s+/g, '')
  if (!/^[0-9a-f]*$/i.test(clean) || clean.length % 2) throw new CryptoError("That isn't valid hex. Use pairs of 0-9 and a-f.")
  return Uint8Array.from(clean.match(/../g) ?? [], (pair) => parseInt(pair, 16))
}

export function fromB64(text: string): Uint8Array {
  let clean = text.replace(/\s+/g, '').replaceAll('-', '+').replaceAll('_', '/').replace(/=+$/, '')
  if (!/^[A-Za-z0-9+/]*$/.test(clean) || clean.length % 4 === 1) throw new CryptoError("That isn't valid Base64.")
  clean += '='.repeat((4 - (clean.length % 4)) % 4)
  return Uint8Array.from(atob(clean), (char) => char.charCodeAt(0))
}

export const concatBytes = (...parts: Uint8Array[]): Uint8Array => {
  const out = new Uint8Array(parts.reduce((total, part) => total + part.length, 0))
  let at = 0
  for (const part of parts) {
    out.set(part, at)
    at += part.length
  }
  return out
}

export const formatBytes = (bytes: Uint8Array, format: 0 | 1): string => (format ? toHex(bytes) : toB64(bytes))

export function parseBytes(text: string, format: 0 | 1): Uint8Array {
  try {
    return format ? fromHex(text) : fromB64(text)
  } catch {
    throw new CryptoError(`The input is not valid ${format ? 'hex' : 'Base64'}. Check the format above the input.`)
  }
}

export function runEncoding(alg: CryptoAlg, decrypt: boolean, text: string): string {
  switch (alg.kind) {
    case 'b64': return decrypt ? decodeText(fromB64(text)) : toB64(encodeText(text))
    case 'b64u': return decrypt ? decodeText(fromB64(text)) : toB64u(encodeText(text)).replace(/=+$/, '')
    case 'hex': return decrypt ? decodeText(fromHex(text)) : toHex(encodeText(text))
    default:
      try {
        return decrypt ? decodeURIComponent(text) : encodeURIComponent(text)
      } catch {
        throw new CryptoError("That isn't a valid URL-encoded string.")
      }
  }
}

/* ---------- keys ---------- */

export const needBytes = (alg: CryptoAlg): number => (alg.kind === 'fernet' ? 32 : alg.kind === '3des' ? 24 : alg.kind === 'hmac' ? 0 : alg.bits / 8)

export function keyBytes(alg: CryptoAlg, rawKey: string, keyFormat: 0 | 1): Uint8Array {
  const raw = rawKey.trim()
  const format = alg.kind === 'fernet' ? 1 : keyFormat
  const need = needBytes(alg)
  if (!raw) throw new CryptoError('Enter a key, or choose Generate key.')
  if (!format) {
    const hex = raw.replace(/\s+/g, '')
    if (!/^[0-9a-f]*$/i.test(hex)) throw new CryptoError('The key has characters that are not hex. Use 0-9 and a-f.')
    if (need && hex.length !== need * 2) throw new CryptoError(`${alg.name} needs ${need * 2} hex characters (${need} bytes). This key has ${hex.length}.`)
    if (hex.length % 2) throw new CryptoError(`A hex key needs an even number of characters. This one has ${hex.length}.`)
    return fromHex(hex)
  }
  const bytes = fromB64(raw)
  if (need && bytes.length !== need) throw new CryptoError(`${alg.name} needs ${need} bytes (${Math.ceil(need / 3) * 4} Base64 characters). This key decodes to ${bytes.length} bytes.`)
  return bytes
}

export function pemCheck(text: string, label: 'Public' | 'Private'): string {
  if (!text.trim()) return `Paste or generate a ${label.toLowerCase()} key.`
  if (!text.includes(`-----BEGIN ${label.toUpperCase()} KEY-----`)) return `The ${label.toLowerCase()} key must start with -----BEGIN ${label.toUpperCase()} KEY-----.`
  return ''
}

export interface KeyInfo {
  hint: string
  error: string
  ok: string
}

export function keyInfo(alg: CryptoAlg, state: Pick<CryptoRequest, 'decrypt' | 'key' | 'keyFormat' | 'publicKey' | 'privateKey'>): KeyInfo {
  const info: KeyInfo = { hint: '', error: '', ok: '' }
  if (PASS.includes(alg.kind)) info.hint = 'Any passphrase works. A longer one is stronger.'
  else if (alg.kind === 'rsa') {
    info.hint = 'Encrypt with the public key. Decrypt with the private key.'
    const [label, text] = state.decrypt ? (['Private', state.privateKey] as const) : (['Public', state.publicKey] as const)
    if (text.trim()) info.error = pemCheck(text, label)
  } else if (KEYED.includes(alg.kind)) {
    const need = needBytes(alg)
    const format = alg.kind === 'fernet' ? 1 : state.keyFormat
    info.hint = alg.kind === 'hmac' ? 'Any length works. 32 bytes or more is a good choice.' : `${need} bytes · ${format ? `${Math.ceil(need / 3) * 4} Base64 characters` : `${need * 2} hex characters`}${alg.kind === 'fernet' ? ' · URL-safe Base64' : ''}`
    if (state.key.trim()) {
      try {
        keyBytes(alg, state.key, state.keyFormat)
        info.ok = 'Length is right.'
      } catch (error) {
        info.error = error instanceof Error ? error.message : ''
      }
    }
  }
  return info
}

export const ivLength = (kind: CryptoKind): number => (kind === 'cbc' || kind === 'ctr' ? 16 : kind === '3des' ? 8 : 12)

export function ivBytes(text: string, length: number): Uint8Array {
  const bytes = fromHex(text)
  if (bytes.length !== length) throw new CryptoError(`The IV must be ${length} bytes (${length * 2} hex characters). This one is ${bytes.length} bytes.`)
  return bytes
}

export function opMessage(alg: CryptoAlg, decrypt: boolean): string {
  if (alg.kind === 'rsa') return decrypt ? "Couldn't decrypt. This private key doesn't match the key used to encrypt." : 'This text is too long for RSA. A 2048-bit key takes up to 190 bytes. Use AES for longer text.'
  if (!decrypt) return "Couldn't encrypt. Check the key and the options."
  const what = PASS.includes(alg.kind) ? 'passphrase' : 'key'
  return AAD_USE.includes(alg.kind) ? `Couldn't decrypt. The ${what} is wrong, or the data or AAD was changed. The authentication tag didn't match.` : `Couldn't decrypt. The ${what} is wrong, or the data is damaged.`
}

/* ---------- request validation (main checks every call) ---------- */

const STRING_LIMIT = 64 * 1024

export function validateCryptoRequest(value: unknown): CryptoRequest | string {
  if (!value || typeof value !== 'object') return 'The request is not valid.'
  const v = value as Record<string, unknown>
  const text = (name: string, limit = STRING_LIMIT): string | null => (typeof v[name] === 'string' && (v[name] as string).length <= limit ? (v[name] as string) : null)
  const bit = (name: string): 0 | 1 | null => (v[name] === 0 || v[name] === 1 ? v[name] : null)
  const alg = text('alg', 40)
  const input = text('input', MAX_INPUT_BYTES * 2)
  const [key, passphrase, salt, iterations, iv, aad, publicKey, privateKey] = ['key', 'passphrase', 'salt', 'iterations', 'iv', 'aad', 'publicKey', 'privateKey'].map((name) => text(name))
  const outputFormat = bit('outputFormat')
  const keyFormat = bit('keyFormat')
  const ivMode = bit('ivMode')
  if (alg === null || !algById(alg) || input === null || key === null || passphrase === null || salt === null || iterations === null || iv === null || aad === null || publicKey === null || privateKey === null) return 'The request is not valid.'
  if (outputFormat === null || keyFormat === null || ivMode === null || typeof v.decrypt !== 'boolean' || typeof v.combine !== 'boolean') return 'The request is not valid.'
  if (new TextEncoder().encode(input).length > MAX_INPUT_BYTES) return 'The input is larger than 5 MB.'
  return { alg, decrypt: v.decrypt, input, outputFormat, keyFormat, key, passphrase, salt, iterations, ivMode, iv, aad, combine: v.combine, publicKey, privateKey }
}
