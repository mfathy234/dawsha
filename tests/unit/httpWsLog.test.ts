import { describe, expect, it } from 'vitest'
import { appendWsLog, WS_LOG_CAP } from '../../src/renderer/http/wsLog'
import type { WsEvent } from '../../src/shared/http/api'

const event = (n: number): WsEvent => ({ connectionId: 'c', kind: 'message-in', at: n, text: String(n) })

describe('appendWsLog', () => {
  it('keeps the newest lines up to the cap', () => {
    let log: WsEvent[] = []
    for (let n = 0; n < WS_LOG_CAP + 25; n++) log = appendWsLog(log, event(n))
    expect(log).toHaveLength(WS_LOG_CAP)
    expect(log[0].text).toBe('25')
    expect(log.at(-1)?.text).toBe(String(WS_LOG_CAP + 24))
  })

  it('does not change the log it was given', () => {
    const log = [event(1)]
    appendWsLog(log, event(2))
    expect(log).toHaveLength(1)
  })
})
