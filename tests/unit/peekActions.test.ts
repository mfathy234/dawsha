import { beforeEach, describe, expect, it, vi } from 'vitest'

const fixture = vi.hoisted(() => ({
  state: { peek: null as unknown, view: 'grid', focusedId: null as string | null, panes: [{ id: 'p1' }], settings: { agentStatus: { peekAgents: true } } as any },
  focusPane: vi.fn(), focusFromNotification: vi.fn(), answerPermission: vi.fn(() => true), tail: '', toast: vi.fn(), focusTerm: vi.fn()
}))

vi.mock('../../src/renderer/state', () => ({
  store: { state: fixture.state, patch: (patch: Record<string, unknown>) => Object.assign(fixture.state, patch) },
  paneById: (_state: unknown, id: string) => fixture.state.panes.find(p => p.id === id)
}))
vi.mock('../../src/renderer/actions', () => ({
  focusPane: fixture.focusPane, focusPaneFromNotification: fixture.focusFromNotification,
  answerPermission: fixture.answerPermission, permissionTail: () => fixture.tail
}))
vi.mock('../../src/renderer/components/toast', () => ({ toast: fixture.toast }))
vi.mock('../../src/renderer/derive', () => ({ derivePanes: () => [{ pane: fixture.state.panes[0], primaryTabId: 't1', agent: 'claude' }] }))
vi.mock('../../src/renderer/terminals', () => ({ getTerminal: () => ({ focus: fixture.focusTerm }) }))

import { answerPeek, closeAgentPeek, keepPeekAsPane, peekAnswersFor, peekSession } from '../../src/renderer/peekActions'

const PROMPT = ['Bash command', '  ls', 'Do you want to proceed?', '❯ 1. Yes', '  2. No, and tell Claude what to do differently (esc)'].join('\n')

beforeEach(() => {
  vi.clearAllMocks()
  fixture.state.peek = null
  fixture.state.view = 'grid'
  fixture.state.focusedId = null
  fixture.state.settings = { agentStatus: { peekAgents: true } }
  fixture.tail = PROMPT
})

describe('peekSession', () => {
  it('opens the drawer over the layout and leaves focus alone when the setting is on', () => {
    expect(peekSession('p1', 'sidebar')).toBe(true)
    expect(fixture.state.peek).toEqual({ paneId: 'p1', mode: 'drawer', from: 'the sidebar' })
    expect(fixture.focusPane).not.toHaveBeenCalled()
  })

  it('opens the centered sheet from a notification', () => {
    peekSession('p1', 'notification')
    expect(fixture.state.peek).toMatchObject({ mode: 'sheet' })
  })

  it('switches layout as before when the setting is off', () => {
    fixture.state.settings = { agentStatus: { peekAgents: false } }
    expect(peekSession('p1', 'waiting')).toBe(false)
    expect(fixture.state.peek).toBeNull()
    expect(fixture.focusPane).toHaveBeenCalledWith('p1')
    peekSession('p1', 'notification')
    expect(fixture.focusFromNotification).toHaveBeenCalledWith('p1')
  })

  it('just focuses a pane that is already the focused one in the grid', () => {
    fixture.state.focusedId = 'p1'
    expect(peekSession('p1', 'sidebar')).toBe(false)
    expect(fixture.focusPane).toHaveBeenCalledWith('p1')
    fixture.state.view = 'settings'
    expect(peekSession('p1', 'sidebar')).toBe(true)
  })

  it('ignores a pane that no longer exists', () => {
    expect(peekSession('gone', 'board')).toBe(false)
    expect(fixture.state.peek).toBeNull()
  })
})

describe('peek actions', () => {
  it('keeps the peeked session as a pane: closes, then focuses it', () => {
    peekSession('p1', 'sidebar')
    keepPeekAsPane()
    expect(fixture.state.peek).toBeNull()
    expect(fixture.focusPane).toHaveBeenCalledWith('p1')
  })

  it('closes with nothing else changing', () => {
    peekSession('p1', 'board')
    closeAgentPeek()
    expect(fixture.state.peek).toBeNull()
    expect(fixture.focusPane).not.toHaveBeenCalled()
  })

  it('offers quick answers from the parsed prompt only', () => {
    expect(peekAnswersFor('p1').map(a => a.number)).toEqual([1, 2])
    fixture.tail = 'just some output'
    expect(peekAnswersFor('p1')).toEqual([])
  })

  it('sends a quick answer through the approval path as its number', () => {
    peekSession('p1', 'waiting')
    answerPeek(2)
    expect(fixture.answerPermission).toHaveBeenCalledWith('p1', 2)
  })

  it('tells the owner when the prompt can no longer be answered from here', () => {
    fixture.answerPermission.mockReturnValueOnce(false)
    peekSession('p1', 'waiting')
    answerPeek(1)
    expect(fixture.toast).toHaveBeenCalled()
  })
})
