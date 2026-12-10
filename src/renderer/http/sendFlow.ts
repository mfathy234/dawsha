import type { SendResult } from '../../shared/http/types'
import type { ConsoleLine, ResponseState } from './httpState'

export interface SendSink {
  open(): boolean
  set(value: ResponseState): void
  log(line: ConsoleLine): void
}

export async function settleSend(send: () => Promise<SendResult>, method: string, startedAt: number, sink: SendSink): Promise<void> {
  if (!sink.open()) return
  sink.set({ kind: 'sending', startedAt })
  let result: SendResult
  try {
    result = await send()
  } catch (error) {
    if (!sink.open()) return
    const message = error instanceof Error ? error.message : String(error)
    const ms = Date.now() - startedAt
    sink.set({ kind: 'error', code: 'other', message, ms })
    sink.log({ at: Date.now(), kind: 'error', method, text: message, status: null, ms })
    return
  }
  if (!sink.open()) return
  const ms = Date.now() - startedAt
  if (result.ok) {
    sink.set({ kind: 'done', response: result.response, at: Date.now() })
    const { sent, status, timing, logs } = result.response
    sink.log({ at: Date.now(), kind: 'request', method: sent.method, text: sent.url, status, ms: timing.totalMs })
    for (const entry of logs) sink.log({ at: Date.now(), kind: entry.level === 'log' ? 'log' : entry.level, text: entry.text })
  } else if (result.code === 'cancelled') sink.set({ kind: 'empty' })
  else {
    sink.set({ kind: 'error', code: result.code, message: result.message, ms })
    sink.log({ at: Date.now(), kind: 'error', method, text: result.message, status: null, ms })
  }
}
