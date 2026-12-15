import { afterEach, describe, expect, it } from 'vitest'
import { createHash } from 'node:crypto'
import { access, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { gzipSync } from 'node:zlib'
import { extractArchive, entryTarget } from '../../src/main/toolchain/archive'
import { downloadVerified, type Fetcher } from '../../src/main/toolchain/download'
import { createToolchain } from '../../src/main/toolchain'
import { artifactFor, TOOLS } from '../../src/main/toolchain/manifest'
import type { DebugEvent } from '../../src/shared/debug'

const dirs: string[] = []
const temp = async (): Promise<string> => { const dir = await mkdtemp(join(tmpdir(), 'dawsha-tc-')); dirs.push(dir); return dir }
afterEach(async () => { await Promise.all(dirs.splice(0).map((dir) => rm(dir, { recursive: true, force: true }))) })

const FIXTURE = resolve(__dirname, '..', 'fixtures', 'fakeToolchain', 'sharpdbg-fake.zip')
const exists = (path: string): Promise<boolean> => access(path).then(() => true, () => false)

function tar(files: Record<string, string>): Buffer {
  const blocks: Buffer[] = []
  for (const [name, body] of Object.entries(files)) {
    const header = Buffer.alloc(512)
    header.write(name, 0)
    header.write('0000755\0', 100)
    header.write(body.length.toString(8).padStart(11, '0') + '\0', 124)
    header.write('0', 156)
    blocks.push(header, Buffer.from(body), Buffer.alloc((512 - (body.length % 512)) % 512))
  }
  blocks.push(Buffer.alloc(1024))
  return gzipSync(Buffer.concat(blocks))
}

describe('archives', () => {
  it('unpacks a zip below its root and a tar.gz with its modes', async () => {
    const out = await temp()
    expect(await extractArchive(FIXTURE, out, { kind: 'zip', root: 'tools/net10.0/any/' })).toBe(2)
    expect(await readFile(join(out, 'SharpDbg.Cli.dll'), 'utf8')).toBe('fake')
    const tgz = join(await temp(), 'a.tgz')
    await writeFile(tgz, tar({ 'js-debug/src/dapDebugServer.js': 'x', 'other/skip.txt': 'y' }))
    const out2 = await temp()
    expect(await extractArchive(tgz, out2, { kind: 'tgz', root: 'js-debug/' })).toBe(1)
    expect(await readFile(join(out2, 'src', 'dapDebugServer.js'), 'utf8')).toBe('x')
  })
  it('never writes outside the destination', () => {
    const dest = resolve('dest')
    expect(entryTarget(dest, '../evil.txt', '')).toBeNull()
    expect(entryTarget(dest, 'a/../../evil.txt', '')).toBeNull()
    expect(entryTarget(dest, 'C:/evil.txt', '')).toBeNull()
    expect(entryTarget(dest, 'a/b.txt', '')).toBe(resolve(dest, 'a', 'b.txt'))
  })
})

describe('pinned downloads', () => {
  const bytes = Buffer.from('payload')
  const artifact = { url: 'https://example.test/a.zip', sha256: createHash('sha256').update(bytes).digest('hex'), size: bytes.length, kind: 'zip' as const, root: '' }
  const serve = (data: Buffer): Fetcher => async () => ({ status: 200, size: data.length, chunks: (async function* () { yield data })() })

  it('keeps a file whose size and SHA-256 match', async () => {
    const file = join(await temp(), 'a.zip')
    await downloadVerified(artifact, file, { fetcher: serve(bytes), signal: new AbortController().signal, onProgress: () => undefined })
    expect(await readFile(file)).toEqual(bytes)
  })
  it('rejects and deletes a file that was changed', async () => {
    const file = join(await temp(), 'a.zip')
    await expect(downloadVerified(artifact, file, { fetcher: serve(Buffer.from('paylaod')), signal: new AbortController().signal, onProgress: () => undefined })).rejects.toThrow(/checksum/)
    expect(await exists(file)).toBe(false)
  })
  it('pins every tool to a checksum', () => {
    for (const spec of Object.values(TOOLS)) for (const artifact of Object.values(spec.artifacts)) expect(artifact.sha256).toMatch(/^[0-9a-f]{64}$/)
    expect(TOOLS.sharpdbg.artifacts.any.url).toContain('sharpdbg.cli.0.1.17')
    expect(JSON.stringify(TOOLS)).not.toMatch(/vsdbg|vsdbg\.exe/i)
    expect(artifactFor(TOOLS.netcoredbg, 'darwin-x64')).toBeNull()
  })
})

describe('toolchain service', () => {
  const setup = async (fetcher?: Fetcher) => {
    const dir = await temp()
    const events: DebugEvent[] = []
    const toolchain = createToolchain({ dir, emit: (event) => events.push(event), fakeMissing: FIXTURE, fetcher })
    return { dir, events, toolchain }
  }

  it('reports the fake .NET debugger as missing, installs it through the checked path and then finds it', async () => {
    const { toolchain, events } = await setup()
    const before = await toolchain.status('sharpdbg')
    expect(before).toMatchObject({ installed: false, sizeBytes: 328, platformSupported: true })
    await toolchain.install('sharpdbg')
    expect((await toolchain.status('sharpdbg')).installed).toBe(true)
    const place = await toolchain.location('sharpdbg')
    expect(place && (await exists(place.entry))).toBe(true)
    expect(events.some((event) => event.type === 'toolchain' && event.state === 'installed')).toBe(true)
  })
  it('extracts nothing when the download does not match its checksum', async () => {
    const tampered = Buffer.from('not the pinned archive')
    const { toolchain, dir } = await setup(async () => ({ status: 200, size: tampered.length, chunks: (async function* () { yield tampered })() }))
    await expect(toolchain.install('sharpdbg')).rejects.toThrow(/checksum/)
    expect((await toolchain.status('sharpdbg')).installed).toBe(false)
    expect(await exists(join(dir, 'sharpdbg', '0.0.0-test'))).toBe(false)
    expect(await exists(join(dir, 'sharpdbg', '0.0.0-test.partial'))).toBe(false)
  })
  it('cancels a download and leaves no partial files', async () => {
    const { toolchain, dir, events } = await setup(async (_url, signal) => ({
      status: 200, size: 328,
      chunks: (async function* () { yield Buffer.alloc(10); await new Promise((_, reject) => signal.addEventListener('abort', () => reject(new Error('aborted')))) })()
    }))
    const running = toolchain.install('sharpdbg')
    await new Promise((resolve) => setTimeout(resolve, 20))
    toolchain.cancel('sharpdbg')
    await expect(running).rejects.toThrow(/Cancelled/)
    expect(await exists(join(dir, 'sharpdbg', '0.0.0-test.download'))).toBe(false)
    expect(events.at(-1)).toMatchObject({ type: 'toolchain', state: 'failed' })
  })
  it('prefers SharpDbg with a .NET 10 runtime and netcoredbg without one', async () => {
    const dir = await temp()
    const make = (runtimes: number[]) => createToolchain({ dir, emit: () => undefined, platform: 'win32', arch: 'x64', dotnetRuntimes: async () => runtimes })
    expect(await make([8, 10]).dotnetDebugger()).toBe('sharpdbg')
    expect(await make([8]).dotnetDebugger()).toBe('netcoredbg')
  })
})
