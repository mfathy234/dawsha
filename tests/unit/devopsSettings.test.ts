import { expect, it } from 'vitest'
import { migrateSettings } from '../../src/shared/settingsSchema'

it('defaults to five-minute polling and includes projects unless explicitly hidden', () => {
  expect(migrateSettings({}).devops).toEqual({ refreshMinutes: 5, hiddenProjectIds: [] })
})

it('keeps supported polling intervals and known hidden project IDs only', () => {
  const projects = [{ id: 'one', name: 'One', folder: 'C:/one' }, { id: 'two', name: 'Two', folder: 'C:/two' }]
  expect(migrateSettings({ projects, devops: { refreshMinutes: 10, hiddenProjectIds: ['two', 'obsolete', 'two', 1], token: 'discarded' } }).devops)
    .toEqual({ refreshMinutes: 10, hiddenProjectIds: ['two'] })
  expect(migrateSettings({ projects, devops: { refreshMinutes: -10, hiddenProjectIds: {} } }).devops)
    .toEqual({ refreshMinutes: 5, hiddenProjectIds: [] })
})
