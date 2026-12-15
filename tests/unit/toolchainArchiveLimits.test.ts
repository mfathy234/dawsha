import { afterEach, describe, expect, it } from 'vitest'
import { access, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { deflateRawSync, gzipSync } from 'node:zlib'
import { extractArchive } from '../../src/main/toolchain/archive'

const dirs: string[] = []
const temp = async (): Promise<string> => { const dir = await mkdtemp(join(tmpdir(), 'dawsha-arch-')); dirs.push(dir); return dir }
afterEach(async () => { await Promise.all(dirs.splice(0).map((dir) => rm(dir, { recursive: true, force: true }))) })
const exists = (path: string): Promise<boolean> => access(path).then(() => true, () => false)

function zip(files: Record<string, Buffer>, lie?: number): Buffer {
  const locals: Buffer[] = []
  const centrals: Buffer[] = []
  let offset = 0
  for (const [name, body] of Object.entries(files)) {
    const packed = deflateRawSync(body)
    const nameBytes = Buffer.from(name)
    const local = Buffer.alloc(30)
    local.writeUInt32LE(0x04034b50, 0)
    local.writeUInt16LE(8, 8)
    local.writeUInt32LE(packed.length, 18)
    local.writeUInt32LE(lie ?? body.length, 22)
    local.writeUInt16LE(nameBytes.length, 26)
    const central = Buffer.alloc(46)
    central.writeUInt32LE(0x02014b50, 0)
    central.writeUInt16LE(8, 10)
    central.writeUInt32LE(packed.length, 20)
    central.writeUInt32LE(lie ?? body.length, 24)
    central.writeUInt16LE(nameBytes.length, 28)
    central.writeUInt32LE(offset, 42)
    locals.push(local, nameBytes, packed)
    centrals.push(central, nameBytes)
    offset += 30 + nameBytes.length + packed.length
  }
  const directory = Buffer.concat(centrals)
  const end = Buffer.alloc(22)
  end.writeUInt32LE(0x06054b50, 0)
  end.writeUInt16LE(Object.keys(files).length, 10)
  end.writeUInt32LE(directory.length, 12)
  end.writeUInt32LE(offset, 16)
  return Buffer.concat([...locals, directory, end])
}

function tar(files: Record<string, Buffer>): Buffer {
  const blocks: Buffer[] = []
  for (const [name, body] of Object.entries(files)) {
    const header = Buffer.alloc(512)
    header.write(name, 0)
    header.write('0000644\0', 100)
    header.write(body.length.toString(8).padStart(11, '0') + '\0', 124)
    header.write('0', 156)
    blocks.push(header, body, Buffer.alloc((512 - (body.length % 512)) % 512))
  }
  blocks.push(Buffer.alloc(1024))
  return gzipSync(Buffer.concat(blocks))
}

describe('archive size limits', () => {
  it('stops a zip whose inflated size passes the limit, even when the header understates it', async () => {
    const out = await temp()
    const file = join(out, 'a.zip')
    await writeFile(file, zip({ 'r/small.txt': Buffer.from('ok'), 'r/big.bin': Buffer.alloc(64 * 1024, 7) }, 4))
    const dest = join(out, 'x')
    await expect(extractArchive(file, dest, { kind: 'zip', root: 'r/', maxTotal: 1024 })).rejects.toThrow('larger than expected')
    expect(await exists(join(dest, 'big.bin'))).toBe(false)
  })

  it('rejects a zip file over the per-file limit and one over the total from several files', async () => {
    const out = await temp()
    const one = join(out, 'one.zip')
    await writeFile(one, zip({ 'r/a.bin': Buffer.alloc(2000, 1) }))
    await expect(extractArchive(one, join(out, 'x1'), { kind: 'zip', root: 'r/', maxEntry: 1000 })).rejects.toThrow('larger than expected')
    const many = join(out, 'many.zip')
    await writeFile(many, zip({ 'r/a.bin': Buffer.alloc(600, 1), 'r/b.bin': Buffer.alloc(600, 2) }))
    await expect(extractArchive(many, join(out, 'x2'), { kind: 'zip', root: 'r/', maxTotal: 1000 })).rejects.toThrow('larger than expected')
  })

  it('stops a tar.gz as soon as the inflated stream passes the limit', async () => {
    const out = await temp()
    const file = join(out, 'a.tgz')
    await writeFile(file, tar({ 'r/small.txt': Buffer.from('ok'), 'r/big.bin': Buffer.alloc(256 * 1024, 7) }))
    const dest = join(out, 'x')
    await expect(extractArchive(file, dest, { kind: 'tgz', root: 'r/', maxTotal: 8 * 1024 })).rejects.toThrow('larger than expected')
    expect(await exists(join(dest, 'big.bin'))).toBe(false)
  })

  it('rejects a tar entry whose header declares more than the per-file limit before reading it', async () => {
    const out = await temp()
    const file = join(out, 'a.tgz')
    await writeFile(file, tar({ 'r/big.bin': Buffer.alloc(5000, 7) }))
    await expect(extractArchive(file, join(out, 'x'), { kind: 'tgz', root: 'r/', maxEntry: 1000 })).rejects.toThrow('larger than expected')
  })

  it('still unpacks archives within the limits', async () => {
    const out = await temp()
    const zipFile = join(out, 'a.zip')
    await writeFile(zipFile, zip({ 'r/a.txt': Buffer.from('hello'), 'other/b.txt': Buffer.from('skip') }))
    expect(await extractArchive(zipFile, join(out, 'z'), { kind: 'zip', root: 'r/' })).toBe(1)
    expect(await readFile(join(out, 'z', 'a.txt'), 'utf8')).toBe('hello')
    const tarFile = join(out, 'a.tgz')
    await writeFile(tarFile, tar({ 'r/a.txt': Buffer.from('hello'), 'r/n/c.txt': Buffer.alloc(1500, 65) }))
    expect(await extractArchive(tarFile, join(out, 't'), { kind: 'tgz', root: 'r/' })).toBe(2)
    expect((await readFile(join(out, 't', 'n', 'c.txt'), 'utf8')).length).toBe(1500)
  })
})
