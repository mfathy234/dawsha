import { describe, expect, it, vi } from 'vitest'
import { createDebugSessions } from '../../src/main/debug/sessions'
import type { HostProcess } from '../../src/main/debug/hostClient'
import type { HostMessage } from '../../src/main/debug/protocol'

const store = { get: async () => ({ files: {}, exceptions: [] }), setFile: async () => undefined, setExceptions: async () => undefined, flush: async () => undefined } as never

function fakeHost(onRequest: (message: { id: number; op: string }, reply: (message: HostMessage) => void) => void): HostProcess {
  let listener: (message: HostMessage) => void = () => undefined
  return {
    postMessage: (message) => onRequest(message as { id: number; op: string }, (reply) => listener(reply)),
    onMessage: (next) => { listener = next },
    onExit: () => undefined,
    kill: () => undefined
  }
}

describe('quitting while a debug adapter is still running', () => {
  it('ends the adapter trees the debug process reported and did not close', async () => {
    const kill = vi.fn(async (_pid: number) => undefined)
    const sessions = createDebugSessions({
      store,
      kill,
      fork: () => fakeHost((message, reply) => {
        reply({ adapter: true, pid: 4101 })
        reply({ adapter: true, pid: 4102 })
        reply({ adapter: true, pid: 4101, gone: true })
        reply({ id: message.id, ok: true, data: null })
      })
    })
    await sessions.stack('s1', 0).catch(() => undefined)
    await sessions.dispose()
    expect(kill).toHaveBeenCalledTimes(1)
    expect(kill).toHaveBeenCalledWith(4102)
  })

  it('does not kill anything when every adapter closed', async () => {
    const kill = vi.fn(async (_pid: number) => undefined)
    const sessions = createDebugSessions({
      store,
      kill,
      fork: () => fakeHost((message, reply) => {
        reply({ adapter: true, pid: 77 })
        reply({ adapter: true, pid: 77, gone: true })
        reply({ id: message.id, ok: true, data: null })
      })
    })
    await sessions.stack('s1', 0).catch(() => undefined)
    await sessions.dispose()
    expect(kill).not.toHaveBeenCalled()
  })
})
