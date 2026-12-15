import { describe, expect, it, vi } from 'vitest'
import { createLspHostClient, type HostProcess } from '../../src/main/lsp/hostClient'
import type { HostMessage } from '../../src/main/lsp/protocol'

function fakeProcess() {
  let message: (value: HostMessage) => void = () => undefined
  let exit: () => void = () => undefined
  const sent: Array<{ id: number; op: string }> = []
  const process: HostProcess & { killed: boolean } = {
    killed: false,
    postMessage: (value) => { sent.push(value as { id: number; op: string }) },
    onMessage: (listener) => { message = listener },
    onExit: (listener) => { exit = listener },
    kill() { process.killed = true }
  }
  return { process, sent, reply: (value: HostMessage) => message(value), exit: () => exit() }
}

describe('language host client', () => {
  it('forks on the first call and matches replies by id', async () => {
    const fake = fakeProcess()
    const fork = vi.fn(() => fake.process)
    const client = createLspHostClient(fork)
    expect(fork).not.toHaveBeenCalled()
    const first = client.call({ op: 'shutdown' })
    const second = client.call({ op: 'shutdown' })
    expect(fork).toHaveBeenCalledTimes(1)
    fake.reply({ id: 2, ok: true, result: 'two' })
    fake.reply({ id: 1, ok: true, result: 'one' })
    expect(await first).toMatchObject({ result: 'one' })
    expect(await second).toMatchObject({ result: 'two' })
  })

  it('hands a started request its id so it can be cancelled before it is answered', async () => {
    const fake = fakeProcess()
    const client = createLspHostClient(() => fake.process)
    const started = client.start({ op: 'shutdown' })
    expect(fake.sent[0].id).toBe(started.id)
    fake.reply({ id: started.id, ok: false, error: 'x', cancelled: true })
    expect(await started.reply).toMatchObject({ cancelled: true })
  })

  it('passes events to listeners and fails pending calls when the process dies', async () => {
    const fake = fakeProcess()
    const client = createLspHostClient(() => fake.process)
    const events: string[] = []
    client.onEvent((event) => events.push(event.event))
    const pending = client.call({ op: 'shutdown' })
    fake.reply({ event: 'state', key: 'k', state: 'ready' })
    fake.exit()
    expect(await pending).toMatchObject({ ok: false })
    expect(events).toEqual(['state', 'state'])
    expect(client.running).toBe(false)
  })

  it('stops the process a while after the host reports nothing left, and starts a new one on the next call', async () => {
    vi.useFakeTimers()
    const processes = [fakeProcess(), fakeProcess()]
    let forks = 0
    const client = createLspHostClient(() => processes[forks++].process, 1000)
    void client.call({ op: 'shutdown' })
    processes[0].reply({ event: 'quiet' })
    await vi.advanceTimersByTimeAsync(1001)
    expect(processes[0].process.killed).toBe(true)
    void client.call({ op: 'shutdown' })
    expect(forks).toBe(2)
    processes[1].reply({ event: 'quiet' })
    void client.call({ op: 'shutdown' })
    await vi.advanceTimersByTimeAsync(5000)
    expect(processes[1].process.killed).toBe(false)
    vi.useRealTimers()
  })

  it('tracks server processes until they are reported closed', async () => {
    const fake = fakeProcess()
    const client = createLspHostClient(() => fake.process)
    void client.call({ op: 'shutdown' })
    fake.reply({ event: 'process', pid: 11 })
    fake.reply({ event: 'process', pid: 12 })
    fake.reply({ event: 'process', pid: 11, gone: true })
    expect(client.serverPids()).toEqual([12])
  })

  it('gives the servers longer than their own shutdown and kill time before it kills the host', async () => {
    vi.useFakeTimers()
    try {
      const fake = fakeProcess()
      const client = createLspHostClient(() => fake.process)
      void client.call({ op: 'shutdown' })
      const done = client.shutdown()
      await vi.advanceTimersByTimeAsync(3500)
      expect(fake.process.killed).toBe(false)
      await vi.advanceTimersByTimeAsync(2000)
      await done
      expect(fake.process.killed).toBe(true)
    } finally { vi.useRealTimers() }
  })
})
