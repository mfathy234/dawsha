import { createCipheriv, createDecipheriv, createHash, createHmac, createPrivateKey, createPublicKey, generateKeyPair, pbkdf2, privateDecrypt, publicEncrypt, randomBytes, scrypt, constants, timingSafeEqual } from 'node:crypto'
import { promisify } from 'node:util'
import {
  AAD_USE, CryptoError, ONE_WAY, PASS, algById, concatBytes, decodeText, formatBytes, fromB64, fromHex, ivBytes, ivLength, keyBytes, MAX_PBKDF2_ITERATIONS, MAX_SCRYPT_COST, opMessage,
  parseBytes, pemCheck, runEncoding, toB64u, ENCODING_KINDS,
  type CryptoAlg, type CryptoRequest, type CryptoResult
} from '../shared/cryptoTool'

const pbkdf2Async = promisify(pbkdf2)
const scryptAsync = promisify(scrypt) as (password: Buffer, salt: Buffer, length: number, options: object) => Promise<Buffer>
const keyPairAsync = promisify(generateKeyPair) as (type: 'rsa', options: object) => Promise<{ publicKey: string; privateKey: string }>

const TAG = 16
const view = (bytes: Uint8Array): Buffer => Buffer.from(bytes.buffer, bytes.byteOffset, bytes.length)
const cipherName = (alg: CryptoAlg): string => (alg.kind === 'chacha' ? 'chacha20-poly1305' : alg.kind === 'cbc' ? 'aes-256-cbc' : alg.kind === 'ctr' ? 'aes-256-ctr' : `aes-${alg.kind === 'pbkdf2' || alg.kind === 'scrypt' ? 256 : alg.bits}-gcm`)
const isAead = (kind: string): boolean => kind === 'gcm' || kind === 'chacha' || kind === 'pbkdf2' || kind === 'scrypt'

async function passphraseKey(alg: CryptoAlg, request: CryptoRequest): Promise<Buffer> {
  if (!request.passphrase) throw new CryptoError('Enter a passphrase.')
  const salt = fromHex(request.salt)
  const n = Math.floor(Number(request.iterations))
  if (!salt.length) throw new CryptoError('Enter a salt as hex, or choose New salt.')
  const noun = alg.kind === 'scrypt' ? 'Cost' : 'Iterations'
  if (!(n >= 1)) throw new CryptoError(`${noun} must be a whole number above 0.`)
  if (alg.kind === 'pbkdf2') {
    if (n > MAX_PBKDF2_ITERATIONS) throw new CryptoError('This tool allows up to 2,000,000 iterations.')
    return pbkdf2Async(request.passphrase, view(salt), n, 32, 'sha256')
  }
  if (n > MAX_SCRYPT_COST) throw new CryptoError(`This tool allows up to ${MAX_SCRYPT_COST.toLocaleString('en-US')} for cost.`)
  if (n < 2 || (n & (n - 1)) !== 0) throw new CryptoError('Cost must be a power of 2, such as 16384.')
  return scryptAsync(Buffer.from(request.passphrase, 'utf8'), view(salt), 32, { N: n, r: 8, p: 1, maxmem: 256 * 1024 * 1024 })
}

function encryptWith(name: string, kind: string, key: Buffer, iv: Buffer, aad: Buffer, data: Buffer): Buffer {
  const cipher = createCipheriv(name as 'aes-256-gcm', key, iv, isAead(kind) ? { authTagLength: TAG } : undefined) as ReturnType<typeof createCipheriv> & { setAAD(b: Buffer): void; getAuthTag(): Buffer }
  if (isAead(kind)) cipher.setAAD(aad)
  const body = Buffer.concat([cipher.update(data), cipher.final()])
  return isAead(kind) ? Buffer.concat([body, cipher.getAuthTag()]) : body
}

