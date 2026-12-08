import { describe, expect, it } from 'vitest'
import { PROMPT_MAX_BYTES, parseAgentArgs, type AgentAction } from '../../src/shared/agentControl'

const ok = (args: string[]): AgentAction => {
  const parsed = parseAgentArgs(args)
  if (!parsed.ok) throw new Error(parsed.error.message)
  return parsed.action
}
const bad = (args: string[]): string => {
  const parsed = parseAgentArgs(args)
  if (parsed.ok) throw new Error('expected a refusal')
  expect(parsed.error.code).toBe('bad_args')
  return parsed.error.message
}

describe('dawsha agent arguments', () => {
  it('reads every command', () => {
    expect(ok(['list'])).toEqual({ kind: 'list' })
    expect(ok(['skill'])).toEqual({ kind: 'skill' })
    expect(ok(['start', 'codex', '--cwd', 'api', '--name', 'Tests', '--prompt', 'go', '--no-focus'])).toEqual({ kind: 'start', agent: 'codex', cwd: 'api', name: 'Tests', prompt: 'go', focus: false })
    expect(ok(['start', 'claude'])).toEqual({ kind: 'start', agent: 'claude', focus: true })
    expect(ok(['prompt', 'abc-1', 'hello there', '--wait', '--timeout', '5000'])).toEqual({ kind: 'prompt', id: 'abc-1', text: 'hello there', wait: true, timeoutMs: 5000 })
    expect(ok(['wait', 'abc', '--until', 'blocked', '--timeout=2000'])).toEqual({ kind: 'wait', id: 'abc', until: 'blocked', timeoutMs: 2000 })
    expect(ok(['read', 'abc'])).toEqual({ kind: 'read', id: 'abc', lines: 40 })
    expect(ok(['read', 'abc', '--lines', '500'])).toEqual({ kind: 'read', id: 'abc', lines: 500 })
    expect(ok(['close', 'abc'])).toEqual({ kind: 'close', id: 'abc' })
  })

  it('takes prompt text that looks like an option after --', () => {
    expect(ok(['prompt', 'abc', '--wait', '--', '--help me'])).toEqual({ kind: 'prompt', id: 'abc', text: '--help me', wait: true })
  })

  it('refuses unknown commands, agents and options', () => {
    expect(bad([])).toMatch(/needs list/)
    expect(bad(['nuke'])).toMatch(/Unknown agent command/)
    expect(bad(['start', 'bard'])).toMatch(/Unknown agent/)
    expect(bad(['start'])).toMatch(/needs an agent/)
    expect(bad(['start', 'claude', '--sudo'])).toMatch(/Unknown option/)
    expect(bad(['list', 'extra'])).toMatch(/takes no arguments/)
    expect(bad(['read', 'abc', '--wait'])).toMatch(/does not take --wait/)
    expect(bad(['start', 'claude', '--cwd'])).toMatch(/needs a value/)
    expect(bad(['start', 'claude', '--cwd', 'a', '--cwd=b'])).toMatch(/twice/)
  })

  it('checks session ids', () => {
    for (const id of ['', 'a b', '../x', 'a;b', 'x'.repeat(65), '$(id)']) expect(bad(['read', id])).toMatch(/not a session id|needs a session id/)
    expect(bad(['read'])).toMatch(/needs a session id/)
    expect(bad(['close', 'a', 'b'])).toMatch(/Unexpected/)
  })

  it('limits the prompt to 16 KB measured in bytes', () => {
    expect(ok(['prompt', 'abc', 'x'.repeat(PROMPT_MAX_BYTES)]).kind).toBe('prompt')
    expect(bad(['prompt', 'abc', 'x'.repeat(PROMPT_MAX_BYTES + 1)])).toMatch(/larger than 16 KB/)
    expect(bad(['prompt', 'abc', 'é'.repeat(PROMPT_MAX_BYTES / 2 + 1)])).toMatch(/larger than 16 KB/)
    expect(bad(['prompt', 'abc', '   '])).toMatch(/needs the text/)
    expect(bad(['prompt', 'abc'])).toMatch(/needs the text/)
    expect(bad(['prompt', 'abc', 'one', 'two'])).toMatch(/one pair of quotes/)
    expect(bad(['start', 'claude', '--prompt', 'x'.repeat(PROMPT_MAX_BYTES + 1)])).toMatch(/--prompt/)
  })

  it('checks numbers, names and folders', () => {
    expect(bad(['prompt', 'abc', 'hi', '--timeout', '10'])).toMatch(/between/)
    expect(bad(['prompt', 'abc', 'hi', '--timeout', 'soon'])).toMatch(/whole number/)
    expect(bad(['wait', 'abc', '--until', 'sleeping'])).toMatch(/--until idle, blocked or done/)
    expect(bad(['wait', 'abc'])).toMatch(/--until/)
    expect(bad(['read', 'abc', '--lines', '501'])).toMatch(/between 1 and 500/)
    expect(bad(['read', 'abc', '--lines', '0'])).toMatch(/between 1 and 500/)
    expect(bad(['start', 'claude', '--name', 'x'.repeat(61)])).toMatch(/--name/)
    expect(bad(['start', 'claude', '--name', 'line\nbreak'])).toMatch(/--name/)
    expect(bad(['start', 'claude', '--cwd', 'x'.repeat(1025)])).toMatch(/--cwd/)
    expect(bad(['start', 'claude', '--cwd', 'a\u0000b'])).toMatch(/--cwd/)
  })
})
