import { spawn, execFile, type ChildProcess } from 'node:child_process'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { afterAll, describe, expect, it } from 'vitest'
import { realBackend } from '../../src/main/profiler/backend'
import { ProfilerService } from '../../src/main/profiler/service'

const real = process.env.DAWSHA_REAL_PROFILER === '1'
const exec = promisify(execFile)
const wait = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms))

describe.skipIf(!real)('the real .NET tools (DAWSHA_REAL_PROFILER=1; DAWSHA_PROFILER_TOOLS may name a folder of the tools)', () => {
  let app: ChildProcess | null = null
  afterAll(() => { app?.kill() })

  it('profiles, counts and diffs the heap of a running console app', async () => {
    const detected = await realBackend.detect()
    if (!detected.dotnet || !Object.values(detected.tools).every(Boolean)) {
      console.warn('skipped: dotnet or one of dotnet-trace, dotnet-counters, dotnet-gcdump is missing', detected)
      return
    }
    const dir = mkdtempSync(join(tmpdir(), 'dawsha-real-profiler-'))
    await exec('dotnet', ['new', 'console', '-o', dir, '--no-restore', '--force'], { timeout: 120000 })
    writeFileSync(join(dir, 'Program.cs'), 'var keep = new List<byte[]>(); long n = 0;\nwhile (true) { keep.Add(new byte[2000]); if (keep.Count > 4000) keep.Clear(); for (int i = 0; i < 200000; i++) n += i % 7; Thread.Sleep(5); }\n')
    await exec('dotnet', ['build', dir, '-c', 'Release', '-o', join(dir, 'out')], { timeout: 240000 })
    app = spawn('dotnet', [join(dir, 'out', `${dir.split(/[\\/]/).pop()}.dll`)], { windowsHide: true, stdio: 'ignore' })
    await wait(2000)
    const service = new ProfilerService(realBackend, join(dir, 'profiler'))
    const pid = app.pid as number

    expect((await service.countersStart(pid)).ok).toBe(true)
    await wait(7000)
    const counters = await service.countersRead(0)
    await service.countersStop()
    expect(counters.samples.length).toBeGreaterThan(0)
    expect(counters.samples.some((sample) => sample.memory !== undefined && sample.memory > 0)).toBe(true)

    expect((await service.recordStart(pid, 'console')).ok).toBe(true)
    await wait(4000)
    const trace = await service.recordStop()
    expect(trace.ok).toBe(true)
    if (trace.ok) {
      expect(trace.flame.totalMs).toBeGreaterThan(0)
      expect(trace.flame.rows.length).toBeGreaterThan(2)
    }

    const first = await service.heapTake(pid, 'console')
    await wait(1500)
    const second = await service.heapTake(pid, 'console')
    expect(first.ok && second.ok).toBe(true)
    if (first.ok && second.ok) {
      const diff = await service.heapDiff(first.snapshot.id, second.snapshot.id)
      expect(diff.ok).toBe(true)
      expect(first.snapshot.megabytes).toBeGreaterThan(0)
    }
  }, 600000)
})
