import { describe, expect, it, vi } from 'vitest'
import { DebugSession } from '../../src/main/debug/dap/session'
import type { AdapterTransport } from '../../src/main/debug/dap/transport'
import type { DebugLaunchRequest } from '../../src/main/debug/types'

const request = { folder: '/p', appId: 'a', name: 'n', adapter: { transport: 'stdio', command: 'x', args: [] }, family: 'fake', request: 'launch', args: {}, root: '/p', breakpoints: {}, exceptions: [] } as unknown as DebugLaunchRequest

describe('stopping a session while its adapter is still starting', () => {
  it('closes a transport that arrives late and never initializes or launches it', async () => {
    let arrive!: (transport: AdapterTransport) => void
    const opened = new Promise<AdapterTransport>((resolve) => { arrive = resolve })
    const send = vi.fn()
    const close = vi.fn(async () => undefined)
    const transport = { send, onData: () => undefined, onClose: () => undefined, close, tail: () => '', sibling: () => null } as unknown as AdapterTransport
    const done = vi.fn()
    const session = new DebugSession('s1', request, { open: () => opened, emit: () => undefined, output: () => undefined, done })
    const started = session.start()
    await session.stop()
    arrive(transport)
    await expect(started).rejects.toThrow(/stopped before it started/)
    expect(close).toHaveBeenCalledTimes(1)
    expect(send).not.toHaveBeenCalled()
    expect(done).toHaveBeenCalledTimes(1)
  })
})
