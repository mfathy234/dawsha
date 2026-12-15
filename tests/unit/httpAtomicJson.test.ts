import { afterEach, expect, it } from 'vitest'
import { mkdtemp, readFile, readdir, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { atomicJson } from '../../src/main/http/files'

const dirs: string[] = []
afterEach(async () => { await Promise.all(dirs.splice(0).map(dir => rm(dir, { recursive: true, force: true }))) })

it('many writes to one file at once all succeed, the last one wins and no temporary file is left', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'dawsha-atomic-')); dirs.push(dir)
  const file = join(dir, 'current.json')
  await Promise.all(Array.from({ length: 40 }, (_, index) => atomicJson(file, { index })))
  expect(JSON.parse(await readFile(file, 'utf8'))).toEqual({ index: 39 })
  expect((await readdir(dir)).filter(name => name.endsWith('.tmp'))).toEqual([])
})

it('a failed write does not block the next write to the same file', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'dawsha-atomic-')); dirs.push(dir)
  const file = join(dir, 'current.json')
  const circular: Record<string, unknown> = {}; circular.self = circular
  await expect(atomicJson(file, circular)).rejects.toThrow()
  await atomicJson(file, { ok: true })
  expect(JSON.parse(await readFile(file, 'utf8'))).toEqual({ ok: true })
})