function decryptWith(name: string, kind: string, key: Buffer, iv: Buffer, aad: Buffer, data: Buffer): Buffer {
  const aead = isAead(kind)
  const decipher = createDecipheriv(name as 'aes-256-gcm', key, iv, aead ? { authTagLength: TAG } : undefined) as ReturnType<typeof createDecipheriv> & { setAAD(b: Buffer): void; setAuthTag(b: Buffer): void }
  if (aead) {
    decipher.setAAD(aad)
    decipher.setAuthTag(data.subarray(data.length - TAG))
  }
  const body = aead ? data.subarray(0, data.length - TAG) : data
  return Buffer.concat([decipher.update(body), decipher.final()])
}

async function symmetric(alg: CryptoAlg, request: CryptoRequest): Promise<CryptoResult> {
  const kind = alg.kind
  const key = PASS.includes(kind) ? await passphraseKey(alg, request) : view(keyBytes(alg, request.key, request.keyFormat))
  const size = ivLength(kind)
  const name = cipherName(alg)
  const aad = AAD_USE.includes(kind) ? Buffer.from(request.aad, 'utf8') : Buffer.alloc(0)
  if (!request.decrypt) {
    const iv = request.ivMode ? view(ivBytes(request.iv, size)) : randomBytes(size)
    const encrypted = encryptWith(name, kind, key, iv, aad, Buffer.from(request.input, 'utf8'))
    return { ok: true, output: formatBytes(request.combine ? concatBytes(iv, encrypted) : encrypted, request.outputFormat), ...(request.combine ? {} : { iv: iv.toString('hex') }) }
  }
  const data = parseBytes(request.input, request.outputFormat)
  let iv: Buffer
  let body: Buffer
  if (request.combine) {
    if (data.length < size + (kind === 'ctr' ? 0 : isAead(kind) ? TAG : 16)) throw new CryptoError('This data is too short to hold an IV and ciphertext. Check the format and the Combine option.')
    iv = view(data.slice(0, size))
    body = view(data.slice(size))
  } else {
    if (!request.ivMode) throw new CryptoError('This data has no IV attached. Choose Custom and enter the IV, or tick Combine IV + ciphertext + tag.')
    iv = view(ivBytes(request.iv, size))
    body = view(data)
  }
  if (isAead(kind) && body.length < TAG) throw new CryptoError('This data is too short to hold an IV and ciphertext. Check the format and the Combine option.')
  return { ok: true, output: decodeText(decryptWith(name, kind, key, iv, aad, body)) }
}

function tripleDes(request: CryptoRequest, alg: CryptoAlg): CryptoResult {
  if (!request.decrypt) throw new CryptoError('3DES is legacy and works for decrypt only. Switch to Decrypt to read old data.', true)
  const key = view(keyBytes(alg, request.key, request.keyFormat))
  const data = parseBytes(request.input, request.outputFormat)
  if (data.length % 8 || data.length < 16) throw new CryptoError(`3DES data comes in 8-byte blocks. This data is ${data.length} bytes.`)
  const decipher = createDecipheriv('des-ede3-cbc', key, view(data.slice(0, 8)))
  return { ok: true, output: decodeText(Buffer.concat([decipher.update(view(data.slice(8))), decipher.final()])) }
}

function fernet(request: CryptoRequest, alg: CryptoAlg): CryptoResult {
  const key = keyBytes(alg, request.key, 1)
  const signing = view(key.slice(0, 16))
  const encryption = view(key.slice(16))
  const sign = (body: Buffer): Buffer => createHmac('sha256', signing).update(body).digest()
  if (!request.decrypt) {
    const iv = randomBytes(16)
    const cipher = createCipheriv('aes-128-cbc', encryption, iv)
    const timestamp = Buffer.alloc(8)
    timestamp.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 1000)))
    const body = Buffer.concat([Buffer.from([0x80]), timestamp, iv, cipher.update(request.input, 'utf8'), cipher.final()])
    return { ok: true, output: toB64u(Buffer.concat([body, sign(body)])) }
  }
  let data: Buffer
  try {
    data = view(fromB64(request.input))
  } catch {
    throw new CryptoError("That isn't a Fernet token.")
  }
  if (data.length < 73 || data[0] !== 0x80) throw new CryptoError("That isn't a Fernet token.")
  const body = data.subarray(0, data.length - 32)
  const mac = data.subarray(data.length - 32)
  const expected = sign(body)
  if (mac.length !== expected.length || !timingSafeEqual(mac, expected)) throw new CryptoError("The token's signature doesn't match. The key is wrong, or the token was changed.")
  const decipher = createDecipheriv('aes-128-cbc', encryption, body.subarray(9, 25))
  return { ok: true, output: decodeText(Buffer.concat([decipher.update(body.subarray(25)), decipher.final()])) }
}

