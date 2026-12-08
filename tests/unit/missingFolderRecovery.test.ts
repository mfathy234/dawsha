import { beforeEach, expect, it, vi } from 'vitest'
import { initialState, store } from '../../src/renderer/state'
import { MissingFolderNotice } from '../../src/renderer/components/missingFolder'
import { guardPaneFolder } from '../../src/renderer/restoreFolder'

const { checkFolder, pickFolder, updateSettings, launch, buttons } = vi.hoisted(() => ({
  checkFolder: vi.fn(), pickFolder: vi.fn(), updateSettings: vi.fn(), launch: vi.fn(),
  buttons: new Map<string, () => void>()
}))
vi.mock('../../src/renderer/api', () => ({ api: { checkFolder, pickFolder, updateSettings } }))
vi.mock('../../src/renderer/actions', () => ({ launch, closePane: vi.fn(), persistWorkspace: vi.fn() }))
vi.mock('../../src/renderer/components/toast', () => ({ toast: vi.fn() }))
vi.mock('../../src/renderer/dom', () => ({ h: (tag: string, attributes: Record<string, unknown>, ...children: unknown[]) => {
  if (tag === 'button') buttons.set(String(children[0]), attributes.onClick as () => void)
  return { hidden: false, textContent: '' }
} }))

beforeEach(() => {
  vi.stubGlobal('requestAnimationFrame', vi.fn())
  launch.mockReset()
  buttons.clear()
  const state = initialState()
  state.settings.projects = [{ id: 'api', name: 'API', folder: 'C:/deleted', defaultAgent: 'claude' }]
  state.panes = [{ id: 'pane', projectId: 'api', activeTabId: 'held', fontSize: 14, tabs: [
    { id: 'live', agent: 'claude', label: 'Still running', startedAt: 0, status: 'running', pid: 10, sessionId: 'live-conversation' },
    { id: 'held', agent: 'claude', label: 'Restore me', startedAt: 0, status: 'starting', sessionId: 'held-conversation' }
  ] }]
  store.set(() => state)
  checkFolder.mockReset().mockResolvedValue({ ok: false, error: 'Missing' })
  pickFolder.mockReset().mockResolvedValue('D:/located')
  updateSettings.mockReset().mockImplementation(patch => Promise.resolve({ ...store.state.settings, ...patch }))
})

it('choosing a folder resumes held tabs and leaves an already running tab alone', async () => {
  await guardPaneFolder('pane')
  expect(store.state.panes[0].tabs.map(tab => tab.status)).toEqual(['running', 'exited'])
  checkFolder.mockResolvedValue({ ok: true })
  new MissingFolderNotice('pane')
  buttons.get('Choose folder')!()
  await vi.waitFor(() => expect(launch).toHaveBeenCalled())
  expect(launch.mock.calls).toEqual([['pane', 'held', true]])
  expect(store.state.panes[0].tabs[0]).toMatchObject({ status: 'running', pid: 10, sessionId: 'live-conversation' })
})
