import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const fixture = vi.hoisted(() => {
  const tab = { id: 't', agent: 'claude', label: 'Claude', status: 'running' }
  const pane = { id: 'p', tabs: [tab] }
  return {
    tab, pane, tail: '', title: '', status: 'idle', updatedAt: -1,
    config: { guardApproval: true, promptStartNotice: true, enhancedDetection: true, titleSpinner: true },
    write: vi.fn(), insert: vi.fn(() => ({ flattened: false })), toast: vi.fn(), setup: vi.fn(async (): Promise<{ phase: string } | null> => null),
    state: { panes: [pane], waiting: {} as Record<string, boolean>, attention: {} as Record<string, string>, settings: {} as any },
    listeners: [] as Array<() => void>
  }
})

vi.mock('../../src/renderer/api', () => ({ api: { write: fixture.write, getTerminalSetup: fixture.setup } }))
vi.mock('../../src/renderer/actions', () => ({ persistWorkspace: vi.fn(), saveSettings: vi.fn() }))
vi.mock('../../src/renderer/components/toast', () => ({ toast: fixture.toast }))
vi.mock('../../src/renderer/state', () => ({ store: { state: fixture.state, subscribe: (listener: () => void) => fixture.listeners.push(listener) }, mapTerm: vi.fn() }))
vi.mock('../../src/renderer/derive', () => ({
  derivePanes: () => [{ pane: fixture.pane, title: 'Maya', status: fixture.status }],
  matchAll: () => ({ claude: new Map([['t', { updatedAt: fixture.updatedAt }]]), codex: new Map() }),
  primaryTab: () => fixture.tab
}))
vi.mock('../../src/renderer/terminals', () => ({ getTerminal: () => ({ tailText: () => fixture.tail, insertText: fixture.insert, prompts: { noteInput: vi.fn() } }) }))
vi.mock('../../src/renderer/ptyActivity', () => ({ titleOf: () => fixture.title }))
vi.mock('../../src/renderer/agentDetection', () => ({ detectionOptions: () => ({ enhanced: fixture.config.enhancedDetection, titleSpinner: fixture.config.titleSpinner }) }))
vi.mock('../../src/renderer/transcriptActions', () => ({ sessionIdOf: () => null }))

import { sendChatMessage } from '../../src/renderer/chat/chatActions'
import { initialPromptSetupChanged, noteInitialPrompt, writeSessionInput } from '../../src/renderer/promptInput'
import { observePromptStarts } from '../../src/renderer/promptGuard'
import { sendToSession } from '../../src/renderer/sendToSession'

beforeEach(() => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { setTimeout })
  vi.clearAllMocks()
  fixture.tail = ''; fixture.title = ''; fixture.status = 'idle'; fixture.updatedAt = -1
  fixture.state.settings = { agentStatus: fixture.config }
  fixture.state.waiting = {}; fixture.state.attention = {}
  fixture.config.guardApproval = true; fixture.config.promptStartNotice = true
  fixture.tab.agent = 'claude'
})

afterEach(() => {
  fixture.tab.status = 'exited'
  observePromptStarts()
  fixture.tab.status = 'running'
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

describe('desktop programmatic prompt delivery', () => {
  it('preserves the Mini and broadcast restriction to agent sessions', () => {
    fixture.tab.agent = 'shell'
    expect(sendToSession('p', 'do more')).toContain('agent sessions')
    expect(fixture.insert).not.toHaveBeenCalled()
  })
  it('blocks the initial write with the session name, and never types or presses Enter', () => {
    fixture.state.waiting.p = true
    sendChatMessage('t', 'claude', 'do more')
    vi.advanceTimersByTime(6000)
    expect(fixture.insert).not.toHaveBeenCalled()
    expect(fixture.write).not.toHaveBeenCalled()
    expect(fixture.toast).toHaveBeenCalledWith('Maya is waiting for your approval; answer it first', 'info')
  })

  it('rechecks a newly appeared approval before delayed Enter', () => {
    sendChatMessage('t', 'claude', 'do more')
    fixture.tail = 'Do you want to proceed?\n1. Yes\n3. No'
    vi.advanceTimersByTime(6000)
    expect(fixture.insert).toHaveBeenCalledWith('do more')
    expect(fixture.write).not.toHaveBeenCalled()
    expect(fixture.toast).toHaveBeenCalledTimes(1)
  })

  it('allows the guard to be disabled and notices a silent actual submission', () => {
    fixture.config.guardApproval = false
    sendChatMessage('t', 'claude', 'do more')
    vi.advanceTimersByTime(50)
    expect(fixture.write).toHaveBeenCalledWith('t', '\r')
    expect(fixture.toast).not.toHaveBeenCalled()
    vi.advanceTimersByTime(5000)
    expect(fixture.toast).toHaveBeenCalledWith('Maya did not start; check the pane', 'info')
  })

  it('cancels the notice after a short working title transition', () => {
    sendChatMessage('t', 'claude', 'do more')
    vi.advanceTimersByTime(50)
    fixture.title = '⠋ Working'
    observePromptStarts()
    fixture.title = 'Claude Code'
    observePromptStarts()
    vi.advanceTimersByTime(5000)
    expect(fixture.toast).not.toHaveBeenCalled()
  })

  it('guards delayed startup/onboarding text and never watches an inserted draft', () => {
    fixture.state.waiting.p = true
    expect(writeSessionInput('t', 'starter draft')).toBe(false)
    fixture.state.waiting.p = false
    expect(writeSessionInput('t', 'starter draft')).toBe(true)
    fixture.toast.mockClear()
    vi.advanceTimersByTime(6000)
    expect(fixture.toast).not.toHaveBeenCalled()
    expect(fixture.write).toHaveBeenCalledExactlyOnceWith('t', 'starter draft')
  })

  it('respects the separate start-notice setting', () => {
    fixture.config.promptStartNotice = false
    sendChatMessage('t', 'claude', 'do more')
    vi.advanceTimersByTime(6000)
    expect(fixture.write).toHaveBeenCalledWith('t', '\r')
    expect(fixture.toast).not.toHaveBeenCalled()
  })

  it('counts a fresh busy transcript but ignores stale startup activity', () => {
    fixture.status = 'busy'
    sendChatMessage('t', 'claude', 'first')
    vi.advanceTimersByTime(5050)
    expect(fixture.toast).toHaveBeenCalledWith('Maya did not start; check the pane', 'info')
    fixture.toast.mockClear()
    sendChatMessage('t', 'claude', 'second')
    vi.advanceTimersByTime(50)
    fixture.updatedAt = Date.now()
    observePromptStarts()
    vi.advanceTimersByTime(5000)
    expect(fixture.toast).not.toHaveBeenCalled()
  })

  it('starts the initial prompt notice only after worktree setup launches the agent', async () => {
    fixture.setup.mockResolvedValueOnce({ phase: 'running' })
    await noteInitialPrompt('t')
    vi.advanceTimersByTime(6000)
    expect(fixture.toast).not.toHaveBeenCalled()
    initialPromptSetupChanged('t', null)
    vi.advanceTimersByTime(4999)
    expect(fixture.toast).not.toHaveBeenCalled()
    vi.advanceTimersByTime(1)
    expect(fixture.toast).toHaveBeenCalledWith('Maya did not start; check the pane', 'info')
  })
})
