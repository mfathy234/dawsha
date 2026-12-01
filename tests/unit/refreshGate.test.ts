import { describe, expect, it } from 'vitest'
import { createRefreshGate } from '../../src/shared/refreshGate'

describe('createRefreshGate', () => {
  it('starts no new read while one is running, so a slow read still lands', () => {
    const gate = createRefreshGate()
    const first = gate.begin() as number
    expect(gate.begin()).toBeNull()
    expect(gate.begin()).toBeNull()
    expect(gate.current(first)).toBe(true)
    gate.end(first)
    expect(gate.begin()).not.toBeNull()
  })

  it('drops the running read when what is read changes and lets a new one start at once', () => {
    const gate = createRefreshGate()
    const old = gate.begin() as number
    gate.invalidate()
    expect(gate.current(old)).toBe(false)
    const next = gate.begin() as number
    expect(next).not.toBeNull()
    gate.end(old)
    expect(gate.begin()).toBeNull()
    expect(gate.current(next)).toBe(true)
  })
})
