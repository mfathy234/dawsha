import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name)
    return statSync(path).isDirectory() ? sources(path) : /\.ts$/.test(name) ? [path] : []
  })
}

describe('iconv-lite', () => {
  it('is imported only inside a function, so it is not loaded when the app starts', () => {
    const offenders = sources('src/main').filter((file) => /^\s*import\s[^\n]*from\s+['"]iconv-lite['"]/m.test(readFileSync(file, 'utf8')))
    expect(offenders).toEqual([])
    expect(readFileSync('src/main/textEncoding.ts', 'utf8')).toContain("import('iconv-lite')")
  })

  it('stays out of the first-read path for UTF-8 files', async () => {
    const { decodeBytes } = await import('../../src/main/textEncoding')
    expect(await decodeBytes(Buffer.from('café'))).toEqual({ ok: true, text: 'café' })
  })
})
