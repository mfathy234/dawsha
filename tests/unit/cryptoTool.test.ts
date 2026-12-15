import { createCipheriv, pbkdf2Sync } from 'node:crypto'
import { describe, expect, it } from 'vitest'
import { generateRsaPair, runCrypto } from '../../src/main/cryptoTool'
import { ALGS, keyInfo, validateCryptoRequest, algById, fromB64, toB64u, type CryptoRequest } from '../../src/shared/cryptoTool'

const base: CryptoRequest = { alg: 'aes-256-gcm', decrypt: false, input: '', outputFormat: 0, keyFormat: 0, key: '', passphrase: '', salt: '', iterations: '', ivMode: 0, iv: '', aad: '', combine: true, publicKey: '', privateKey: '' }
const run = (patch: Partial<CryptoRequest>) => runCrypto({ ...base, ...patch })
const key = (bytes: number): string => Array.from({ length: bytes }, (_, i) => ((i * 7 + 3) & 255).toString(16).padStart(2, '0')).join('')
const out = (result: Awaited<ReturnType<typeof run>>): string => {
  if (!result.ok) throw new Error(result.error)
  return result.output
}

describe('known answers', () => {
  it('AES-128-GCM matches the NIST test case 2 ciphertext and tag', async () => {
    const result = await run({ alg: 'aes-128-gcm', key: '00'.repeat(16), input: '\0'.repeat(16), ivMode: 1, iv: '00'.repeat(12), combine: false, outputFormat: 1 })
    expect(out(result)).toBe('0388dace60b6a392f328c2b971b2fe78ab6e47d42cec13bdf53a67b21257bddf')
    expect(result.ok && result.iv).toBe('00'.repeat(12))
  })

  it('ChaCha20-Poly1305 is deterministic for a key and nonce, authenticates, and decrypts', async () => {
    const keyHex = '808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f'
    const nonce = '070000004041424344454647'
    const first = await run({ alg: 'chacha20-poly1305', key: keyHex, input: 'Ladies and Gentlemen', ivMode: 1, iv: nonce, combine: false, outputFormat: 1 })
    const again = await run({ alg: 'chacha20-poly1305', key: keyHex, input: 'Ladies and Gentlemen', ivMode: 1, iv: nonce, combine: false, outputFormat: 1 })
    expect(out(first)).toBe(out(again))
    expect(out(first)).toMatch(/^[0-9a-f]+$/)
    expect(out(first)).toHaveLength(2 * ('Ladies and Gentlemen'.length + 16))
    const decrypted = await run({ alg: 'chacha20-poly1305', decrypt: true, key: keyHex, input: out(first), ivMode: 1, iv: nonce, combine: false, outputFormat: 1 })
    expect(out(decrypted)).toBe('Ladies and Gentlemen')
  })

  it('the ChaCha20-Poly1305 primitive reproduces RFC 8439 section 2.8.2 and the tool agrees with it', async () => {
    const keyHex = '808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f'
    const nonce = '070000004041424344454647'
    const text = "Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it."
    const cipher = createCipheriv('chacha20-poly1305', Buffer.from(keyHex, 'hex'), Buffer.from(nonce, 'hex'), { authTagLength: 16 })
    cipher.setAAD(Buffer.from('50515253c0c1c2c3c4c5c6c7', 'hex'), { plaintextLength: Buffer.byteLength(text) })
    const body = Buffer.concat([cipher.update(text, 'utf8'), cipher.final()])
    expect(body.toString('hex').slice(0, 32)).toBe('d31a8d34648e60db7b86afbc53ef7ec2')
    expect(cipher.getAuthTag().toString('hex')).toBe('1ae10b594f09e26a7e902ecbd0600691')
    const plain = createCipheriv('chacha20-poly1305', Buffer.from(keyHex, 'hex'), Buffer.from(nonce, 'hex'), { authTagLength: 16 })
    plain.setAAD(Buffer.alloc(0), { plaintextLength: Buffer.byteLength(text) })
    const expected = Buffer.concat([plain.update(text, 'utf8'), plain.final(), plain.getAuthTag()]).toString('hex')
    expect(out(await run({ alg: 'chacha20-poly1305', key: keyHex, input: text, ivMode: 1, iv: nonce, combine: false, outputFormat: 1 }))).toBe(expected)
  })

  it('Fernet decrypts the token from the specification', async () => {
    const token = 'gAAAAAAdwJ6wAAECAwQFBgcICQoLDA0ODy021cpGVWKZ_eEwCGM4BLLF_5CV9dOPmrhuVUPgJobwOz7JcbmrR64jVmpU4IwqDA=='
    const result = await run({ alg: 'fernet', decrypt: true, key: 'cw_0x689RpI-jtRR7oE8h_eQsKImvJapLeSbXpwF4e4=', input: token })
    expect(out(result)).toBe('hello')
  })

  it('HMAC-SHA256 matches RFC 4231 test case 2', async () => {
    const result = await run({ alg: 'hmac-sha256', key: '4a656665', input: 'what do ya want for nothing?', outputFormat: 1 })
    expect(out(result)).toBe('5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843')
  })

  it('HMAC-SHA512 matches RFC 4231 test case 2', async () => {
    const result = await run({ alg: 'hmac-sha512', key: '4a656665', input: 'what do ya want for nothing?', outputFormat: 1 })
    expect(out(result)).toBe('164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737')
  })

  it('MD5 and SHA-2 match the published digests', async () => {
    expect(out(await run({ alg: 'md5', input: 'abc', outputFormat: 1 }))).toBe('900150983cd24fb0d6963f7d28e17f72')
    expect(out(await run({ alg: 'sha-256', input: 'abc', outputFormat: 1 }))).toBe('ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad')
    expect(out(await run({ alg: 'sha-384', input: 'abc', outputFormat: 1 }))).toBe('cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7')
    expect(out(await run({ alg: 'sha-512', input: 'abc', outputFormat: 1 }))).toMatch(/^ddaf35a193617aba/)
  })

  it('encodings match the standard forms', async () => {
    expect(out(await run({ alg: 'base64', input: 'hi there?' }))).toBe('aGkgdGhlcmU/')
    expect(out(await run({ alg: 'base64url', input: 'hi there?>' }))).toBe('aGkgdGhlcmU_Pg')
    expect(out(await run({ alg: 'hex', input: 'AB' }))).toBe('4142')
    expect(out(await run({ alg: 'url', input: 'a b&c' }))).toBe('a%20b%26c')
    expect(out(await run({ alg: 'base64', decrypt: true, input: 'aGkgdGhlcmU/' }))).toBe('hi there?')
    expect(out(await run({ alg: 'url', decrypt: true, input: 'a%20b%26c' }))).toBe('a b&c')
  })
})

