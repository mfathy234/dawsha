import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { AgentControl, forwardLimit } from '../../src/main/agentControl'
import { checkStartFolder } from '../../src/main/agentControlFolder'
import { PaneRegistry } from '../../src/main/paneRegistry'
import { defaultAgentStatus } from '../../src/shared/settingsSchema'
import type { CliCommand, CliReply, CliRequest } from '../../src/shared/cli'

let root: string
let work: string
let project: string
let outside: string

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'dwrun-agentctl-'))
  work = join(root, 'work')
  project = join(root, 'project')
  outside = join(root, 'outside')
  for (const dir of [work, join(work, 'api'), project, join(project, 'src'), outside]) mkdirSync(dir, { recursive: true })
  writeFileSync(join(root, 'file.txt'), 'x')
})
afterEach(() => rmSync(root, { recursive: true, force: true }))

function harness(agentStatus = { ...defaultAgentStatus(), agentControl: true }) {
  const panes = new PaneRegistry('/app/dawsha')
  const env = panes.environment({ paneId: 'pane-1', ptyId: 'tab-1', agent: 'claude', cwd: work })
  const forwarded: { command: CliCommand; limit: number }[] = []
  const logs: string[] = []
  let now = 0
  const answer: CliReply = { ok: true, exit: 0, out: JSON.stringify({ ok: true, result: [{ id: 'pane-1' }] }) }
  const control = new AgentControl({
    settings: () => ({ agentStatus, projects: [{ folder: project }] }),
    panes,
    forward: async (command, limit) => { forwarded.push({ command, limit }); return answer },
    log: (message) => logs.push(message),
    now: () => now
  })
  const request = (args: string[], over: Partial<CliRequest> = {}): CliRequest => ({ args: ['agent', ...args], cwd: work, pane: { id: env.DAWSHA_PANE_ID, token: env.DAWSHA_PANE_TOKEN }, ...over })
  const run = async (args: string[], over: Partial<CliRequest> = {}) => {
    const reply = await control.handle(request(args, over))
    let body = {} as { ok: boolean; result?: unknown; error?: { code: string; message: string } }
    try { body = JSON.parse(reply.out) } catch { /* text reply for a terminal */ }
    return { reply, body }
  }
  return { run, forwarded, logs, panes, advance: (ms: number) => { now += ms }, env }
}

