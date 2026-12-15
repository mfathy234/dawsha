import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { CrewScheduler } from '../../src/renderer/crewScheduler'

const { launch, settings, notify } = vi.hoisted(() => ({
  launch: vi.fn(), notify: vi.fn(),
  settings: { projects: [{ id: 'p', folder: 'repo' }], crewRuns: [] as { memberId: string; outcome: string }[] }
}))
vi.mock('../../src/renderer/crewActions', () => ({ runMember: launch }))
vi.mock('../../src/renderer/components/toast', () => ({ toast: notify }))
vi.mock('../../src/renderer/state', () => ({ store: { state: { ready: true, settings } } }))

const job = { id: 'schedule-1', projectId: 'p', folder: 'repo', title: 'Review', prompt: 'Review changes', cadence: 'Daily', time: '09:00', paused: false, issue: '', lastDay: '' }

describe('scheduler dispatch', () => {
  const save = vi.fn()
  beforeEach(() => {
    vi.useFakeTimers()
    vi.setSystemTime(new Date(2026, 11, 14, 8, 59, 55))
    vi.stubGlobal('window', { setInterval })
    vi.stubGlobal('localStorage', { getItem: () => JSON.stringify([job]), setItem: save })
    settings.projects[0].folder = 'repo'
    settings.crewRuns = []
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
    expect(save.mock.invocationCallOrder[0]).toBeLessThan(launch.mock.invocationCallOrder[0])
    expect(launch).toHaveBeenCalledWith(expect.objectContaining({ background: true, fields: { task: job.prompt } }))
  })

  it('never launches if persistence fails', async () => {
    save.mockImplementationOnce(() => { throw Error('Quota') })
    new CrewScheduler(vi.fn())
    await vi.advanceTimersByTimeAsync(15_000)
    expect(launch).not.toHaveBeenCalled()
    expect(notify).toHaveBeenCalled()
  })

  it('pauses when the project folder changes', async () => {
    settings.projects[0].folder = 'elsewhere'
    const scheduler = new CrewScheduler(vi.fn())
    await vi.advanceTimersByTimeAsync(15_000)
    expect(launch).not.toHaveBeenCalled()
    expect(scheduler.jobs[0].paused).toBe(true)
  })

  it('skips overlapping runs', async () => {
    settings.crewRuns = [{ memberId: job.id, outcome: 'running' }]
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
