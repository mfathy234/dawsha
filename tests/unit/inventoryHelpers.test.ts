import { describe, expect, it } from 'vitest'
import { buildHelper, createHelperParser, EMPTY_TRANSCRIPT, formatElapsed, formatTokens, HELPER_STALE_MS, parseHelperMeta, parseTaskNotifications, sortHelpers, toolPhrase } from '../../src/shared/inventoryHelpers'
import { parseInventory } from '../../src/shared/inventoryParse'

// Shapes copied from real Claude Code logs (sub-agent transcript, meta file and task notification), with content replaced.
const lines = (...records: unknown[]): string => records.map((r) => JSON.stringify(r)).join('\n') + '\n'
const T = (second: number): string => new Date(Date.UTC(2026, 11, 1, 18, 0, second)).toISOString()
const MS = (second: number): number => Date.parse(T(second))

const reply = (second: number, id: string, content: unknown[], outputTokens: number, stop = 'tool_use') => ({
  type: 'assistant',
  isSidechain: true,
  agentId: 'a1',
  timestamp: T(second),
  message: { id, role: 'assistant', content, stop_reason: stop, usage: { input_tokens: 2, output_tokens: outputTokens } }
})
const toolUse = (name: string, input: object) => ({ type: 'tool_use', id: `toolu_${name}`, name, input })
const prompt = (second: number) => ({ type: 'user', isSidechain: true, agentId: 'a1', timestamp: T(second), message: { role: 'user', content: 'Do the job' } })
const toolResult = (second: number) => ({ type: 'user', isSidechain: true, agentId: 'a1', timestamp: T(second), message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: 'x', content: 'ok' }] } })

const META = '{"agentType":"worker","isBuiltIn":false,"worktreePath":"C:\\\\repo\\\\.claude\\\\worktrees\\\\agent-a1","worktreeBranch":"worktree-agent-a1","description":"Clean up merged worktrees","toolUseId":"toolu_01","spawnDepth":1,"requestShape":"background","model":"sonnet"}'

describe('helper meta and phrases', () => {
  it('reads the meta file', () => {
    expect(parseHelperMeta(META)).toEqual({ type: 'worker', description: 'Clean up merged worktrees', model: 'sonnet', worktree: 'C:\\repo\\.claude\\worktrees\\agent-a1', branch: 'worktree-agent-a1', finished: false })
    expect(parseHelperMeta('{"agentType":"Explore","finished":true}')?.finished).toBe(true)
    expect(parseHelperMeta('nope')).toBeNull()
  })

  it('turns a tool call into a short phrase', () => {
    expect(toolPhrase('Bash', { command: 'npm test', description: 'Run the unit tests' })).toBe('Run the unit tests')
    expect(toolPhrase('Bash', { command: 'git status' })).toBe('git status')
    expect(toolPhrase('Edit', { file_path: 'E:\\app\\tests\\e2e\\inventory.spec.ts' })).toBe('Editing inventory.spec.ts')
    expect(toolPhrase('Write', { file_path: '/a/b/new.ts' })).toBe('Editing new.ts')
    expect(toolPhrase('Read', { file_path: '/a/b/c.ts' })).toBe('Reading c.ts')
    expect(toolPhrase('Agent', { description: 'Check the logs', prompt: 'long' })).toBe('Check the logs')
    expect(toolPhrase('Grep', { pattern: 'x' })).toBe('Grep')
    expect(toolPhrase('mcp__claude-in-chrome__navigate', {})).toBe('claude-in-chrome navigate')
  })
})

describe('helper transcript', () => {
  it('counts each reply once, keeps the last activities and sees the final answer', () => {
    const parser = createHelperParser()
    parser.feed(lines(
      prompt(0),
      reply(1, 'm1', [{ type: 'thinking', thinking: '' }], 50),
      reply(1, 'm1', [toolUse('Read', { file_path: 'src/a.ts' })], 167),
      toolResult(2),
      reply(3, 'm2', [toolUse('Bash', { command: 'ls', description: 'List files' })], 40),
      { type: 'api-request', timestamp: T(4) }
    ))
    const mid = parser.snapshot()
    expect(mid).toMatchObject({ firstAt: MS(0), lastAt: MS(3), outputTokens: 207, activities: ['Reading a.ts', 'List files'], ended: false })
    parser.feed(lines(toolResult(5), reply(6, 'm3', [{ type: 'text', text: 'Done.' }], 30, 'end_turn')))
    expect(parser.snapshot()).toMatchObject({ lastAt: MS(6), outputTokens: 237, ended: true })
  })

  it('keeps only the newest few activities and skips repeats', () => {
    const parser = createHelperParser()
    parser.feed(lines(...Array.from({ length: 8 }, (_, index) => reply(index, `m${index}`, [toolUse('Read', { file_path: `f${index}.ts` })], 1))))
    expect(parser.snapshot().activities).toEqual(['Reading f3.ts', 'Reading f4.ts', 'Reading f5.ts', 'Reading f6.ts', 'Reading f7.ts'])
  })
})