describe('agent control requests', () => {
  it('answers agent_control_off with a hint, even to a valid pane', async () => {
    const { run, forwarded } = harness({ ...defaultAgentStatus(), agentControl: false })
    const { reply, body } = await run(['list'])
    expect(reply.exit).toBe(1)
    expect(body).toEqual({ ok: false, error: { code: 'agent_control_off', message: expect.stringContaining('Settings > Agent status') } })
    expect(forwarded).toHaveLength(0)
  })

  it('answers agent_control_off before it looks at the credentials', async () => {
    const { run } = harness({ ...defaultAgentStatus(), agentControl: false })
    expect((await run(['list'], { pane: undefined })).body.error?.code).toBe('agent_control_off')
  })

  it('refuses a request with no pane, a wrong id or a wrong secret', async () => {
    const { run, forwarded, env } = harness()
    expect((await run(['list'], { pane: undefined })).body.error?.code).toBe('unauthorized')
    expect((await run(['list'], { pane: { id: 'pane-1', token: 'wrong' } })).body.error?.code).toBe('unauthorized')
    expect((await run(['list'], { pane: { id: 'pane-9', token: env.DAWSHA_PANE_TOKEN } })).body.error?.code).toBe('unauthorized')
    expect(forwarded).toHaveLength(0)
  })

  it('refuses a pane whose terminal has ended', async () => {
    const { run, panes } = harness()
    panes.release('tab-1')
    expect((await run(['list'])).body.error?.code).toBe('unauthorized')
  })

  it('logs a wrong secret at most once a minute', async () => {
    const { run, logs, advance } = harness()
    for (let i = 0; i < 4; i += 1) await run(['list'], { pane: { id: 'pane-1', token: 'x' } })
    expect(logs).toHaveLength(1)
    advance(61_000)
    await run(['list'], { pane: { id: 'pane-1', token: 'x' } })
    expect(logs).toHaveLength(2)
  })

  it('refuses an agent that is not in the allowed list, and a shell', async () => {
    const off = harness({ ...defaultAgentStatus(), agentControl: true, agentControlClaude: false })
    const refused = await off.run(['list'])
    expect(refused.body.error?.code).toBe('agent_not_allowed')
    expect(off.logs[0]).toContain('not allowed')
    const shell = harness()
    const token = shell.panes.environment({ paneId: 'sh', ptyId: 'sh-tab', agent: 'shell', cwd: work })
    expect((await shell.run(['list'], { pane: { id: 'sh', token: token.DAWSHA_PANE_TOKEN } })).body.error?.code).toBe('agent_not_allowed')
  })

  it('checks Gemini against its own switch, off by default', async () => {
    const h = harness()
    const env = h.panes.environment({ paneId: 'g', ptyId: 'g-tab', agent: 'gemini', cwd: work })
    expect((await h.run(['list'], { pane: { id: 'g', token: env.DAWSHA_PANE_TOKEN } })).body.error?.code).toBe('agent_not_allowed')
    const on = harness({ ...defaultAgentStatus(), agentControl: true, agentControlGemini: true })
    const e2 = on.panes.environment({ paneId: 'g', ptyId: 'g-tab', agent: 'gemini', cwd: work })
    expect((await on.run(['list'], { pane: { id: 'g', token: e2.DAWSHA_PANE_TOKEN } })).body.ok).toBe(true)
  })

  it('refuses bad arguments without sending anything to a pane', async () => {
    const { run, forwarded } = harness()
    expect((await run(['prompt', '../x', 'hi'])).body.error?.code).toBe('bad_args')
    expect((await run(['start', 'bard'])).body.error?.code).toBe('bad_args')
    expect(forwarded).toHaveLength(0)
  })

  it('forwards a good command with the caller the registry vouches for', async () => {
    const { run, forwarded } = harness()
    const { reply, body } = await run(['list'])
    expect(reply).toMatchObject({ ok: true, exit: 0 })
    expect(body.ok).toBe(true)
    expect(forwarded[0].command).toEqual({ kind: 'agent-control', caller: { paneId: 'pane-1', ptyId: 'tab-1', agent: 'claude', cwd: work }, action: { kind: 'list' } })
  })

  it('prints the skill without asking a pane', async () => {
    const { run, forwarded } = harness()
    const { body } = await run(['skill'])
    expect(String(body.result)).toContain('DAWSHA_ENV=1')
    expect(forwarded).toHaveLength(0)
  })

  it('prints text instead of JSON for a terminal', async () => {
    const { run } = harness({ ...defaultAgentStatus(), agentControl: false })
    const reply = await (async () => (await run(['list'], { tty: true })).reply)()
    expect(reply.out).toMatch(/^error agent_control_off: /)
  })

  it('rate limits starts to 5 a minute per pane', async () => {
    const { run, forwarded, advance } = harness()
    for (let i = 0; i < 5; i += 1) expect((await run(['start', 'codex'])).body.ok).toBe(true)
    const sixth = await run(['start', 'codex'])
    expect(sixth.body.error?.code).toBe('rate_limited')
    expect(forwarded).toHaveLength(5)
    advance(61_000)
    expect((await run(['start', 'codex'])).body.ok).toBe(true)
  })

  it('rate limits prompts to 30 a minute per pane', async () => {
    const { run } = harness()
    for (let i = 0; i < 30; i += 1) expect((await run(['prompt', 'abc', 'hi'])).body.ok).toBe(true)
    expect((await run(['prompt', 'abc', 'hi'])).body.error?.code).toBe('rate_limited')
  })

  it('turns an unreadable window answer into dawsha_unavailable', async () => {
    const panes = new PaneRegistry()
    const env = panes.environment({ paneId: 'p', ptyId: 't', agent: 'codex', cwd: work })
    const control = new AgentControl({ settings: () => ({ agentStatus: { ...defaultAgentStatus(), agentControl: true }, projects: [] }), panes, forward: async () => ({ ok: false, exit: 1, out: 'dawsha: Dawsha did not answer in time.' }), log: () => undefined })
    const reply = await control.handle({ args: ['agent', 'list'], cwd: work, pane: { id: 'p', token: env.DAWSHA_PANE_TOKEN } })
    expect(JSON.parse(reply.out).error).toEqual({ code: 'dawsha_unavailable', message: 'Dawsha did not answer in time.' })
  })

  it('checks the folder of a start in main, before the window sees it', async () => {
    const { run, forwarded } = harness()
    expect((await run(['start', 'claude', '--cwd', outside])).body.error?.code).toBe('invalid_cwd')
    expect((await run(['start', 'claude', '--cwd', join(root, 'missing')])).body.error?.code).toBe('invalid_cwd')
    expect((await run(['start', 'claude', '--cwd', join(root, 'file.txt')])).body.error?.code).toBe('invalid_cwd')
    expect(forwarded).toHaveLength(0)
    expect((await run(['start', 'claude', '--cwd', 'api'])).body.ok).toBe(true)
    expect(forwarded[0].command).toMatchObject({ action: { kind: 'start', cwd: join(work, 'api') } })
    expect((await run(['start', 'claude', '--cwd', join(project, 'src')])).body.ok).toBe(true)
  })

  it('gives each command a time limit that covers the approval and the wait', () => {
    expect(forwardLimit({ kind: 'list' })).toBe(30_000)
    expect(forwardLimit({ kind: 'start', agent: 'codex', focus: true })).toBe(165_000)
    expect(forwardLimit({ kind: 'prompt', id: 'a', text: 'x', wait: false })).toBe(140_000)
    expect(forwardLimit({ kind: 'prompt', id: 'a', text: 'x', wait: true, timeoutMs: 10_000 })).toBe(150_000)
    expect(forwardLimit({ kind: 'wait', id: 'a', until: 'idle', timeoutMs: 1000 })).toBe(16_000)
  })
})

describe('start folder', () => {
  it('uses the caller folder when none is asked for', () => {
    expect(checkStartFolder(undefined, work, work, [])).toEqual({ ok: true, cwd: work })
  })

  it('accepts a folder inside the caller folder or a project, and refuses the rest', () => {
    expect(checkStartFolder('api', work, work, [])).toEqual({ ok: true, cwd: join(work, 'api') })
    expect(checkStartFolder(join(project, 'src'), work, work, [project]).ok).toBe(true)
    expect(checkStartFolder(project, work, work, [])).toMatchObject({ ok: false })
    expect(checkStartFolder('..', work, work, [])).toMatchObject({ ok: false })
    expect(checkStartFolder('../outside', work, work, [project])).toMatchObject({ ok: false })
    expect(checkStartFolder(join(work, 'api', '..', '..', 'outside'), work, work, [project])).toMatchObject({ ok: false })
  })
})
