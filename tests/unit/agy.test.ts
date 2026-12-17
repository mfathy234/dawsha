import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, it } from 'vitest'
import { AgyChatReader } from '../../src/main/chatLog/agyReader'
import { agentArgs, launchSpec } from '../../src/main/agentLaunch'
import { locateAgy, setAgyPathOverride } from '../../src/main/agyInstall'
import { workerArgs } from '../../src/main/missions/provider'
import { AGENTS, AGENT_MARKS, AGENT_NAMES, FULL_ACCESS_FLAGS } from '../../src/shared/agents'
import { AGY_STATE_LABELS, agyState, type ToolReport } from '../../src/shared/agentTools'
import { agyArgs, agyLimitWindows, agyResetMs, agyTail, agyUserText, parseAgyHistory, parseAgyUsage } from '../../src/shared/agySession'
import { parsePermissionDetail, detectPermissionPrompt } from '../../src/shared/permissionPrompt'
import { parseInventory } from '../../src/shared/inventoryParse'
import { migrateSettings } from '../../src/shared/settingsSchema'
import type { ChatMessage, ChatNotice, ChatTool } from '../../src/shared/chatLog'

const lines = (...records: unknown[]): string => records.map((r) => JSON.stringify(r)).join('\n') + '\n'
const AT = '2026-12-17T10:00:00.000Z'
const transcript = lines(
  { step_index: 0, source: 'USER_EXPLICIT', type: 'USER_INPUT', status: 'DONE', created_at: AT, content: '<USER_REQUEST>\nFix the login\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nnow\n</ADDITIONAL_METADATA>' },
  { step_index: 1, source: 'MODEL', type: 'PLANNER_RESPONSE', status: 'DONE', created_at: AT, model: 'gemini-4-hydrogen-high', thinking: 'Look at the tests', content: 'Running the tests.', tool_calls: [{ name: 'run_command', args: { CommandLine: '"npm test"', toolSummary: '"Run tests"' } }] },
  { step_index: 2, source: 'MODEL', type: 'GENERIC', status: 'DONE', created_at: AT, content: 'Created At: x\nCompleted At: y\n24 passed' },
  { step_index: 3, source: 'MODEL', type: 'ERROR_MESSAGE', status: 'DONE', created_at: AT, error: 'API error (attempt 2): transport error' },
  { step_index: 4, source: 'MODEL', type: 'PLANNER_RESPONSE', status: 'DONE', created_at: AT, model: 'gemini-4-hydrogen-high', content: 'All green.' }
)

describe('agy registry', () => {
  it('is the third agent with its mark and full-access flag', () => {
    expect(AGENTS).toEqual(['claude', 'codex', 'agy'])
    expect(AGENT_NAMES.agy).toBe('Antigravity')
    expect(AGENT_MARKS.agy).toBe('A')
    expect(FULL_ACCESS_FLAGS.agy).toBe('--dangerously-skip-permissions')
  })

  it('loads settings saved before agy existed', () => {
    const settings = migrateSettings({ version: 2, fullAccess: { claude: true, codex: false } })
    expect(settings.fullAccess.agy).toBe(true)
    expect(settings.agyPath).toBe('')
  })
})

describe('agy session text', () => {
  it('strips the request wrapper and metadata, and decodes tool arguments', () => {
    expect(agyUserText('<USER_REQUEST>\nhello\n</USER_REQUEST><ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>')).toBe('hello')
    expect(agyUserText('plain<USER_SETTINGS_CHANGE>x</USER_SETTINGS_CHANGE>')).toBe('plain')
    expect(agyArgs({ Path: '"C:\\\\a.ts"', Lines: 4 })).toEqual({ Path: 'C:\\a.ts', Lines: 4 })
  })

  it('reads history lines that carry a conversation id', () => {
    const history = lines({ display: 'first', timestamp: 1 }, { display: 'first', timestamp: 2, workspace: '/w', conversationId: 'abc-1' }, { display: 'later', timestamp: 3, workspace: '/w', conversationId: 'abc-1' })
    expect(parseAgyHistory(history)).toEqual([{ conversationId: 'abc-1', workspace: '/w', display: 'first', at: 3 }])
  })

  it('says busy while a tool call waits and idle after the final answer', () => {
    const open = transcript.split('\n').slice(0, 2).join('\n')
    expect(agyTail(open, 1000, 2000).status).toBe('busy')
    expect(agyTail(transcript, 1000, 2000)).toMatchObject({ status: 'idle', model: 'gemini-4-hydrogen-high', headless: false })
    expect(agyTail(open, 0, 60 * 60_000).status).toBe('idle')
  })
})

describe('agy limits', () => {
  it('reads the usage rows and the reset time of a quota error', () => {
    const rows = parseAgyUsage('Gemini Models\tWeekly Limit Remaining\t0%\t2026-12-24T16:00:01Z\n')
    expect(rows).toEqual([{ name: 'Gemini Models', remainingPct: 0, window: 'Weekly Limit', resetsAt: Date.parse('2026-12-24T16:00:01Z') }])
    expect(agyLimitWindows(rows)[0]).toMatchObject({ percent: 100, label: 'week' })
    expect(agyResetMs('RESOURCE_EXHAUSTED (code 429) ... Resets in 167h11m39s')).toBe((167 * 3600 + 11 * 60 + 39) * 1000)
    expect(agyResetMs('no reset here')).toBeNull()
    expect(parseAgyUsage('Sign in required')).toEqual([])
  })
})

