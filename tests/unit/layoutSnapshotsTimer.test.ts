import { mkdtempSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, expect, it, vi } from 'vitest'
import { SettingsStore } from '../../src/main/settingsStore'
import { registerLayoutSnapshots } from '../../src/main/layoutSnapshotsIpc'

const { handlers, shutdown } = vi.hoisted(() => ({ handlers: new Map<string, () => unknown>(), shutdown: { run: () => {} } }))
vi.mock('electron', () => ({
  ipcMain: { handle: (channel: string, handler: () => unknown) => handlers.set(channel, handler) },
  app: { once: (_event: string, listener: () => void) => { shutdown.run = listener } }
}))
afterEach(() => { shutdown.run(); vi.useRealTimers(); handlers.clear() })

it('captures unchanged open panes every fifteen minutes while running and stops at shutdown', () => {
  vi.useFakeTimers(); vi.setSystemTime(1_000_000)
  const settings = new SettingsStore(join(mkdtempSync(join(tmpdir(), 'dawsha-snapshot-timer-')), 'settings.json'))
  settings.update({ projects: [{ id: 'api', name: 'API', folder: 'C:/api', defaultAgent: 'claude' }],
    workspace: { focusedIndex: 0, panes: [{ projectId: 'api', fontSize: 14, activeIndex: 0, tabs: [{ agent: 'claude', label: 'claude' }] }] } })
  registerLayoutSnapshots(settings)
  vi.advanceTimersByTime(15 * 60_000)
  expect(settings.layoutSnapshots()).toHaveLength(2)
  expect(handlers.get('layout-snapshots:list')?.()).toEqual(settings.layoutSnapshots())
  shutdown.run()
  vi.advanceTimersByTime(15 * 60_000)
  expect(settings.layoutSnapshots()).toHaveLength(2)
})

it('does not capture from the timer while snapshots are disabled', () => {
  vi.useFakeTimers(); vi.setSystemTime(1_000_000)
  const settings = new SettingsStore(join(mkdtempSync(join(tmpdir(), 'dawsha-snapshot-off-')), 'settings.json'))
  settings.update({ agentStatus: { ...settings.get().agentStatus, layoutSnapshots: false } })
  registerLayoutSnapshots(settings)
  vi.advanceTimersByTime(30 * 60_000)
  expect(settings.layoutSnapshots()).toEqual([])
})
