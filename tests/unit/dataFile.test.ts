import { mkdtempSync, readFileSync, existsSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { DataFile } from '../../src/main/dataFile'

const dirs: string[] = []
const make = (delayMs = 20): { file: DataFile<string[]>; path: string } => {
  const dir = mkdtempSync(join(tmpdir(), 'dawsha-datafile-'))
  dirs.push(dir)
  const path = join(dir, 'nested', 'data.json')
  return { path, file: new DataFile<string[]>(path, { delayMs, encode: (value) => JSON.stringify(value), decode: (raw) => JSON.parse(raw.toString('utf8')) }) }
}

afterEach(() => { for (const dir of dirs.splice(0)) rmSync(dir, { recursive: true, force: true }) })

describe('DataFile', () => {
  it('returns null when nothing was saved yet', async () => {
    expect(await make().file.load()).toBeNull()
  })

  it('writes only the last of several quick saves, after the delay', async () => {
    const { file, path } = make()
    file.save(['a'])
    file.save(['a', 'b'])
    expect(existsSync(path)).toBe(false)
    await vi.waitFor(() => expect(existsSync(path)).toBe(true), { timeout: 5000 })
    await file.flush()
    expect(JSON.parse(readFileSync(path, 'utf8'))).toEqual(['a', 'b'])
    expect(existsSync(`${path}.tmp`)).toBe(false)
    expect(await file.load()).toEqual(['a', 'b'])
  })

  it('flush writes at once and flushSync covers a quit', async () => {
    const { file, path } = make(60_000)
    file.save(['x'])
    await file.flush()
    expect(JSON.parse(readFileSync(path, 'utf8'))).toEqual(['x'])
    file.save(['y'])
    file.flushSync()
    expect(JSON.parse(readFileSync(path, 'utf8'))).toEqual(['y'])
  })
})
