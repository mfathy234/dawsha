import { expect, it, vi } from 'vitest'
import { readContainerLog } from '../../src/main/serviceResources'
import { suggestLog } from '../../src/main/serviceLogFiles'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { mkdtemp, mkdir, writeFile, rm, utimes } from 'node:fs/promises'

it('reads a bounded Docker tail for a local ID and rejects option injection', async () => {
  const run = vi.fn(async (_file: string, _args: string[]) => 'first\nerror\n')
  for (const id of ['--help', 'foo', 'abcdef123456\n', null]) expect((await readContainerLog(id, run)).error).toBeTruthy()
  expect(run).not.toHaveBeenCalled()
  expect((await readContainerLog('abcdef123456', run)).output).toContain('error')
  expect(run.mock.calls[0][1]).toEqual(['--host',expect.stringMatching(/^(npipe|unix):/),'logs','--timestamps','--tail','250','abcdef123456'])
  expect(JSON.stringify(await readContainerLog('abcdef123456', async () => { throw Error('private') }))).not.toContain('private')
})

it('suggests the newest local log next to a .NET build without reading its contents', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'services app-'))
  try {
    const output = join(dir, 'bin', 'Debug', 'net10.0')
    await mkdir(output, { recursive: true })
    await mkdir(join(dir, 'logs'))
    const recent = join(dir, 'logs', 'log-20261215.txt')
    const previous = join(dir, 'logs', 'log-20261214.txt')
    await writeFile(previous, 'older')
    await utimes(previous, 1, 1)
    await writeFile(recent, 'latest')
    await writeFile(join(dir,'logs','secret.json'), '{}')
    expect(await suggestLog('"' + join(output, 'Site.exe') + '" --urls http://localhost:2007')).toBe(recent)
    expect(await suggestLog('dotnet "' + join(output,'Site.dll') + '"')).toBe(recent)
    expect(await suggestLog('node app.js')).toBeUndefined()
  } finally { await rm(dir, { recursive: true, force: true }) }
})
