import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { alwaysLabel, ApprovalBroker, requestTitle, type ApprovalInput } from '../../src/shared/agentApprovals'

const prompt: ApprovalInput = { kind: 'prompt', callerPaneId: 'a', callerLabel: 'Claude (Platforms)', callerAgent: 'claude', targetPaneId: 'b', targetLabel: 'Codex (Billing)', targetAgent: 'codex', text: 'Run the tests' }
const open: ApprovalInput = { kind: 'open', callerPaneId: 'a', callerLabel: 'Claude (Platforms)', callerAgent: 'claude', targetPaneId: null, targetLabel: 'a new Codex pane', targetAgent: 'codex', cwd: '/work' }

describe('approval broker', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  it('waits for the person and returns Allow once', async () => {
    const seen: number[] = []
    const broker = new ApprovalBroker((pending) => seen.push(pending.length))
    const answer = broker.ask(prompt)
    expect(broker.pendingFor('a')).toHaveLength(1)
    expect(broker.pendingFor('z')).toHaveLength(0)
    broker.decide(broker.pending()[0].id, 'once')
    await expect(answer).resolves.toBe('once')
    expect(broker.pending()).toHaveLength(0)
    expect(seen).toEqual([1, 0])
  })

  it('returns Deny', async () => {
    const broker = new ApprovalBroker()
    const answer = broker.ask(open)
    broker.decide(broker.pending()[0].id, 'deny')
    await expect(answer).resolves.toBe('deny')
  })

  it('times out after 120 seconds', async () => {
    const broker = new ApprovalBroker()
    const answer = broker.ask(prompt)
    vi.advanceTimersByTime(119_999)
    expect(broker.pending()).toHaveLength(1)
    vi.advanceTimersByTime(1)
    await expect(answer).resolves.toBe('timeout')
    expect(broker.pending()).toHaveLength(0)
  })

  it('ignores a second answer and an answer after the timeout', async () => {
    const broker = new ApprovalBroker()
    const answer = broker.ask(prompt)
    const id = broker.pending()[0].id
    expect(broker.decide(id, 'once')).toBe(true)
    expect(broker.decide(id, 'deny')).toBe(false)
    await expect(answer).resolves.toBe('once')
    const late = broker.ask(prompt)
    const lateId = broker.pending()[0].id
    vi.advanceTimersByTime(120_000)
    expect(broker.decide(lateId, 'once')).toBe(false)
    await expect(late).resolves.toBe('timeout')
  })

  it('remembers Always for that caller and target pair only', async () => {
    const broker = new ApprovalBroker()
    const first = broker.ask(prompt)
    broker.decide(broker.pending()[0].id, 'always')
    await expect(first).resolves.toBe('always')
    await expect(broker.ask(prompt)).resolves.toBe('always')
    expect(broker.pending()).toHaveLength(0)
    void broker.ask({ ...prompt, targetPaneId: 'c' })
    void broker.ask({ ...prompt, callerPaneId: 'x' })
    expect(broker.pending()).toHaveLength(2)
  })

  it('keeps Always for opening panes apart from Always for typing', async () => {
    const broker = new ApprovalBroker()
    const first = broker.ask(open)
    broker.decide(broker.pending()[0].id, 'always')
    await first
    void broker.ask(prompt)
    expect(broker.pending()).toHaveLength(1)
  })

  it('denies the requests of a pane that closed', async () => {
    const broker = new ApprovalBroker()
    const asked = broker.ask(prompt)
    broker.cancelFor('b')
    await expect(asked).resolves.toBe('deny')
  })

  it('forgets every Always and denies waiting requests on reset', async () => {
    const broker = new ApprovalBroker()
    const first = broker.ask(prompt)
    broker.decide(broker.pending()[0].id, 'always')
    await first
    const waiting = broker.ask({ ...prompt, targetPaneId: 'c' })
    broker.reset()
    await expect(waiting).resolves.toBe('deny')
    void broker.ask(prompt)
    expect(broker.pending()).toHaveLength(1)
  })

  it('names both sessions in the title', () => {
    expect(requestTitle(prompt)).toBe('Claude (Platforms) wants to send a prompt to Codex (Billing)')
    expect(requestTitle(open)).toBe('Claude (Platforms) wants to open a new Codex pane')
  })
})

describe('Always is scoped', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  it('covers opening one kind of agent in one folder, not another folder or agent', async () => {
    const broker = new ApprovalBroker()
    const first = broker.ask(open)
    broker.decide(broker.pending()[0].id, 'always')
    await first
    await expect(broker.ask({ ...open, cwd: '/WORK/' })).resolves.toBe('always')
    void broker.ask({ ...open, cwd: '/other' })
    void broker.ask({ ...open, targetAgent: 'claude' })
    void broker.ask({ ...open, callerPaneId: 'x' })
    expect(broker.pending()).toHaveLength(3)
  })

  it('does not let Always for opening cover an open that carries a prompt', async () => {
    const broker = new ApprovalBroker()
    const first = broker.ask(open)
    broker.decide(broker.pending()[0].id, 'always')
    await first
    void broker.ask({ ...open, text: 'delete everything' })
    expect(broker.pending()).toHaveLength(1)
  })

  it('remembers Always for opening with a prompt separately', async () => {
    const broker = new ApprovalBroker()
    const first = broker.ask({ ...open, text: 'a' })
    broker.decide(broker.pending()[0].id, 'always')
    await first
    await expect(broker.ask({ ...open, text: 'b' })).resolves.toBe('always')
  })

  it('asks to read a screen per target', async () => {
    const read: ApprovalInput = { ...prompt, kind: 'read', text: undefined }
    const broker = new ApprovalBroker()
    const first = broker.ask(read)
    broker.decide(broker.pending()[0].id, 'always')
    await first
    await expect(broker.ask(read)).resolves.toBe('always')
    void broker.ask({ ...read, targetPaneId: 'c' })
    void broker.ask(prompt)
    expect(broker.pending()).toHaveLength(2)
    expect(requestTitle(read)).toBe("Claude (Platforms) wants to read Codex (Billing)'s screen")
  })

  it('words the Always button for what it allows', () => {
    expect(alwaysLabel({ ...open, id: 1, cwd: 'C:\Code\App' })).toBe('Always allow opening Codex in C:\Code\App')
    expect(alwaysLabel({ ...open, id: 1, cwd: '/work', text: 'x' })).toBe('Always allow Claude (Platforms) to prompt Codex in /work')
    expect(alwaysLabel({ ...prompt, id: 1 })).toBe('Always allow Claude (Platforms) to prompt Codex (Billing)')
    expect(alwaysLabel({ ...prompt, kind: 'read', id: 1 })).toBe("Always allow Claude (Platforms) to read Codex (Billing)'s screen")
  })
})
