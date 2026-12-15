import { join } from 'node:path'
import type { Cipher } from './accounts/vault'
import { DataFile } from './dataFile'
import type { SavedKeyData, SavedKeyInfo, SavedKeyResult } from '../shared/cryptoTool'
import { algById } from '../shared/cryptoTool'

interface Entry {
  name: string
  alg: string
  blob: string
}

interface Index {
  version: 1
  keys: Entry[]
}

const MAX_KEYS = 200
const MAX_NAME = 44

/** Saved keys: one file of its own under the user data folder, every secret sealed with the system keystore. */
export class SavedKeys {
  private readonly file: DataFile<Index>

  constructor(userData: string, private readonly cipher: Cipher) {
    this.file = new DataFile<Index>(join(userData, 'crypto-keys.json'), () => ({ version: 1, keys: [] }))
  }

  async list(): Promise<SavedKeyInfo[]> {
    const index = await this.file.read()
    return index.keys.map(({ name, alg }) => ({ name, alg }))
  }

  async load(name: string): Promise<(SavedKeyData & { alg: string }) | null> {
    const entry = (await this.file.read()).keys.find((item) => item.name === name)
    if (!entry || !this.cipher.available()) return null
    try {
      return { ...(JSON.parse(this.cipher.decrypt(Buffer.from(entry.blob, 'base64'))) as SavedKeyData), alg: entry.alg }
    } catch {
      return null
    }
  }

  async save(name: string, alg: string, data: SavedKeyData): Promise<SavedKeyResult> {
    const clean = name.trim()
    if (!clean) return { ok: false, error: 'Give the key a name.' }
    if (clean.length > MAX_NAME) return { ok: false, error: `Use ${MAX_NAME} characters or fewer.` }
    if (!algById(alg)) return { ok: false, error: 'Choose an algorithm first.' }
    if (!this.cipher.available()) return { ok: false, error: "This computer's keystore isn't available, so the key can't be saved." }
    const index = await this.file.read()
    if (index.keys.some((item) => item.name.toLowerCase() === clean.toLowerCase())) return { ok: false, error: 'Use a unique name.' }
    if (index.keys.length >= MAX_KEYS) return { ok: false, error: 'Delete a saved key before adding another.' }
    const blob = this.cipher.encrypt(JSON.stringify(data)).toString('base64')
    await this.file.set({ version: 1, keys: [...index.keys, { name: clean, alg, blob }] })
    return { ok: true }
  }

  async remove(name: string): Promise<void> {
    const index = await this.file.read()
    await this.file.set({ version: 1, keys: index.keys.filter((item) => item.name !== name) })
  }

  flush(): Promise<void> {
    return this.file.flush()
  }
}