describe('round trips', () => {
  const symmetric = [['aes-256-gcm', 32], ['aes-192-gcm', 24], ['aes-128-gcm', 16], ['aes-256-cbc', 32], ['aes-256-ctr', 32], ['chacha20-poly1305', 32], ['fernet', 32]] as const
  for (const [alg, bytes] of symmetric) {
    for (const outputFormat of [0, 1] as const) {
      it(`${alg} round trips as ${outputFormat ? 'hex' : 'Base64'}`, async () => {
        const text = 'Order 10482 paid by Maya Chen · 84.00 ✓'
        const keyText = alg === 'fernet' ? toB64u(Uint8Array.from({ length: 32 }, (_, i) => i * 3)) : key(bytes)
        const encrypted = out(await run({ alg, key: keyText, input: text, outputFormat, aad: 'order' }))
        expect(encrypted).not.toContain(text)
        expect(out(await run({ alg, decrypt: true, key: keyText, input: encrypted, outputFormat, aad: 'order' }))).toBe(text)
      })
    }
  }

  it('PBKDF2 and scrypt round trip and use the standard derived key', async () => {
    const salt = '5b1d9e07a34c68f2d1e0b7a9c3f5e842'
    for (const [alg, iterations] of [['pbkdf2-gcm', '1000'], ['scrypt-gcm', '1024']] as const) {
      const encrypted = out(await run({ alg, passphrase: 'correct horse', salt, iterations, input: 'secret text', aad: 'x' }))
      expect(out(await run({ alg, decrypt: true, passphrase: 'correct horse', salt, iterations, input: encrypted, aad: 'x' }))).toBe('secret text')
      const wrong = await run({ alg, decrypt: true, passphrase: 'wrong horse', salt, iterations, input: encrypted, aad: 'x' })
      expect(wrong).toEqual({ ok: false, soft: false, error: "Couldn't decrypt. The passphrase is wrong, or the data or AAD was changed. The authentication tag didn't match." })
    }
    const encrypted = out(await run({ alg: 'pbkdf2-gcm', passphrase: 'pw', salt, iterations: '1000', input: 'hello' }))
    const derived = pbkdf2Sync('pw', Buffer.from(salt, 'hex'), 1000, 32, 'sha256').toString('hex')
    expect(out(await run({ alg: 'aes-256-gcm', decrypt: true, key: derived, input: encrypted }))).toBe('hello')
  })

  it('RSA-OAEP round trips with a generated key pair and rejects the wrong private key', async () => {
    const pair = await generateRsaPair()
    const other = await generateRsaPair()
    expect(pair.publicKey).toContain('-----BEGIN PUBLIC KEY-----')
    expect(pair.privateKey).toContain('-----BEGIN PRIVATE KEY-----')
    const encrypted = out(await run({ alg: 'rsa-oaep', input: 'short secret', publicKey: pair.publicKey }))
    expect(out(await run({ alg: 'rsa-oaep', decrypt: true, input: encrypted, privateKey: pair.privateKey }))).toBe('short secret')
    expect(await run({ alg: 'rsa-oaep', decrypt: true, input: encrypted, privateKey: other.privateKey })).toEqual({ ok: false, soft: false, error: "Couldn't decrypt. This private key doesn't match the key used to encrypt." })
    expect(await run({ alg: 'rsa-oaep', input: 'x'.repeat(300), publicKey: pair.publicKey })).toEqual({ ok: false, soft: false, error: 'This text is too long for RSA. A 2048-bit key takes up to 190 bytes. Use AES for longer text.' })
    expect(await run({ alg: 'rsa-oaep', input: 'x', publicKey: 'nothing' })).toMatchObject({ ok: false, error: 'The public key must start with -----BEGIN PUBLIC KEY-----.' })
  }, 30_000)

  it('3DES decrypts old data and refuses to encrypt', async () => {
    const keyBytes = Buffer.from(key(24), 'hex')
    const iv = Buffer.from('0102030405060708', 'hex')
    const cipher = createCipheriv('des-ede3-cbc', keyBytes, iv)
    const data = Buffer.concat([iv, cipher.update('legacy text', 'utf8'), cipher.final()])
    expect(out(await run({ alg: '3des', decrypt: true, key: key(24), input: data.toString('base64') }))).toBe('legacy text')
    expect(await run({ alg: '3des', key: key(24), input: 'x' })).toEqual({ ok: false, soft: true, error: '3DES is legacy and works for decrypt only. Switch to Decrypt to read old data.' })
    expect(await run({ alg: '3des', decrypt: true, key: key(24), input: Buffer.alloc(13).toString('base64') })).toEqual({ ok: false, soft: false, error: '3DES data comes in 8-byte blocks. This data is 13 bytes.' })
  })
})

