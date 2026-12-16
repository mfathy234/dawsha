import { mkdirSync, mkdtempSync, rmSync, writeFileSync, appendFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { codexBackgroundTasks, createCodexAgentTracker, createCodexChildParser, isSubagentRollout, mergeCodexAgents, parseCodexChildMeta, EMPTY_CODEX_CHILD } from '../../src/shared/codexAgents'
import { CodexChatReader } from '../../src/main/chatLog/codexReader'

const T0 = Date.UTC(2026, 11, 16, 10, 0, 0)
const at = (seconds: number): string => new Date(T0 + seconds * 1000).toISOString()
const lines = (...records: unknown[]): string => records.map((r) => JSON.stringify(r)).join('\n') + '\n'
const item = (seconds: number, payload: object) => ({ timestamp: at(seconds), type: 'response_item', payload })
const event = (seconds: number, payload: object) => ({ timestamp: at(seconds), type: 'event_msg', payload })
const call = (seconds: number, id: string, name: string, args: object) => item(seconds, { type: 'function_call', name, call_id: id, arguments: JSON.stringify(args) })
const output = (seconds: number, id: string, value: unknown) => item(seconds, { type: 'function_call_output', call_id: id, output: typeof value === 'string' ? value : JSON.stringify(value) })
const activity = (seconds: number, callId: string, thread: string, path: string, kind: string) => event(seconds, { type: 'sub_agent_activity', event_id: callId, agent_thread_id: thread, agent_path: path, kind })

const PARENT = '019a0000-0000-7000-8000-000000000001'
const CHILD = '019a0000-0000-7000-8000-000000000002'
const OTHER = '019a0000-0000-7000-8000-000000000009'

const childMeta = (id: string, parent: string, path: string) => ({
  timestamp: at(2),
  type: 'session_meta',
  payload: { id, cwd: 'C:\\work', timestamp: at(2), source: { subagent: { thread_spawn: { parent_thread_id: parent, depth: 1, agent_path: path, agent_role: 'worker' } } } }
})

const agentsOf = (...records: unknown[]) => {
  const tracker = createCodexAgentTracker()
  tracker.feed(lines(...records))
  return tracker.snapshot()
}

describe('codex parent log', () => {
  it('follows a v2 spawn by path, then its completion from list_agents', () => {
    const spawned = agentsOf(call(1, 'c1', 'spawn_agent', { task_name: 'release', message: 'secret' }), output(2, 'c1', { task_name: '/root/release' }))
    expect(spawned).toMatchObject([{ path: '/root/release', launchId: 'c1', status: 'running' }])
    const done = agentsOf(
      call(1, 'c1', 'spawn_agent', { task_name: 'release' }),
      output(2, 'c1', { task_name: '/root/release' }),
      call(5, 'c2', 'list_agents', {}),
      output(6, 'c2', { agents: [{ agent_name: '/root', agent_status: 'running' }, { agent_name: '/root/release', agent_status: { completed: 'Shipped' } }] })
    )
    expect(done).toMatchObject([{ status: 'done', result: 'Shipped' }])
  })

  it('links activity events to the spawn, and follows followup and interrupt', () => {
    const base = [call(1, 'c1', 'spawn_agent', { task_name: 'db' }), activity(2, 'c1', CHILD, '/root/db', 'started'), output(2, 'c1', { task_name: '/root/db' })]
    expect(agentsOf(...base)).toMatchObject([{ threadId: CHILD, path: '/root/db', status: 'running' }])
    const completion = item(8, { type: 'agent_message', author: '/root/db', recipient: '/root', content: [{ type: 'input_text', text: 'Message Type: FINAL_ANSWER\nTask name: /root\nSender: /root/db\nPayload:\nAll good' }] })
    expect(agentsOf(...base, completion)).toMatchObject([{ status: 'done', result: 'All good' }])
    expect(agentsOf(...base, completion, activity(9, 'c3', CHILD, '/root/db', 'interacted'))).toMatchObject([{ status: 'done' }])
    expect(agentsOf(...base, completion, call(10, 'c4', 'followup_task', { target: 'db', message: 'more' }), output(11, 'c4', ''))).toMatchObject([{ status: 'running' }])
    expect(agentsOf(...base, call(12, 'c5', 'interrupt_agent', { target: '/root/db' }), output(13, 'c5', { previous_status: 'running' }))).toMatchObject([{ status: 'stopped' }])
  })

  it('reads the older collaboration events, wait_agent and close_agent', () => {
    const base = [
      call(1, 'c1', 'spawn_agent', { agent_type: 'explorer', message: 'look' }),
      output(2, 'c1', { agent_id: CHILD }),
      event(2, { type: 'collab_agent_spawn_end', call_id: 'c1', new_thread_id: CHILD, new_agent_nickname: 'Kant', status: 'pending_init' })
    ]
    expect(agentsOf(...base)).toMatchObject([{ threadId: CHILD, status: 'running', role: 'explorer' }])
    const waited = [...base, call(5, 'c2', 'wait_agent', { ids: [CHILD] }), output(9, 'c2', { status: { [CHILD]: { errored: 'boom' } }, timed_out: false })]
    expect(agentsOf(...waited)).toMatchObject([{ status: 'failed', result: 'boom' }])
    expect(agentsOf(...waited, call(10, 'c3', 'close_agent', { id: CHILD }), output(11, 'c3', { previous_status: { errored: 'boom' } }))).toMatchObject([{ status: 'failed' }])
  })

  it('ignores a spawn that was refused', () => {
    expect(agentsOf(call(1, 'c1', 'spawn_agent', { task_name: 'x' }), output(2, 'c1', 'agent thread limit reached'))).toEqual([])
  })
})

describe('codex child rollout', () => {
  it('accepts only a thread spawned by a parent', () => {
    expect(parseCodexChildMeta(JSON.stringify(childMeta(CHILD, PARENT, '/root/release')))).toMatchObject({ id: CHILD, parentId: PARENT, path: '/root/release', role: 'worker' })
    expect(parseCodexChildMeta(JSON.stringify({ type: 'session_meta', payload: { id: CHILD, cwd: 'C:\\x', timestamp: at(0), source: 'cli' } }))).toBeNull()
    expect(isSubagentRollout(JSON.stringify(childMeta(CHILD, PARENT, '/root/release')))).toBe(true)
    expect(isSubagentRollout(JSON.stringify({ type: 'session_meta', payload: { id: CHILD, source: 'exec' } }))).toBe(false)
  })

  it('reads model, activity, tokens and the turn state, dropping copied history', () => {
    const parser = createCodexChildParser()
    parser.feed(lines(event(1, { type: 'task_started' }), call(1, 'o', 'exec_command', { cmd: 'parent command' }), event(1, { type: 'task_complete' })))
    parser.feed(
      lines(
        event(2, { type: 'task_started' }),
        { timestamp: at(2), type: 'turn_context', payload: { model: 'gpt-5.5' } },
        call(3, 'a', 'exec_command', { cmd: 'npm test' }),
        item(4, { type: 'custom_tool_call', name: 'apply_patch', call_id: 'b', input: '*** Begin Patch\n*** Update File: src/a.ts\n*** End Patch' }),
        event(5, { type: 'token_count', info: { total_token_usage: { output_tokens: 1200 } } })
      )
    )
    expect(parser.snapshot()).toMatchObject({ model: 'gpt-5.5', activities: ['npm test', 'Editing a.ts'], tokens: 1200, status: 'running' })
    parser.feed(lines(event(9, { type: 'task_complete', last_agent_message: 'Done it' })))
    expect(parser.snapshot()).toMatchObject({ status: 'done', result: 'Done it' })
  })
})

describe('merging', () => {
  const meta = parseCodexChildMeta(JSON.stringify(childMeta(CHILD, PARENT, '/root/release')))!
  const signals = agentsOf(call(1, 'c1', 'spawn_agent', { task_name: 'release' }), output(2, 'c1', { task_name: '/root/release' }))

  it('joins a child log to its spawn by path and takes the newest word on its state', () => {
    const finished = { ...EMPTY_CODEX_CHILD, status: 'done' as const, statusAt: T0 + 20_000, lastAt: T0 + 20_000, result: 'ok' }
    const merged = mergeCodexAgents(signals, [{ meta, log: finished }], T0 + 30_000)
    expect(merged).toMatchObject([{ id: CHILD, launchId: 'c1', status: 'done', result: 'ok' }])
    expect(codexBackgroundTasks(merged)).toMatchObject([{ id: CHILD, launchId: 'c1', kind: 'agent', title: '/root/release', agentType: 'worker', status: 'done', resultPreview: 'ok' }])
  })

  it('calls a silent agent stopped', () => {
    expect(mergeCodexAgents(signals, [], T0 + 60 * 60 * 1000)).toMatchObject([{ status: 'stopped' }])
  })

  it('shows spawned agents as chat background work', () => {
    const reader = new CodexChatReader()
    reader.feed(lines(call(1, 'c1', 'spawn_agent', { task_name: 'release' }), output(2, 'c1', { task_name: '/root/release' })))
    expect(reader.background()).toMatchObject([{ launchId: 'c1', kind: 'agent', title: '/root/release' }])
  })
})

describe('codex helper discovery', () => {
  let home = ''
  let dir = ''
  const previous = process.env.DAWSHA_CODEX_HOME
  const file = (stamp: string, id: string): string => join(dir, `rollout-2026-12-16T${stamp}-${id}.jsonl`)

  beforeEach(() => {
    home = mkdtempSync(join(tmpdir(), 'codex-agents-'))
    dir = join(home, 'sessions', '2026', '12', '16')
    mkdirSync(dir, { recursive: true })
    process.env.DAWSHA_CODEX_HOME = home
  })
  afterEach(() => {
    if (previous === undefined) delete process.env.DAWSHA_CODEX_HOME
    else process.env.DAWSHA_CODEX_HOME = previous
    rmSync(home, { recursive: true, force: true })
  })

  it('reads only this session\'s children, nested ones too, and follows them while they grow', async () => {
    const { readCodexAgents } = await import('../../src/main/codexAgents')
    const { codexHelpers } = await import('../../src/shared/codexAgents')
    const grandchild = '019a0000-0000-7000-8000-000000000003'
    writeFileSync(file('10-00-00', PARENT), lines({ type: 'session_meta', payload: { id: PARENT, cwd: 'C:\\work', timestamp: at(0), source: 'cli' } }))
    writeFileSync(file('10-00-02', CHILD), lines(childMeta(CHILD, PARENT, '/root/release'), event(Math.round((Date.now() - T0) / 1000), { type: 'task_started' }), item(3, { type: 'function_call', name: 'exec_command', arguments: JSON.stringify({ cmd: 'inspect release notes' }) })))
    writeFileSync(file('10-00-03', grandchild), lines(childMeta(grandchild, CHILD, '/root/release/check')))
    writeFileSync(file('10-00-04', OTHER), lines(childMeta(OTHER, '019a0000-0000-7000-8000-0000000000ff', '/root/private')))
    const now = Date.now()
    const first = codexHelpers(await readCodexAgents(PARENT, now))
    expect(first.map((helper) => helper.description).sort()).toEqual(['/root/release', '/root/release/check'])
    expect(first.find((helper) => helper.id === CHILD)?.status).toBe('running')
    expect(first.find((helper) => helper.id === CHILD)?.activity).toMatch(/^\/root\/release · /)
    appendFileSync(file('10-00-02', CHILD), lines(event(Math.round((Date.now() - T0) / 1000) + 1, { type: 'task_complete', last_agent_message: 'ok' })))
    const next = codexHelpers(await readCodexAgents(PARENT, now + 2000))
    expect(next.find((helper) => helper.id === CHILD)?.status).toBe('done')
  })

  it('gives nothing for an unknown session', async () => {
    const { readCodexAgents } = await import('../../src/main/codexAgents')
    expect(await readCodexAgents('019a0000-0000-7000-8000-0000000000aa', Date.now())).toEqual([])
  })

  it('discovers a child created after the first scan once the shared cache expires', async () => {
    const { readCodexAgents } = await import('../../src/main/codexAgents')
    writeFileSync(file('10-00-00', PARENT), lines({ type: 'session_meta', payload: { id: PARENT, cwd: 'C:\\work', timestamp: at(0), source: 'cli' } }))
    const now = Date.now()
    expect(await readCodexAgents(PARENT, now)).toEqual([])

    writeFileSync(file('10-00-02', CHILD), lines(childMeta(CHILD, PARENT, '/root/release'), event(2, { type: 'task_started' })))

    const refreshed = await readCodexAgents(PARENT, now + 6000)
    expect(refreshed.map((agent) => agent.id)).toContain(CHILD)
  })

})
