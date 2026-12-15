import { appendFile, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createContainerFollower, type Spawn } from '../../src/main/containerFollow'
import { completeLines, createServiceLogFiles } from '../../src/main/serviceLogFiles'

describe('log files are tailed from an offset', () => {
  let dir: string
  let path: string
  beforeEach(async () => {
    dir = await mkdtemp(join(tmpdir(), 'dawsha-tail-'))
    path = join(dir, 'app.log')
    await writeFile(path, 'one\ntwo\n')
  })
  afterEach(async () => { await rm(dir, { recursive: true, force: true }) })

  it('sends the tail once, then only the new bytes', async () => {
    const files = createServiceLogFiles()
    const { id } = (await files.select(1, path))!
    const first = await files.readNew(1, id, null)
    expect(first).toEqual({ output: 'one\ntwo\n', offset: 8, reset: true })
    expect(await files.readNew(1, id, first.offset)).toEqual({ output: '', offset: 8, reset: false })
    await appendFile(path, 'three\nfour\n')
    expect(await files.readNew(1, id, 8)).toEqual({ output: 'three\nfour\n', offset: 19, reset: false })
  })

  it('holds back a half-written line until its newline arrives', async () => {
    const files = createServiceLogFiles()
    const { id } = (await files.select(1, path))!
    await appendFile(path, 'partial')
    const held = await files.readNew(1, id, 8)
    expect(held).toEqual({ output: '', offset: 8, reset: false })
    await appendFile(path, ' line\n')
    expect(await files.readNew(1, id, 8)).toMatchObject({ output: 'partial line\n', offset: 21 })
  })

  it('starts over when the file shrank or the gap is larger than the tail window', async () => {
    const files = createServiceLogFiles()
    const { id } = (await files.select(1, path))!
    await writeFile(path, 'new\n')
    expect(await files.readNew(1, id, 8)).toEqual({ output: 'new\n', offset: 4, reset: true })
    await appendFile(path, 'x'.repeat(200 * 1024) + '\n')
    expect((await files.readNew(1, id, 4)).reset).toBe(true)
  })

  it('refuses a token from another window', async () => {
    const files = createServiceLogFiles()
    const { id } = (await files.select(1, path))!
    expect(await files.readNew(2, id, null)).toMatchObject({ output: '', error: expect.any(String) })
  })

  it('finds the last complete line in either encoding', () => {
    expect(completeLines(Buffer.from('a\nbc'), false)).toBe(2)
    expect(completeLines(Buffer.from('nothing'), false)).toBe(0)
    expect(completeLines(Buffer.from('a\nb', 'utf16le'), true)).toBe(4)
  })
})

describe('container log following', () => {
  function fakeSpawn() {
    const made: { id: string; emit(line: string): void; close(): void; killed: number }[] = []
    const spawn: Spawn = (id) => {
      let listener: (line: string) => void = () => undefined
      let closed: () => void = () => undefined
      const entry = { id, emit: (line: string) => listener(line), close: () => closed(), killed: 0 }
      made.push(entry)
      return { lines: (l) => { listener = l }, onClose: (l) => { closed = l }, kill: () => { entry.killed++ } }
    }
    return { spawn, made }
  }
  const id = 'a'.repeat(12)

  it('starts one child and returns only lines after the cursor', () => {
    const { spawn, made } = fakeSpawn()
    const follower = createContainerFollower(spawn)
    expect(follower.read(id, null)).toEqual({ output: '', cursor: 0, closed: false })
    made[0].emit('first')
    made[0].emit('second')
    expect(follower.read(id, 0)).toEqual({ output: 'first\nsecond', cursor: 2, closed: false })
    made[0].emit('third')
    expect(follower.read(id, 2)).toEqual({ output: 'third', cursor: 3, closed: false })
    expect(made).toHaveLength(1)
    follower.stop()
  })

  it('switches containers by killing the previous child, and stops on request', () => {
    const { spawn, made } = fakeSpawn()
    const follower = createContainerFollower(spawn)
    follower.read(id, null)
    follower.read('b'.repeat(12), null)
    expect(made[0].killed).toBe(1)
    follower.stop()
    expect(made[1].killed).toBe(1)
  })

  it('kills the child when nobody asks for 15 seconds', () => {
    vi.useFakeTimers()
    try {
      const { spawn, made } = fakeSpawn()
      const follower = createContainerFollower(spawn)
      follower.read(id, null)
      vi.advanceTimersByTime(14_000)
      expect(made[0].killed).toBe(0)
      vi.advanceTimersByTime(2000)
      expect(made[0].killed).toBe(1)
    } finally { vi.useRealTimers() }
  })

  it('reports an exit and rejects ids that are not containers', () => {
    const { spawn, made } = fakeSpawn()
    const follower = createContainerFollower(spawn)
    follower.read(id, null)
    made[0].close()
    expect(follower.read(id, 0).closed).toBe(true)
    expect(follower.read('../x', 0)).toMatchObject({ closed: true, error: expect.any(String) })
    follower.stop()
  })
})
