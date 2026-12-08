import { beforeEach, expect, it, vi } from 'vitest'
import { initialState, store } from '../../src/renderer/state'
import * as folderRestore from '../../src/renderer/restoreFolder'

const { checkFolder, pickFolder, updateSettings } = vi.hoisted(() => ({ checkFolder: vi.fn(), pickFolder: vi.fn(), updateSettings: vi.fn() }))
vi.mock('../../src/renderer/api', () => ({ api: { checkFolder, pickFolder, updateSettings } }))

beforeEach(() => {
  vi.stubGlobal('requestAnimationFrame', vi.fn())
  const state = initialState()
  state.settings.projects = [{ id: 'api', name: 'API', folder: 'C:/missing/project', defaultAgent: 'claude' }]
  state.panes = [{ id: 'pane', projectId: 'api', activeTabId: 'tab', fontSize: 14, tabs: [{ id: 'tab', agent: 'claude', label: 'Task', startedAt: 0, status: 'starting', sessionId: 'saved-session' }] }]
  store.set(() => state)
  checkFolder.mockReset().mockResolvedValue({ ok: false, error: 'Missing' })
  pickFolder.mockReset()
  updateSettings.mockReset().mockImplementation(patch => Promise.resolve({ ...store.state.settings, ...patch }))
})

it('retains a missing pane and its session while blocking launch in its missing path', async () => {
  expect(await folderRestore.guardPaneFolder('pane')).toBe(false)
  expect(store.state.panes[0]).toMatchObject({ missingFolder: 'C:/missing/project', tabs: [{ sessionId: 'saved-session', status: 'exited' }] })
  expect(store.state.settings.projects[0].folder).toBe('C:/missing/project')
  expect(checkFolder).toHaveBeenCalledWith('C:/missing/project')
})

it('checks the saved worktree override instead of silently using the project folder', async () => {
  store.set(state => ({ ...state, panes: state.panes.map(pane => ({ ...pane, folder: 'C:/missing/worktree' })) }))
  expect(await folderRestore.guardPaneFolder('pane')).toBe(false)
  expect(store.state.panes[0].missingFolder).toBe('C:/missing/worktree')
})

it('continues legacy launch behavior when keepMissingFolders is disabled', async () => {
  store.set(state => ({ ...state, settings: { ...state.settings, agentStatus: { ...state.settings.agentStatus, keepMissingFolders: false } } }))
  expect(await folderRestore.guardPaneFolder('pane')).toBe(true)
  expect(checkFolder).not.toHaveBeenCalled()
  expect(store.state.panes[0].missingFolder).toBeUndefined()
})

it('allows existing folders without changing the saved pane', async () => {
  checkFolder.mockResolvedValue({ ok: true })
  expect(await folderRestore.guardPaneFolder('pane')).toBe(true)
  expect(store.state.panes[0].missingFolder).toBeUndefined()
})

it('clears the missing-folder notice after the saved folder reappears', async () => {
  await folderRestore.guardPaneFolder('pane')
  checkFolder.mockResolvedValue({ ok: true })
  expect(await folderRestore.guardPaneFolder('pane')).toBe(true)
  expect(store.state.panes[0].missingFolder).toBeUndefined()
})

it('locates a moved project while preserving its conversations', async () => {
  await folderRestore.guardPaneFolder('pane')
  pickFolder.mockResolvedValue('D:/moved/project')
  checkFolder.mockResolvedValue({ ok: true })
  expect(await folderRestore.choosePaneFolder('pane')).toEqual(['pane'])
  expect(store.state.settings.projects[0].folder).toBe('D:/moved/project')
  expect(store.state.panes[0].missingFolder).toBeUndefined()
  expect(store.state.panes[0].tabs[0].sessionId).toBe('saved-session')
})

it('replaces a missing worktree path without changing the project root', async () => {
  store.set(state => ({ ...state, panes: state.panes.map(pane => ({ ...pane, folder: 'C:/missing/worktree' })) }))
  await folderRestore.guardPaneFolder('pane')
  pickFolder.mockResolvedValue('D:/moved/worktree')
  checkFolder.mockResolvedValue({ ok: true })
  await folderRestore.choosePaneFolder('pane')
  expect(store.state.settings.projects[0].folder).toBe('C:/missing/project')
  expect(store.state.panes[0].folder).toBe('D:/moved/worktree')
})

it('keeps the missing pane when the native folder picker is cancelled', async () => {
  await folderRestore.guardPaneFolder('pane')
  pickFolder.mockResolvedValue(null)
  expect(await folderRestore.choosePaneFolder('pane')).toEqual([])
  expect(store.state.panes[0].missingFolder).toBe('C:/missing/project')
})
