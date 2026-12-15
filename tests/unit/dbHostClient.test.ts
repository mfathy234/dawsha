import { describe, expect, it, vi } from 'vitest'
import { createHostClient, type HostProcess } from '../../src/main/db/hostClient'
import type { HostReply } from '../../src/main/db/protocol'

function fakeProcess(answer = true) {
  const state = { message: (_r: HostReply) => {}, exit: () => {}, killed: 0, sent: [] as { id: number; op: string }[] }
  const process: HostProcess = {
    postMessage: (m) => {
      const request = m as { id: number; op: string }
      state.sent.push(request)
      if (answer) queueMicrotask(() => state.message({ id: request.id, ok: true, data: null }))
    },
    onMessage: (l) => { state.message = l },
    onExit: (l) => { state.exit = l },
    kill: () => { state.killed++ }
  }
  return { process, state }
}

describe('createHostClient', () => {
  it('forks on the first call only and not before', async () => {
    const fork = vi.fn(() => fakeProcess().process)
    const host = createHostClient(fork)
    expect(fork).not.toHaveBeenCalled()
    expect(host.running).toBe(false)
    await host.call({ op: 'closeAll' })
    await host.call({ op: 'closeAll' })
    expect(fork).toHaveBeenCalledTimes(1)
    expect(host.running).toBe(true)
    host.dispose()
  })

  it('kills the process after five idle minutes and forks again on the next call', async () => {
    vi.useFakeTimers()
    try {
      const made: ReturnType<typeof fakeProcess>[] = []
      const host = createHostClient(() => { const p = fakeProcess(); made.push(p); return p.process }, 300_000)
      const first = host.call({ op: 'closeAll' })
      await vi.advanceTimersByTimeAsync(0)
      await first
      await vi.advanceTimersByTimeAsync(299_000)
      expect(made[0].state.killed).toBe(0)
      await vi.advanceTimersByTimeAsync(2000)
      expect(made[0].state.killed).toBe(1)
      expect(host.running).toBe(false)
      const second = host.call({ op: 'closeAll' })
      await vi.advanceTimersByTimeAsync(0)
      await second
      expect(made).toHaveLength(2)
      host.dispose()
    } finally { vi.useRealTimers() }
  })

  it('kills a request that outlives its time and says so', async () => {
    vi.useFakeTimers()
    try {
      const made = fakeProcess(false)
      const host = createHostClient(() => made.process, 1000, 5000)
      const reply = host.call({ op: 'closeAll' })
      await vi.advanceTimersByTimeAsync(5001)
      expect(await reply).toMatchObject({ ok: false, error: expect.stringContaining('longer than 30 seconds') })
      expect(made.state.killed).toBe(1)
    } finally { vi.useRealTimers() }
  })

  it('cancel stops the process and fails what was waiting', async () => {
    const made = fakeProcess(false)
    const host = createHostClient(() => made.process)
    const reply = host.call({ op: 'closeAll' })
    host.cancel()
    expect(await reply).toMatchObject({ ok: false, error: 'The query was cancelled.' })
    expect(made.state.killed).toBe(1)
  })

  it('reports a crash instead of hanging', async () => {
    const made = fakeProcess(false)
    const host = createHostClient(() => made.process)
    const reply = host.call({ op: 'closeAll' })
    made.state.exit()
    expect(await reply).toMatchObject({ ok: false, error: expect.stringContaining('stopped unexpectedly') })
    expect(host.running).toBe(false)
  })
})
