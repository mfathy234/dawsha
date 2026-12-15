import { createHash } from 'node:crypto'
import { mkdir, readFile, realpath, rename, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'

export const TRUST_DEBOUNCE_MS = 2000
const MAX_ENTRIES = 2000

export interface TrustedFields {
  command: string
  args: string
  cwd: string
  env: Record<string, string>
}

/** One hash over exactly what a run would execute; key order of the environment does not matter. */
export function configHash(config: TrustedFields): string {
  const env = Object.keys(config.env).sort().map((key) => [key, config.env[key]])
  return createHash('sha256').update(JSON.stringify([config.command, config.args, config.cwd, env])).digest('hex')
}

/** Hashes of the committed run configurations the user has approved, per project, in their own file under userData. */
export class TrustStore {
  private entries: Record<string, string> | undefined
  private timer: ReturnType<typeof setTimeout> | undefined
  private writing: Promise<void> = Promise.resolve()
  private dirty = false
  constructor(private readonly file: string, private readonly delayMs = TRUST_DEBOUNCE_MS) {}

  private async load(): Promise<Record<string, string>> {
    if (this.entries) return this.entries
    const loaded: Record<string, string> = {}
    try {
      const parsed = JSON.parse(await readFile(this.file, 'utf8')) as { trusted?: Record<string, unknown> }
      for (const [key, value] of Object.entries(parsed.trusted ?? {}).slice(0, MAX_ENTRIES)) if (typeof value === 'string' && /^[0-9a-f]{64}$/.test(value)) loaded[key] = value
    } catch { /* first run or unreadable: nothing is trusted */ }
    this.entries ??= loaded
    return this.entries
  }

  private async key(folder: string, id: string): Promise<string> {
    const real = await realpath(folder).catch(() => folder)
    return `${process.platform === 'win32' ? real.toLowerCase() : real}\0${id}`
  }

  async get(folder: string, id: string): Promise<string | undefined> {
    return (await this.load())[await this.key(folder, id)]
  }

  async set(folder: string, id: string, hash: string): Promise<void> {
    const entries = await this.load()
    entries[await this.key(folder, id)] = hash
    this.dirty = true
    clearTimeout(this.timer)
    this.timer = setTimeout(() => void this.flush(), this.delayMs)
    this.timer.unref?.()
  }

  flush(): Promise<void> {
    clearTimeout(this.timer)
    this.timer = undefined
    const entries = this.entries
    if (!entries || !this.dirty) return this.writing
    this.dirty = false
    const text = JSON.stringify({ trusted: entries })
    this.writing = this.writing.then(async () => {
      try {
        await mkdir(dirname(this.file), { recursive: true })
        const temp = `${this.file}.tmp`
        await writeFile(temp, text, 'utf8')
        await rename(temp, this.file)
      } catch { /* the next change writes again */ }
    })
    return this.writing
  }
}
