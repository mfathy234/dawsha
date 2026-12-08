import { chmod, lstat, mkdtemp, readFile, readlink, rm, stat, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { readSnapshot, saveAtomically } from '../../src/main/mcpFiles'

let dir = ''
beforeEach(async () => {
  dir = await mkdtemp(join(tmpdir(), 'dawsha-mcpfiles-'))
})
afterEach(async () => {
  await rm(dir, { recursive: true, force: true })
})

const posix = process.platform !== 'win32'

describe('saveAtomically', () => {
  it('writes the text and keeps a backup', async () => {
    const file = join(dir, 'a.json')
    await writeFile(file, 'old')
    const before = (await readSnapshot(file))!
    expect(await saveAtomically(file, 'new', before)).toEqual({ ok: true })
    expect(await readFile(file, 'utf8')).toBe('new')
    expect(await readFile(`${file}.dawsha-bak`, 'utf8')).toBe('old')
  })

  it.skipIf(!posix)('keeps the file mode, even a private one', async () => {
    const file = join(dir, 'secret.json')
    await writeFile(file, 'old')
    await chmod(file, 0o600)
    const before = (await readSnapshot(file))!
    await saveAtomically(file, 'new', before)
    expect((await stat(file)).mode & 0o777).toBe(0o600)
  })

  it.skipIf(!posix)('writes through a symlink and leaves the link in place', async () => {
    const real = join(dir, 'real.toml')
    const link = join(dir, 'link.toml')
    await writeFile(real, 'old')
    await symlink(real, link)
    const before = (await readSnapshot(link))!
    expect(await saveAtomically(link, 'new', before)).toEqual({ ok: true })
    expect((await lstat(link)).isSymbolicLink()).toBe(true)
    expect(await readlink(link)).toBe(real)
    expect(await readFile(real, 'utf8')).toBe('new')
    expect(await readFile(`${real}.dawsha-bak`, 'utf8')).toBe('old')
  })

  it('refuses when the file changed since it was read', async () => {
    const file = join(dir, 'b.json')
    await writeFile(file, 'old')
    const before = (await readSnapshot(file))!
    await writeFile(file, 'changed by an agent')
    const result = await saveAtomically(file, 'new', before)
    expect(result.ok).toBe(false)
    expect(await readFile(file, 'utf8')).toBe('changed by an agent')
  })
})
