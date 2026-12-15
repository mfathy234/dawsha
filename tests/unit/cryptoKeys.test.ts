import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, it } from 'vitest'
import { SavedKeys } from '../../src/main/cryptoKeys'
import type { SavedKeyData } from '../../src/shared/cryptoTool'

const cipher = { available: () => true, encrypt: (text: string) => Buffer.from(text, 'utf8').reverse(), decrypt: (data: Buffer) => Buffer.from(data).reverse().toString('utf8') }
const data: SavedKeyData = { keyFormat: 0, key: 'abcdef0123456789', passphrase: '', salt: '', iterations: '', publicKey: '', privateKey: '' }
const dirs: string[] = []
const folder = (): string => {
  const dir = mkdtempSync(join(tmpdir(), 'dawsha-keys-'))
  dirs.push(dir)
  return dir
}
afterEach(() => { for (const dir of dirs.splice(0)) rmSync(dir, { recursive: true, force: true }) })

describe('saved keys', () => {
  it('saves, lists without secrets, loads, and deletes', async () => {
    const dir = folder()
    const keys = new SavedKeys(dir, cipher)
    expect(await keys.save('Staging API key', 'aes-256-gcm', data)).toEqual({ ok: true })
    expect(await keys.list()).toEqual([{ name: 'Staging API key', alg: 'aes-256-gcm' }])
    expect(await keys.load('Staging API key')).toEqual({ ...data, alg: 'aes-256-gcm' })
    await keys.flush()
    expect(readFileSync(join(dir, 'crypto-keys.json'), 'utf8')).not.toContain('abcdef0123456789')
    await keys.remove('Staging API key')
    expect(await keys.list()).toEqual([])
    await keys.flush()
    expect(await new SavedKeys(dir, cipher).list()).toEqual([])
  })

  it('refuses a duplicate name, an empty name, and a missing keystore', async () => {
    const keys = new SavedKeys(folder(), cipher)
    await keys.save('One', 'aes-256-gcm', data)
    expect(await keys.save('one', 'aes-256-gcm', data)).toEqual({ ok: false, error: 'Use a unique name.' })
    expect(await keys.save('  ', 'aes-256-gcm', data)).toEqual({ ok: false, error: 'Give the key a name.' })
    const locked = new SavedKeys(folder(), { ...cipher, available: () => false })
    expect((await locked.save('Two', 'aes-256-gcm', data)).ok).toBe(false)
  })

  it('survives a restart', async () => {
    const dir = folder()
    const first = new SavedKeys(dir, cipher)
    await first.save('Kept', 'hmac-sha256', data)
    await first.flush()
    expect(await new SavedKeys(dir, cipher).load('Kept')).toMatchObject({ key: data.key, alg: 'hmac-sha256' })
  })
})
