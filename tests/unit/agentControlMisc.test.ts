import { describe, expect, it } from 'vitest'
import { isCliRequest } from '../../src/main/cliServer'
import { errorEnvelope, okEnvelope } from '../../src/shared/agentControl'
import { humanReply, renderReply } from '../../src/shared/agentControlFormat'
import { canReadWithoutAsking, insertBeside, projectForFolder } from '../../src/shared/agentControlPanes'
import { AGENT_CONTROL_POWERS } from '../../src/shared/agentStatusGroups'
import { AGENT_CONTROL_OPTION_KEYS, defaultSettings, migrateSettings } from '../../src/shared/settingsSchema'
import { normalizePath } from '../../src/shared/sessionMatch'

describe('cli request with pane credentials', () => {
  const base = { args: ['agent', 'list'], cwd: '/w' }
  it('accepts credentials and the tty flag', () => {
    expect(isCliRequest({ ...base, pane: { id: 'a', token: 'b' }, tty: true })).toBe(true)
    expect(isCliRequest(base)).toBe(true)
  })
  it('refuses malformed or oversized credentials', () => {
    expect(isCliRequest({ ...base, pane: 'x' })).toBe(false)
    expect(isCliRequest({ ...base, pane: { id: 1, token: 'b' } })).toBe(false)
    expect(isCliRequest({ ...base, pane: { id: 'a', token: 'x'.repeat(201) } })).toBe(false)
    expect(isCliRequest({ ...base, tty: 'yes' })).toBe(false)
  })
})

describe('agent control replies', () => {
  const list = okEnvelope([
    { id: 'p1', name: 'Platforms', agent: 'claude', state: 'working', cwd: '/w', openedBy: null, self: true },
    { id: 'p2', name: 'Billing', agent: 'codex', state: 'idle', cwd: '/w/api', openedBy: { id: 'p1', name: 'Claude (Platforms)', agent: 'claude' } }
  ])

  it('prints JSON unless a person is reading', () => {
    expect(JSON.parse(renderReply('list', list, false))).toEqual(list)
    expect(JSON.parse(renderReply(null, errorEnvelope('agent_blocked', 'x'), false))).toEqual({ ok: false, error: { code: 'agent_blocked', message: 'x' } })
  })

  it('prints a table for a person', () => {
    const text = humanReply('list', list)
    expect(text.split('\n')[0]).toMatch(/^ID\s+NAME\s+AGENT\s+STATE\s+OPENED BY\s+CWD$/)
    expect(text).toMatch(/p1 \(you\)\s+Platforms\s+claude\s+working\s+-/)
    expect(text).toMatch(/p2\s+Billing\s+codex\s+idle\s+claude p1\s+\/w\/api/)
  })

  it('prints errors, reads and waits in words', () => {
    expect(humanReply('prompt', errorEnvelope('agent_prompt_stalled', 'did not start'))).toBe('error agent_prompt_stalled: did not start')
    expect(humanReply('read', okEnvelope({ text: 'line' }))).toBe('line')
    expect(humanReply('wait', okEnvelope({ state: 'idle' }))).toBe('State: idle')
    expect(humanReply('start', okEnvelope({ id: 'p9' }))).toBe('Started pane p9')
    expect(humanReply('list', okEnvelope([]))).toBe('No sessions.')
  })
})

describe('where a new pane goes', () => {
  it('opens right after the caller, or at the end', () => {
    const panes = [{ id: 'a' }, { id: 'b' }, { id: 'c' }]
    expect(insertBeside(panes, 'a', { id: 'n' }).map((p) => p.id)).toEqual(['a', 'n', 'b', 'c'])
    expect(insertBeside(panes, 'c', { id: 'n' }).map((p) => p.id)).toEqual(['a', 'b', 'c', 'n'])
    expect(insertBeside(panes, 'gone', { id: 'n' }).map((p) => p.id)).toEqual(['a', 'b', 'c', 'n'])
    expect(panes).toHaveLength(3)
  })

  it('picks the deepest project that holds the folder', () => {
    const projects = [{ folder: 'C:\\Work' }, { folder: 'C:\\Work\\api' }, { folder: 'C:\\Other' }]
    expect(projectForFolder(projects, 'c:/work/api/src', normalizePath)).toBe(projects[1])
    expect(projectForFolder(projects, 'C:\\Work\\web', normalizePath)).toBe(projects[0])
    expect(projectForFolder(projects, 'C:\\Workshop', normalizePath)).toBeNull()
  })
})

describe('agent control settings', () => {
  it('defaults: control off, Claude and Codex allowed, both questions on', () => {
    const status = defaultSettings().agentStatus
    expect(status).toMatchObject({ agentControl: false, agentControlClaude: true, agentControlCodex: true, agentControlGemini: false, agentControlAskOpen: true, agentControlAskPrompt: true })
    expect(AGENT_CONTROL_OPTION_KEYS).toHaveLength(5)
  })

  it('keeps Gemini off unless explicitly true and the questions on unless explicitly false', () => {
    const migrated = migrateSettings({ agentStatus: { agentControlGemini: 'yes', agentControlAskOpen: 'no', agentControlAskPrompt: false, agentControlClaude: false } }).agentStatus
    expect(migrated).toMatchObject({ agentControlGemini: false, agentControlAskOpen: true, agentControlAskPrompt: false, agentControlClaude: false })
    expect(migrateSettings({ agentStatus: { agentControlGemini: true } }).agentStatus.agentControlGemini).toBe(true)
  })
})

describe('reading another session', () => {
  const caller = { id: 'a', isShell: false, projectId: 'p1', openedByPaneId: null }
  it('is free for a pane the caller opened or one in its own project', () => {
    expect(canReadWithoutAsking(caller, { id: 'b', isShell: false, projectId: 'p2', openedByPaneId: 'a' })).toBe(true)
    expect(canReadWithoutAsking(caller, { id: 'c', isShell: false, projectId: 'p1', openedByPaneId: null })).toBe(true)
  })
  it('needs approval for any other pane, also when neither has a project', () => {
    expect(canReadWithoutAsking(caller, { id: 'd', isShell: false, projectId: 'p2', openedByPaneId: null })).toBe(false)
    expect(canReadWithoutAsking({ ...caller, projectId: null }, { id: 'e', isShell: false, projectId: null, openedByPaneId: null })).toBe(false)
  })
  it('tells the person that reading is one of the powers', () => {
    expect(AGENT_CONTROL_POWERS.join(' ')).toMatch(/read/)
  })
})