describe('AgyChatReader', () => {
  it('draws the request, the tool with its output, and skips retry noise', () => {
    const reader = new AgyChatReader('/work')
    reader.feed(transcript)
    const items = reader.items()
    const messages = items.filter((item): item is ChatMessage => item.kind === 'message')
    expect(messages.map((m) => [m.role, m.text])).toEqual([['user', 'Fix the login'], ['agent', 'Running the tests.'], ['agent', 'All green.']])
    const tools = items.filter((item): item is ChatTool => item.kind === 'tool')
    expect(tools.some((tool) => tool.output.includes('24 passed'))).toBe(true)
    expect(items.some((item) => item.kind === 'notice')).toBe(false)
  })

  it('turns a quota error into a limit card with its reset time', () => {
    const reader = new AgyChatReader('/work')
    reader.feed(lines({ step_index: 5, source: 'MODEL', type: 'ERROR_MESSAGE', status: 'DONE', created_at: AT, error: 'RESOURCE_EXHAUSTED (code 429): Resets in 2h0m0s' }))
    const notice = reader.items().find((item): item is ChatNotice => item.kind === 'notice')
    expect(notice?.notice).toBe('limit')
  })
})

describe('agy launch', () => {
  const dirs: string[] = []
  afterEach(() => {
    delete process.env.DAWSHA_AGY_COMMAND
    setAgyPathOverride('')
    for (const dir of dirs.splice(0)) rmSync(dir, { recursive: true, force: true })
  })

  it('resumes with -r, continues with -c and sends a first prompt with -i', () => {
    expect(agentArgs({ agent: 'agy', resume: true, sessionId: 'abc' }, false)).toEqual(['-r', 'abc'])
    expect(agentArgs({ agent: 'agy', resume: true }, false)).toEqual(['-c'])
    expect(agentArgs({ agent: 'agy', resume: false }, false)).toEqual([])
  })

  it('uses DAWSHA_AGY_COMMAND, then the saved path', () => {
    const dir = mkdtempSync(join(tmpdir(), 'agy-'))
    dirs.push(dir)
    const exe = join(dir, process.platform === 'win32' ? 'agy.exe' : 'agy')
    writeFileSync(exe, '')
    setAgyPathOverride(exe)
    expect(locateAgy(process.platform, { PATH: '' })).toMatchObject({ file: exe, source: 'setting' })
    process.env.DAWSHA_AGY_COMMAND = exe
    expect(locateAgy(process.platform, { PATH: '', DAWSHA_AGY_COMMAND: exe })?.source).toBe('env')
    const spec = launchSpec({ id: 't', agent: 'agy', cwd: dir, resume: true, sessionId: 'abc', cols: 80, rows: 24 })
    expect(spec).toMatchObject({ file: exe, args: [] })
  })

  it('runs a Mission worker printing text in plan mode inside agy sandbox', () => {
    expect(workerArgs({ id: 'agy-reviewer', provider: 'agy' })).toEqual(expect.arrayContaining(['--mode', 'plan', '--sandbox']))
    expect(() => workerArgs({ id: 'x', provider: 'agy', model: '--bad' })).toThrow()
  })
})

describe('agy settings row', () => {
  const report = (patch: Partial<ToolReport>): ToolReport => ({ agent: 'agy', installed: '1.6.0', present: true, latest: null, latestFailed: false, installKind: null, ...patch })

  it('names the four states', () => {
    expect(AGY_STATE_LABELS[agyState(report({ onPath: true, signedIn: true }))]).toBe('Ready')
    expect(AGY_STATE_LABELS[agyState(report({ onPath: false, signedIn: true }))]).toBe('Found, not on PATH')
    expect(AGY_STATE_LABELS[agyState(report({ onPath: true, signedIn: false }))]).toBe('Sign in needed')
    expect(AGY_STATE_LABELS[agyState(report({ present: false, installed: null }))]).toBe('Not installed')
  })
})

describe('agy prompts and inventory', () => {
  const ASK = ['Run this command?', 'npm install left-pad', '> Yes, allow once', '  Yes, allow for this task', '  No, deny', '', '  ↑/↓ Navigate · enter Confirm'].join('\n')
  const IDLE = ['──────', '> ', '──────', '? for shortcuts      auto · Gemini 4 Hydrogen · high'].join('\n')

  it('blocks on an approval, names the command, and is idle at the prompt', () => {
    expect(detectPermissionPrompt(ASK, 'agy', true)).toBe(true)
    expect(detectPermissionPrompt(IDLE, 'agy', true)).toBe(false)
    expect(parsePermissionDetail(ASK)).toMatchObject({ tool: 'Bash', target: 'npm install left-pad' })
  })

  it('lists the commands an agy transcript ran', () => {
    const inventory = parseInventory('agy', transcript)
    expect(inventory.commands.count).toBe(1)
  })
})
