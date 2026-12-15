import { link, mkdtemp, rename, rm, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createServiceLogFiles } from '../../src/main/serviceLogFiles'

describe('user-selected service logs', () => {
  let dir: string
  let path: string
  beforeEach(async () => {
    dir = await mkdtemp(join(tmpdir(), 'dawsha-log-'))
    path = join(dir, 'ERRORLOG')
    await writeFile(path, '\ufeff2026 SQL Server بدء\n', 'utf16le')
  })
  afterEach(async () => { await rm(dir, { recursive: true, force: true }) })

  it('reads extensionless SQL logs only by a window-scoped opaque token', async () => {
    const files = createServiceLogFiles()
    const selected = (await files.select(1, path))!
    expect(selected).toEqual({ name: 'ERRORLOG', id: expect.any(String) })
    expect(JSON.stringify(selected)).not.toContain(dir)
    expect(await files.read(1, selected.id)).toEqual({ output: '2026 SQL Server بدء\n' })
    for (const result of [await files.read(2, selected.id), await files.read(1, path)]) {
      expect(result.output).toBe('')
      expect(result.error).toBeTruthy()
      expect(result.error).not.toContain(dir)
    }
  })

  it('only the selecting window can revoke access', async () => {
    const files = createServiceLogFiles()
    const { id } = (await files.select(1, path))!
    files.release(2, id)
    expect((await files.read(1, id)).output).toContain('SQL Server')
    files.release(1, id)
    expect((await files.read(1, id)).output).toBe('')
  })

  it('reads at most 128 KiB, follows replacement, and refuses links', async () => {
    const files = createServiceLogFiles()
    const { id } = (await files.select(1, path))!
    await rename(path, path + '.1')
    expect((await files.read(1, id)).error).toBeTruthy()
    const tail = 'x'.repeat(128 * 1024 - 3) + 'end'
    await writeFile(path, 'private' + tail)
    expect((await files.read(1, id)).output).toBe(tail)
    await rm(path)
    await link(path + '.1', path)
    expect((await files.read(1, id)).output).toBe('')
    await rm(path)
    await symlink(dir, path, 'junction')
    expect((await files.read(1, id)).error).toBeTruthy()
    expect(await files.select(1, path)).toBeNull()
    expect(await files.select(1, dir)).toBeNull()
  })

  it('drops a partial character at the start of a truncated tail', async () => {
    const files = createServiceLogFiles()
    const { id } = (await files.select(1, path))!
    for (const encoding of ['utf8', 'utf16le'] as const) {
      const text = 'a'.repeat((encoding === 'utf8' ? 128 : 64) * 1024 - 1)
      await writeFile(path, '\ufeff😀' + text, encoding)
      expect((await files.read(1, id)).output === text).toBe(true)
    }
  })

  it('evicts old selections and detects BOM-less UTF-16LE', async () => {
    const files = createServiceLogFiles()
    await writeFile(path, '2026 SQL server ready', 'utf16le')
    const first = (await files.select(1, path))!
    expect((await files.read(1, first.id)).output).toBe('2026 SQL server ready')
    for (let i = 0; i < 32; i++) await files.select(1, path)
    expect((await files.read(1, first.id)).error).toBeTruthy()
  })
})
