import { describe, expect, it } from 'vitest'
import { settleSend } from '../../src/renderer/http/sendFlow'
import type { ConsoleLine, ResponseState } from '../../src/renderer/http/httpState'
import type { SendResult } from '../../src/shared/http/types'

const open = { value: true }

const sinkOf = (): { states: ResponseState[]; lines: ConsoleLine[]; sink: Parameters<typeof settleSend>[3] } => {
  const states: ResponseState[] = []
  const lines: ConsoleLine[] = []
  return { states, lines, sink: { open: () => open.value, set: (value) => states.push(value), log: (line) => lines.push(line) } }
}

describe('settleSend', () => {
  it('ignores a late result for a tab that was closed', async () => {
    const { states, lines, sink } = sinkOf()
    open.value = true
    await settleSend(async (): Promise<SendResult> => { open.value = false; return { ok: false, code: 'timeout', message: 'slow', logs: [] } }, 'GET', Date.now(), sink)
    open.value = true
    expect(states.map((state) => state.kind)).toEqual(['sending'])
    expect(lines).toEqual([])
  })

  it('turns a rejected send into an error state instead of staying sending', async () => {
    const { states, lines, sink } = sinkOf()
    await settleSend(() => Promise.reject(new Error('ipc broke')), 'GET', Date.now(), sink)
    expect(states.map((state) => state.kind)).toEqual(['sending', 'error'])
    expect(states[1]).toMatchObject({ kind: 'error', code: 'other', message: 'ipc broke' })
    expect(lines).toMatchObject([{ kind: 'error', text: 'ipc broke' }])
  })

  it('clears a cancelled send and reports other failures', async () => {
    const cancelled = sinkOf()
    await settleSend(async (): Promise<SendResult> => ({ ok: false, code: 'cancelled', message: 'x', logs: [] }), 'GET', Date.now(), cancelled.sink)
    expect(cancelled.states.at(-1)).toEqual({ kind: 'empty' })
    const failed = sinkOf()
    await settleSend(async (): Promise<SendResult> => ({ ok: false, code: 'timeout', message: 'slow', logs: [] }), 'POST', Date.now(), failed.sink)
    expect(failed.states.at(-1)).toMatchObject({ kind: 'error', code: 'timeout', message: 'slow' })
  })
})