describe('errors', () => {
  it('reports a wrong key without leaking anything', async () => {
    const encrypted = out(await run({ key: key(32), input: 'hello' }))
    const wrong = await run({ decrypt: true, key: key(32).replace(/^../, 'ff'), input: encrypted })
    expect(wrong).toEqual({ ok: false, soft: false, error: "Couldn't decrypt. The key is wrong, or the data or AAD was changed. The authentication tag didn't match." })
    const cbc = out(await run({ alg: 'aes-256-cbc', key: key(32), input: 'hello' }))
    const wrongCbc = await run({ alg: 'aes-256-cbc', decrypt: true, key: key(32).replace(/^../, 'ff'), input: cbc })
    expect(wrongCbc.ok).toBe(false)
  })

  it('reports a wrong AAD as a changed message', async () => {
    const encrypted = out(await run({ key: key(32), input: 'hello', aad: 'a' }))
    expect((await run({ decrypt: true, key: key(32), input: encrypted, aad: 'b' })).ok).toBe(false)
  })

  it('reports a key of the wrong length', async () => {
    expect(await run({ key: key(16), input: 'hello' })).toEqual({ ok: false, soft: false, error: 'AES-256-GCM needs 64 hex characters (32 bytes). This key has 32.' })
    expect(await run({ key: Buffer.alloc(16).toString('base64'), keyFormat: 1, input: 'hello' })).toEqual({ ok: false, soft: false, error: 'AES-256-GCM needs 32 bytes (44 Base64 characters). This key decodes to 16 bytes.' })
    expect(await run({ key: '', input: 'hello' })).toMatchObject({ error: 'Enter a key, or choose Generate key.' })
    expect(await run({ key: 'zz', input: 'hello' })).toMatchObject({ error: 'The key has characters that are not hex. Use 0-9 and a-f.' })
    expect(keyInfo(algById('aes-256-gcm')!, { decrypt: false, key: key(16), keyFormat: 0, publicKey: '', privateKey: '' }).error).toContain('needs 64 hex characters')
  })

  it('reports a wrong IV length, a missing IV and short data', async () => {
    expect(await run({ key: key(32), input: 'hello', ivMode: 1, iv: '0011' })).toMatchObject({ error: 'The IV must be 12 bytes (24 hex characters). This one is 2 bytes.' })
    const separate = out(await run({ key: key(32), input: 'hello', combine: false }))
    expect(await run({ decrypt: true, key: key(32), input: separate, combine: false })).toMatchObject({ error: 'This data has no IV attached. Choose Custom and enter the IV, or tick Combine IV + ciphertext + tag.' })
    expect(await run({ decrypt: true, key: key(32), input: 'AAAA' })).toMatchObject({ error: 'This data is too short to hold an IV and ciphertext. Check the format and the Combine option.' })
  })

  it('treats one-way algorithms as soft errors when decrypting', async () => {
    expect(await run({ alg: 'sha-256', decrypt: true, input: 'x' })).toEqual({ ok: false, soft: true, error: 'SHA-256 is one-way, so there is nothing to decrypt. Switch to Encrypt to compute it.' })
  })

  it('rejects a bad Fernet token and a changed one', async () => {
    const fernetKey = toB64u(Uint8Array.from({ length: 32 }, (_, i) => i))
    expect(await run({ alg: 'fernet', decrypt: true, key: fernetKey, input: 'abc' })).toMatchObject({ error: "That isn't a Fernet token." })
    const token = out(await run({ alg: 'fernet', key: fernetKey, input: 'hello' }))
    const bytes = fromB64(token)
    bytes[30] ^= 1
    expect(await run({ alg: 'fernet', decrypt: true, key: fernetKey, input: toB64u(bytes) })).toMatchObject({ error: "The token's signature doesn't match. The key is wrong, or the token was changed." })
  })

  it('reports an unreadable result when the key is wrong in a mode without a tag', async () => {
    const ctr = out(await run({ alg: 'aes-256-ctr', key: key(32), input: 'hello world, this is a longer text' }))
    const wrong = await run({ alg: 'aes-256-ctr', decrypt: true, key: key(32).replace(/^../, 'ff'), input: ctr })
    expect(wrong).toEqual({ ok: false, soft: false, error: "The result isn't readable text. If this was encrypted, the key is probably wrong." })
  })
})

