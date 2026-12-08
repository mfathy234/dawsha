import { describe, expect, it } from 'vitest'
import { runPromptFlow, waitForState, waitUntilReady, type Clock, type ReadState } from '../../src/shared/agentControlFlows'

function fakeClock(): Clock & { at: number } {
  const clock = { at: 0, now: () => clock.at, sleep: async (ms: number) => { clock.at += ms } }
  return clock
}

/** A session that moves through the given states as time passes: [at ms, state]. */
const timeline = (clock: { at: number }, steps: [number, ReadState][]) => (): ReadState => [...steps].reverse().find(([at]) => clock.at >= at)?.[1] ?? 'idle'

const code = (envelope: { ok: boolean; error?: { code: string } }): string | undefined => (envelope.ok ? undefined : envelope.error?.code)

describe('prompt flow', () => {
  it('refuses to type into an agent that waits for approval', async () => {
    const clock = fakeClock()
    let sent = false
    const reply = await runPromptFlow({ refusal: () => 'Codex is waiting for your approval; answer it first', send: () => { sent = true }, started: () => 'idle', read: () => 'needs' }, { wait: false }, clock)
    expect(code(reply)).toBe('agent_blocked')
    expect(sent).toBe(false)
  })

  it('says the prompt stalled when nothing starts working within 5 seconds', async () => {
    const clock = fakeClock()
    const reply = await runPromptFlow({ refusal: () => null, send: () => undefined, started: () => 'idle', read: () => 'idle' }, { wait: true }, clock)
    expect(code(reply)).toBe('agent_prompt_stalled')
    expect(clock.at).toBeGreaterThanOrEqual(5000)
    expect(clock.at).toBeLessThan(5500)
  })

  it('returns at once when the agent starts, without --wait', async () => {
    const clock = fakeClock()
    const reply = await runPromptFlow({ refusal: () => null, send: () => undefined, started: timeline(clock, [[0, 'idle'], [500, 'working']]), read: () => 'working' }, { wait: false }, clock)
    expect(reply).toEqual({ ok: true, result: { sent: true, state: 'working' } })
  })

  it('with --wait returns when the agent goes idle', async () => {
    const clock = fakeClock()
    const read = timeline(clock, [[0, 'working'], [9000, 'idle']])
    const reply = await runPromptFlow({ refusal: () => null, send: () => undefined, started: read, read }, { wait: true }, clock)
    expect(reply).toEqual({ ok: true, result: { sent: true, state: 'idle' } })
  })

  it('with --wait returns when the agent becomes blocked', async () => {
    const clock = fakeClock()
    const read = timeline(clock, [[0, 'working'], [2000, 'needs']])
    const reply = await runPromptFlow({ refusal: () => null, send: () => undefined, started: read, read }, { wait: true }, clock)
    expect(reply).toEqual({ ok: true, result: { sent: true, state: 'needs' } })
  })

  it('times out a long wait and tells the agent to read before retrying', async () => {
    const clock = fakeClock()
    const reply = await runPromptFlow({ refusal: () => null, send: () => undefined, started: () => 'working', read: () => 'working' }, { wait: true, timeoutMs: 3000 }, clock)
    expect(code(reply)).toBe('timeout')
    expect(JSON.stringify(reply)).toContain('dawsha agent read')
  })

  it('reports a session that exits or disappears', async () => {
    expect(code(await runPromptFlow({ refusal: () => null, send: () => undefined, started: () => 'exited', read: () => 'exited' }, { wait: false }, fakeClock()))).toBe('agent_exited')
    expect(code(await runPromptFlow({ refusal: () => null, send: () => undefined, started: () => 'gone', read: () => 'gone' }, { wait: false }, fakeClock()))).toBe('not_found')
  })
})

describe('wait', () => {
  it('waits for blocked, idle and done', async () => {
    const clock = fakeClock()
    const read = timeline(clock, [[0, 'working'], [1000, 'needs'], [3000, 'working'], [4000, 'done']])
    expect(await waitForState(read, 'blocked', undefined, clock)).toEqual({ ok: true, result: { state: 'needs' } })
    clock.at = 3000
    expect(await waitForState(read, 'done', undefined, clock)).toEqual({ ok: true, result: { state: 'done' } })
    expect(await waitForState(() => 'idle', 'idle', undefined, clock)).toEqual({ ok: true, result: { state: 'idle' } })
  })

  it('stops waiting for idle when the agent is blocked, and says so', async () => {
    expect(await waitForState(() => 'needs', 'idle', undefined, fakeClock())).toEqual({ ok: true, result: { state: 'needs' } })
  })

  it('times out with the state it is stuck in', async () => {
    const clock = fakeClock()
    const reply = await waitForState(() => 'working', 'idle', 2000, clock)
    expect(code(reply)).toBe('timeout')
    expect(JSON.stringify(reply)).toContain('working')
  })

  it('reports exited and gone sessions', async () => {
    expect(code(await waitForState(() => 'exited', 'idle', 1000, fakeClock()))).toBe('agent_exited')
    expect(code(await waitForState(() => 'gone', 'blocked', 1000, fakeClock()))).toBe('not_found')
  })
})

describe('start readiness', () => {
  const box = '> \n  ? for shortcuts'

  it('is ready once the input box shows', async () => {
    const clock = fakeClock()
    const reading = () => (clock.at < 3000 ? { state: 'idle' as const, tail: 'Starting…', running: true } : { state: 'idle' as const, tail: box, running: true })
    expect(await waitUntilReady('p1', reading, { hasPrompt: false }, clock)).toEqual({ ok: true, result: { id: 'p1' } })
  })

  it('is ready when a first prompt already has the agent working', async () => {
    expect((await waitUntilReady('p1', () => ({ state: 'working', tail: 'thinking', running: true }), { hasPrompt: true }, fakeClock())).ok).toBe(true)
  })

  it('is not ready when blocked at startup by a prompt such as folder trust', async () => {
    const reply = await waitUntilReady('p1', () => ({ state: 'needs', tail: 'Do you trust this folder?', running: true }), { hasPrompt: false }, fakeClock())
    expect(code(reply)).toBe('agent_not_ready')
    expect(JSON.stringify(reply)).toContain('blocked at startup')
  })

  it('is not ready when the agent exits, or never shows its input within 30 seconds', async () => {
    expect(code(await waitUntilReady('p1', () => ({ state: 'exited', tail: '', running: false }), { hasPrompt: false }, fakeClock()))).toBe('agent_not_ready')
    const clock = fakeClock()
    expect(code(await waitUntilReady('p1', () => ({ state: 'idle', tail: 'Starting…', running: true }), { hasPrompt: false }, clock))).toBe('agent_not_ready')
    expect(clock.at).toBeGreaterThanOrEqual(30_000)
  })

  it('does not count a process that has not started yet as ready', async () => {
    const clock = fakeClock()
    expect(code(await waitUntilReady('p1', () => ({ state: 'idle', tail: box, running: false }), { hasPrompt: false, timeoutMs: 1000 }, clock))).toBe('agent_not_ready')
  })
})