function rsa(request: CryptoRequest): CryptoResult {
  const label = request.decrypt ? 'Private' : 'Public'
  const pem = request.decrypt ? request.privateKey : request.publicKey
  const problem = pemCheck(pem, label)
  if (problem) throw new CryptoError(problem)
  let key
  try {
    key = request.decrypt ? createPrivateKey(pem) : createPublicKey(pem)
  } catch {
    throw new CryptoError(`That isn't a valid RSA ${label.toLowerCase()} key.`)
  }
  if (key.asymmetricKeyType !== 'rsa') throw new CryptoError(`That isn't a valid RSA ${label.toLowerCase()} key.`)
  const options = { key, padding: constants.RSA_PKCS1_OAEP_PADDING, oaepHash: 'sha256' }
  if (!request.decrypt) return { ok: true, output: formatBytes(publicEncrypt(options, Buffer.from(request.input, 'utf8')), request.outputFormat) }
  return { ok: true, output: decodeText(privateDecrypt(options, view(parseBytes(request.input, request.outputFormat)))) }
}

function oneWay(request: CryptoRequest, alg: CryptoAlg): CryptoResult {
  if (request.decrypt) throw new CryptoError(`${alg.name} is one-way, so there is nothing to decrypt. Switch to Encrypt to compute it.`, true)
  const text = Buffer.from(request.input, 'utf8')
  const digest = alg.kind === 'md5' ? createHash('md5').update(text).digest()
    : alg.kind === 'hmac' ? createHmac(`sha${alg.bits}`, view(keyBytes(alg, request.key, request.keyFormat))).update(text).digest()
    : createHash(`sha${alg.bits}`).update(text).digest()
  return { ok: true, output: formatBytes(digest, request.outputFormat) }
}

async function dispatch(request: CryptoRequest, alg: CryptoAlg): Promise<CryptoResult> {
  if (ENCODING_KINDS.includes(alg.kind)) return { ok: true, output: runEncoding(alg, request.decrypt, request.input) }
  if (ONE_WAY.includes(alg.kind)) return oneWay(request, alg)
  if (alg.kind === '3des') return tripleDes(request, alg)
  if (alg.kind === 'fernet') return fernet(request, alg)
  if (alg.kind === 'rsa') return rsa(request)
  return symmetric(alg, request)
}

/** Runs one request. Nothing in here logs or keeps keys, plaintext or ciphertext. */
export async function runCrypto(request: CryptoRequest): Promise<CryptoResult> {
  const alg = algById(request.alg)
  if (!alg) return { ok: false, error: 'The request is not valid.', soft: false }
  if (!request.input) return { ok: true, output: '' }
  try {
    return await dispatch(request, alg)
  } catch (error) {
    if (error instanceof CryptoError) return { ok: false, error: error.message, soft: error.soft }
    return { ok: false, error: opMessage(alg, request.decrypt), soft: false }
  }
}

export async function generateRsaPair(): Promise<{ publicKey: string; privateKey: string }> {
  return keyPairAsync('rsa', { modulusLength: 2048, publicExponent: 0x10001, publicKeyEncoding: { type: 'spki', format: 'pem' }, privateKeyEncoding: { type: 'pkcs8', format: 'pem' } })
}