describe('how a helper ended', () => {
  const NOTE = (id: string, status: string, usage = '<usage><subagent_tokens>113413</subagent_tokens><tool_uses>28</tool_uses><duration_ms>398096</duration_ms></usage>') =>
    `<task-notification>\n<task-id>${id}</task-id>\n<tool-use-id>toolu_01</tool-use-id>\n<status>${status}</status>\n<summary>Agent finished</summary>\n<result>All fixed.</result>\n${usage}\n</task-notification>`

  it('reads the status, tokens and duration of a notification', () => {
    expect(parseTaskNotifications(NOTE('a14a', 'completed'))).toEqual([{ id: 'a14a', status: 'done', tokens: 113413, durationMs: 398096 }])
    expect(parseTaskNotifications(NOTE('a14a', 'failed', ''))).toEqual([{ id: 'a14a', status: 'failed', tokens: 0, durationMs: 0 }])
    expect(parseTaskNotifications(NOTE('a14a', 'killed'))[0].status).toBe('stopped')
    expect(parseTaskNotifications(NOTE('a14a', 'running'))).toEqual([])
    expect(parseTaskNotifications('plain text')).toEqual([])
  })

  it('collects notes from the session log, and from a foreground helper result', () => {
    const log = lines(
      { type: 'user', timestamp: T(1), message: { role: 'user', content: NOTE('a14a', 'completed') } },
      { type: 'user', timestamp: T(2), message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: 't9', content: 'ok' }] }, toolUseResult: { status: 'completed', agentId: 'a68b', agentType: 'Explore', totalDurationMs: 10969, totalTokens: 10920 } },
      { type: 'user', timestamp: T(3), message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: 't8', content: 'ok' }] }, toolUseResult: { isAsync: true, status: 'async_launched', agentId: 'a999' } }
    )
    expect(parseInventory('claude', log).helperNotes).toEqual([
      { id: 'a14a', status: 'done', tokens: 113413, durationMs: 398096 },
      { id: 'a68b', status: 'done', tokens: 10920, durationMs: 10969 }
    ])
  })
})

describe('building a helper', () => {
  const meta = parseHelperMeta(META)!
  const transcript = { ...EMPTY_TRANSCRIPT, firstAt: MS(0), lastAt: MS(90), outputTokens: 5200, activities: ['Reading a.ts', 'Run the tests'] }

  it('is running while it writes, with output tokens so far and its latest activity', () => {
    const helper = buildHelper('a1', meta, transcript, undefined, MS(100))
    expect(helper).toMatchObject({ id: 'a1', type: 'worker', status: 'running', startedAt: MS(0), endedAt: 0, durationMs: 0, tokens: 5200, tokensFinal: false, activity: 'Run the tests', branch: 'worktree-agent-a1' })
  })

  it('is stopped once it has been silent a long time without being reported finished', () => {
    expect(buildHelper('a1', meta, transcript, undefined, MS(90) + HELPER_STALE_MS + 1).status).toBe('stopped')
  })

  it('takes its end, duration and total tokens from the notification', () => {
    const helper = buildHelper('a1', meta, transcript, { id: 'a1', status: 'done', tokens: 190_400, durationMs: 694_000 }, MS(100))
    expect(helper).toMatchObject({ status: 'done', endedAt: MS(90), durationMs: 694_000, tokens: 190_400, tokensFinal: true })
  })

  it('is done when its meta says finished or it gave its final answer, and measures its own time', () => {
    const done = buildHelper('a1', { ...meta, finished: true }, transcript, undefined, MS(100))
    expect(done).toMatchObject({ status: 'done', durationMs: 90_000, tokensFinal: false })
    expect(buildHelper('a1', meta, { ...transcript, ended: true }, undefined, MS(100)).status).toBe('done')
  })

  it('lists running helpers first, then the newest ended', () => {
    const make = (id: string, status: 'running' | 'done', end: number) => ({ ...buildHelper(id, meta, { ...transcript, lastAt: end, ended: status === 'done' }, undefined, end + 1000) })
    const sorted = sortHelpers([make('old', 'done', 10_000), make('run', 'running', 20_000), make('new', 'done', 30_000)])
    expect(sorted.map((helper) => helper.id)).toEqual(['run', 'new', 'old'])
  })
})

describe('formatting', () => {
  it('writes time and tokens the way Claude Code does', () => {
    expect(formatElapsed(45_000)).toBe('45s')
    expect(formatElapsed(694_000)).toBe('11m 34s')
    expect(formatElapsed(3_900_000)).toBe('1h 05m')
    expect(formatTokens(950)).toBe('950')
    expect(formatTokens(190_400)).toBe('190.4k')
    expect(formatTokens(1_250_000)).toBe('1.3M')
  })
})

describe('helper reads are bounded', () => {
  it('reads few transcripts at once and keeps about three sessions of helpers cached', async () => {
    const { HELPER_CACHE_LIMIT, HELPER_READ_AT_ONCE, HELPERS_MAX } = await import('../../src/main/helperInventory')
    expect(HELPER_READ_AT_ONCE).toBe(4)
    expect(HELPER_CACHE_LIMIT).toBeGreaterThanOrEqual(HELPERS_MAX * 3)
  })
})
