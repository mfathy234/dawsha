import { describe, expect, it } from 'vitest'
import { claimSchedule, readSchedules, scheduledAgent, type Schedule } from '../../src/shared/crewSchedules'
import { crewFullAccess } from '../../src/shared/crewLaunch'

const monday = new Date(2026, 11, 14, 9, 0, 21)
const job: Schedule = {
  id: 'schedule-abc', projectId: 'p', folder: 'C:/repo', title: 'Review', prompt: 'Review changes',
  cadence: 'Weekdays', time: '09:00', paused: false, lastDay: '', issue: ''
}

describe('local schedules', () => {
  it('claims once per local day even across restarts', () => {
    const claimed = claimSchedule(job, monday)
    expect(claimed?.lastDay).toBe('2026-12-14')
    const [saved] = readSchedules(JSON.stringify([claimed]))
    expect(claimSchedule(saved, monday)).toBeNull()
    expect(claimSchedule(saved, new Date(2026, 11, 15, 9))).toBeTruthy()
  })

  it('never catches up or dispatches paused jobs', () => {
    expect(claimSchedule(job, new Date(2026, 11, 14, 9, 1))).toBeNull()
    expect(claimSchedule({ ...job, paused: true }, monday)).toBeNull()
  })

  it('supports daily, weekday and single-day timing', () => {
    const sunday = new Date(2026, 11, 13, 9)
    expect(claimSchedule(job, sunday)).toBeNull()
    expect(claimSchedule({ ...job, cadence: 'Daily' }, sunday)).toBeTruthy()
    expect(claimSchedule({ ...job, cadence: 'Sunday' }, sunday)).toBeTruthy()
    expect(claimSchedule({ ...job, cadence: 'Friday' }, sunday)).toBeNull()
  })

  it('rejects malformed and duplicate local entries', () => {
    expect(readSchedules('broken')).toEqual([])
    for (const bad of [{ paused: 'false' }, { time: '25:20' }, { prompt: ' ' }, { cadence: 'Always' }, { id: 'maya' }]) {
      expect(readSchedules(JSON.stringify([{ ...job, ...bad }]))).toEqual([])
    }
    expect(readSchedules(JSON.stringify([job, job]))).toEqual([job])
  })

  it('keeps the scheduled identity isolated from linked agents and never grants full access', () => {
    const agent = scheduledAgent(job)
    expect(agent).toMatchObject({ id: job.id, runner: 'claude', permissions: 'read', source: { linked: false } })
    expect(crewFullAccess(agent.runner, agent.permissions)).toBe(false)
  })
})
