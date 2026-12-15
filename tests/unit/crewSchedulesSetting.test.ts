import { describe, expect, it } from 'vitest'
import { sanitizeSchedules, type Schedule } from '../../src/shared/crewSchedules'
import { defaultSettings, migrateSettings } from '../../src/shared/settingsSchema'
import { buildEnvelope } from '../../src/shared/settingsTransfer'

const job: Schedule = { id: 'schedule-a1', projectId: 'p', folder: '/work/p', title: 'Review', prompt: 'Look', cadence: 'Daily', time: '09:30', paused: false, lastDay: '', issue: '' }

describe('crew schedules in app settings', () => {
  it('defaults to none and keeps valid, unique schedules through migrate', () => {
    expect(defaultSettings().crewSchedules).toEqual([])
    const migrated = migrateSettings({ crewSchedules: [job, { ...job }, { id: 'bad' }] })
    expect(migrated.crewSchedules).toEqual([job])
  })

  it('drops anything that is not a list', () => {
    expect(sanitizeSchedules('nope')).toEqual([])
  })

  it('stays out of exported settings', () => {
    const envelope = buildEnvelope(migrateSettings({ crewSchedules: [job] }), '1.15.3', new Date())
    expect(envelope.data).not.toHaveProperty('crewSchedules')
  })
})
