import { createHash, randomUUID } from 'node:crypto'
import { mkdir, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { ProviderKind } from '../../shared/devops'
import type { secretCipher } from '../secretCipher'

export class DevopsTokens {
  constructor(private readonly folder: string, private readonly cipher: typeof secretCipher) {}

  private path(kind: ProviderKind, host: string): string {
    const key = createHash('sha256').update(`${kind}:${host}`).digest('hex')
    return join(this.folder, key)
  }

  async get(kind: ProviderKind, host: string): Promise<string | undefined> {
    try {
      return this.cipher.decryptString(await readFile(this.path(kind, host)))
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === 'ENOENT') return undefined
      throw new Error('The saved DevOps token could not be read.')
    }
  }

  async set(kind: ProviderKind, host: string, token: string): Promise<void> {
    const encrypted = this.cipher.encryptString(token)
    await mkdir(this.folder, { recursive: true })
    const path = this.path(kind, host)
    const temp = `${path}.${randomUUID()}.tmp`
    try {
      await writeFile(temp, encrypted, { mode: 0o600 })
      await rename(temp, path)
    } finally {
      await rm(temp, { force: true })
    }
  }

  async remove(kind: ProviderKind, host: string): Promise<void> {
    await rm(this.path(kind, host), { force: true })
  }
}
