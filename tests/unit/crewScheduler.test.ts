import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { CrewScheduler } from '../../src/renderer/crewScheduler'

const { launch, state, saveSettings } = vi.hoisted(() => ({
  launch: vi.fn(), saveSettings: vi.fn(async () => undefined),
  state: { ready: true, settings: { projects: [{ id: 'p', folder: 'repo' }], crewRuns: [] as { memberId: string; outcome: string }[], crewSchedules: [] as unknown[] } }
}))
vi.mock('../../src/renderer/crewActions', () => ({ runMember: launch }))
vi.mock('../../src/renderer/actions', () => ({ saveSettings }))
vi.mock('../../src/renderer/state', () => ({
  store: { get state() { return state }, set: (change: (value: typeof state) => typeof state) => { Object.assign(state, change(state)) } }
}))

const job = { id: 'schedule-1', projectId: 'p', folder: 'repo', title: 'Review', prompt: 'Review changes', cadence: 'Daily', time: '09:00', paused: false, issue: '', lastDay: '' }

describe('scheduler dispatch', () => {
  const removeItem = vi.fn()
  beforeEach(() => {
    vi.useFakeTimers()
    vi.setSystemTime(new Date(2026, 11, 14, 8, 59, 55))
    vi.stubGlobal('window', { setInterval })
    vi.stubGlobal('localStorage', { getItem: () => JSON.stringify([job]), removeItem })
    state.settings = { projects: [{ id: 'p', folder: 'repo' }], crewRuns: [], crewSchedules: [] }
    launch.mockResolvedValue({ ok: true })
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.unstubAllGlobals()
    vi.clearAllMocks()
  })

  it('persists the day before launching one background run', async () => {
    new CrewScheduler(vi.fn())
    await vi.advanceTimersByTimeAsync(60_000)
    expect(launch).toHaveBeenCalledTimes(1)
    expect(saveSettings.mock.invocationCallOrder[0]).toBeLessThan(launch.mock.invocationCallOrder[0])
    expect(launch).toHaveBeenCalledWith(expect.objectContaining({ background: true, fields: { task: job.prompt } }))
  })

  it('moves schedules from localStorage into app settings once and removes the key', () => {
    const scheduler = new CrewScheduler(vi.fn())
    expect(scheduler.jobs).toHaveLength(1)
    expect(saveSettings).toHaveBeenCalledWith({ crewSchedules: [job] })
    expect(removeItem).toHaveBeenCalledWith('dawsha.crew.schedules.v1')
  })

  it('keeps schedules already in settings over the old copy', () => {
    state.settings.crewSchedules = [{ ...job, title: 'Saved' }]
    const scheduler = new CrewScheduler(vi.fn())
    expect(scheduler.jobs[0]).toMatchObject({ title: 'Saved' })
    expect(removeItem).toHaveBeenCalled()
  })

  it('pauses when the project folder changes', async () => {
    state.settings.projects[0].folder = 'elsewhere'
    const scheduler = new CrewScheduler(vi.fn())
    await vi.advanceTimersByTimeAsync(15_000)
    expect(launch).not.toHaveBeenCalled()
    expect(scheduler.jobs[0].paused).toBe(true)
  })

  it('skips overlapping runs', async () => {
    state.settings.crewRuns = [{ memberId: job.id, outcome: 'running' }]
    const scheduler = new CrewScheduler(vi.fn())
    await vi.advanceTimersByTimeAsync(15_000)
    expect(launch).not.toHaveBeenCalled()
    expect(scheduler.jobs[0].issue).toContain('Skipped')
  })

  it('records a failed dispatch without exposing internal details', async () => {
    launch.mockRejectedValueOnce(new Error('private'))
    const scheduler = new CrewScheduler(vi.fn())
    await vi.advanceTimersByTimeAsync(60_000)
    expect(launch).toHaveBeenCalledTimes(1)
    expect(scheduler.jobs[0].issue).toBe('Could not start the run.')
  })
})
