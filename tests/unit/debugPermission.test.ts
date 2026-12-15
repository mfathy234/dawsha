import { describe, expect, it } from 'vitest'
import { mkdtemp, rm, readFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { createHash } from 'node:crypto'
import { explainDebugError } from '../../src/main/debug/permissionErrors'
import { clearQuarantine } from '../../src/main/toolchain/quarantine'
import { installArtifact } from '../../src/main/toolchain/download'

describe('debugger permission errors', () => {
  it.each(['EPERM: operation not permitted, attach', 'Could not attach: task_for_pid failed', 'The debugger needs the com.apple.security.get-task-allow entitlement', 'code signature invalid', 'taskgated refused', 'ptrace: Permission denied', 'Operation not permitted'])('explains %s on macOS', (message) => {
    const text = explainDebugError(message, 'darwin')
    expect(text).toContain('Developer Tools')
    expect(text).not.toContain('task_for_pid')
  })

  it('names ptrace_scope on Linux and leaves other errors alone', () => {
    expect(explainDebugError('ptrace: Permission denied', 'linux')).toContain('ptrace_scope')
    expect(explainDebugError('The program crashed on start', 'darwin')).toBe('The program crashed on start')
  })
})

describe('quarantine', () => {
  it('runs xattr only on macOS', async () => {
    const calls: string[][] = []
    await clearQuarantine('/tmp/x', 'win32', async (_f, args) => { calls.push(args) })
    await clearQuarantine('/tmp/x', 'linux', async (_f, args) => { calls.push(args) })
    expect(calls).toEqual([])
    await clearQuarantine('/tmp/x', 'darwin', async (file, args) => { calls.push([file, ...args]) })
    expect(calls).toEqual([['/usr/bin/xattr', '-dr', 'com.apple.quarantine', '/tmp/x']])
  })

  it('clears after the checksum passes and never when it fails', async () => {
    const dir = await mkdtemp(join(tmpdir(), 'dawsha-q-'))
    try {
      const body = await readFile(resolve(__dirname, '..', 'fixtures', 'fakeToolchain', 'sharpdbg-fake.zip'))
      const seen: string[] = []
      const artifact = { url: 'https://example.test/a.zip', sha256: createHash('sha256').update(body).digest('hex'), size: body.length, kind: 'zip' as const, root: '' }
      const fetcher = async () => ({ status: 200, size: body.length, chunks: (async function* () { yield body })() })
      const options = { fetcher, signal: new AbortController().signal, platform: 'darwin' as const, xattr: async (_file: string, args: string[]) => { seen.push(args[2]) }, onProgress: () => undefined }
      await expect(installArtifact({ ...artifact, sha256: 'a'.repeat(64) }, join(dir, 'bad'), options)).rejects.toThrow(/checksum/)
      expect(seen).toEqual([])
      await installArtifact(artifact, join(dir, 'ok'), options)
      expect(seen).toHaveLength(1)
      expect(seen[0]).toContain('ok')
    } finally { await rm(dir, { recursive: true, force: true }) }
  })
})