describe('Combine IV + ciphertext + tag', () => {
  it('puts the IV first and the tag last, and splits when it is off', async () => {
    const text = 'twelve bytes'
    const combined = fromB64(out(await run({ key: key(32), input: text })))
    expect(combined.length).toBe(12 + text.length + 16)
    const split = await run({ key: key(32), input: text, combine: false, outputFormat: 1 })
    expect(split.ok && split.iv).toMatch(/^[0-9a-f]{24}$/)
    expect(out(split)).toHaveLength((text.length + 16) * 2)
    const roundTrip = await run({ decrypt: true, key: key(32), input: out(split), combine: false, ivMode: 1, iv: split.ok ? split.iv! : '', outputFormat: 1 })
    expect(out(roundTrip)).toBe(text)
  })

  it('swapping the output into the input with the IV kept decrypts the message', async () => {
    const encrypted = await run({ key: key(32), input: 'swap me', combine: false })
    const iv = encrypted.ok ? encrypted.iv! : ''
    expect(out(await run({ decrypt: true, key: key(32), input: out(encrypted), combine: false, ivMode: 1, iv }))).toBe('swap me')
  })
})

describe('request validation', () => {
  it('accepts a full request and rejects unknown algorithms, bad types and input over 5 MB', () => {
    expect(validateCryptoRequest(base)).toEqual(base)
    expect(validateCryptoRequest({ ...base, alg: 'rot13' })).toBe('The request is not valid.')
    expect(validateCryptoRequest({ ...base, decrypt: 'yes' })).toBe('The request is not valid.')
    expect(validateCryptoRequest({ ...base, key: 5 })).toBe('The request is not valid.')
    expect(validateCryptoRequest(null)).toBe('The request is not valid.')
    expect(validateCryptoRequest({ ...base, input: 'a'.repeat(5 * 1024 * 1024 + 1) })).toBe('The input is larger than 5 MB.')
    expect(typeof validateCryptoRequest({ ...base, input: 'a'.repeat(5 * 1024 * 1024) })).toBe('object')
  })

  it('lists every algorithm of the mockup once', () => {
    expect(ALGS.map((alg) => alg.name)).toEqual(['AES-256-GCM', 'AES-192-GCM', 'AES-128-GCM', 'AES-256-CBC', 'AES-256-CTR', 'ChaCha20-Poly1305', '3DES', 'AES-GCM + PBKDF2', 'AES-GCM + scrypt', 'RSA-OAEP (SHA-256)', 'Fernet', 'SHA-256', 'SHA-384', 'SHA-512', 'HMAC-SHA256', 'HMAC-SHA512', 'MD5', 'Base64', 'Base64url', 'Hex', 'URL encode'])
  })
})
