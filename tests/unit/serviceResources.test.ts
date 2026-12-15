import { mkdir, mkdtemp, rm, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it, vi } from 'vitest'
import { readServiceResources } from '../../src/main/serviceResources'

describe('service resources', () => {
  it('reads only root dotenv key names and skips links and nested files', async () => {
    const root = await mkdtemp(join(tmpdir(), 'dawsha-env-'))
    try {
      await mkdir(join(root, '.env.folder'))
      await writeFile(join(root, '.env.folder', '.env'), 'PRIVATE=hidden')
      await symlink(join(root, '.env.folder'), join(root, '.env.link'), 'junction')
      await writeFile(join(root, '.env'), 'export API_TOKEN="abc\nSECRET=value"\nPORT=9000\nPORT=9001')
      await writeFile(join(root, '.env.local'), 'DB_PASSWORD=`password\nSECRET=value\n`')
      if (process.platform !== 'win32') await symlink(join(root, '.env'), join(root, '.env.copy'))
      const result = await readServiceResources(root, async () => '')
      expect(result.environments).toEqual([{ file: '.env', keys: ['API_TOKEN', 'PORT'] }, { file: '.env.local', keys: ['DB_PASSWORD'] }])
      expect(result.envError).toBeUndefined()
    } finally {
      await rm(root, { recursive: true, force: true })
    }
  })

  it('pins Docker to a local socket and returns only display fields and process metrics', async () => {
    const run = vi.fn(async (file: string, _args: string[]) => file.endsWith('docker') || file.endsWith('docker.exe')
      ? 'ab12\tworker\timage\tup\t8080/tcp\nbad'
      : '  42  2048  1.5\n0 33 4\n42 bad 9')
    const result = await readServiceResources(null, run)
    expect(result.environments).toEqual([])
    expect(result.envError).toBeTruthy()
    expect(result.containers).toEqual([{ id: 'ab12', name: 'worker', image: 'image', state: 'up', ports: '8080/tcp' }])
    expect(result.processes).toEqual([{ pid: 42, memoryMB: 2, cpu: 1.5 }])
    expect(run.mock.calls.find(([file]) => file.includes('docker'))?.[1]).toEqual([
      '--host', expect.stringMatching(/^(unix:\/\/\/|npipe:\/\/\/\/\.\/pipe\/)/), 'ps', '--format', expect.any(String)
    ])
  })

  it('keeps failures independent and never sends command errors to the renderer', async () => {
    const result = await readServiceResources(null, async () => { throw new Error('private-path') })
    expect(result.dockerError).toBeTruthy()
    expect(result.processes).toEqual([])
    expect(JSON.stringify(result)).not.toContain('private-path')
  })
})
