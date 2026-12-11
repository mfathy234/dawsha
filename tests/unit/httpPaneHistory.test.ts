import { expect, test } from 'vitest'
import { snapshotWorkspace, type SnapshotPane } from '../../src/shared/layouts'
import { hiddenKey } from '../../src/shared/miniHidden'
import { migrateSettings } from '../../src/shared/settingsSchema'

const paneId = '5871b1ed-64dd-4073-98c5-5fa34ec2acec'
const pane: SnapshotPane = {
  id: paneId,
  projectId: 'smoke',
  fontSize: 14,
  activeTabId: 'shell-tab',
  tabs: [{ id: 'shell-tab', agent: 'shell', label: 'Shell' }]
}

test('the startup workspace retains the pane ID used by HTTP history', () => {
  const workspace = snapshotWorkspace([pane], paneId)
  const settings = migrateSettings(JSON.parse(JSON.stringify({
    version: 2,
    projects: [{ id: 'smoke', name: 'Smoke', folder: 'C:/smoke' }],
    workspace
  })))

  expect(settings.workspace.panes[0]?.paneId).toBe(paneId)
  expect(snapshotWorkspace([pane], paneId, { portable: true }).panes[0]).not.toHaveProperty('paneId')
})

test('a legacy pane recovers its old HTTP history ID from an unambiguous Mini session link', () => {
  const sessionId = 'session-1'
  const saved = { ...snapshotWorkspace([pane], paneId, { portable: true }).panes[0], tabs: [{ agent: 'claude', label: 'Session', sessionId }] }
  const settings = (panes: object[], hidden: string[]) => migrateSettings({
    version: 2,
    projects: [{ id: 'smoke', name: 'Smoke', folder: 'C:/smoke' }],
    workspace: { panes, focusedIndex: 0 },
    miniWindow: { hidden }
  }).workspace.panes
  const link = hiddenKey({ paneId, sessionId })

  expect(settings([saved], [link])[0].paneId).toBe(paneId)
  expect(settings([saved], [])[0].paneId).toBeUndefined()
  expect(settings([saved, saved], [link]).map((entry) => entry.paneId)).toEqual([undefined, undefined])
  expect(settings([saved, { ...saved, paneId }], [link]).map((entry) => entry.paneId)).toEqual([undefined, paneId])
})
